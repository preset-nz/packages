//! Reading goes through `exr`'s block interface, so only the channels asked for
//! are held in memory, and everything is checked before it is allocated.

use std::collections::HashSet;
use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use exr::block::reader::ChunksReader;
use exr::meta::{header::Header, MetaData};
use exr::prelude::{f16, SampleType};

use crate::{Channel, Error, Image, Result, MAX_CHANNELS, MAX_PIXELS, MAX_SAMPLES};

/// How a channel is stored in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Half,
    Float,
    Uint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelInfo {
    pub name: String,
    pub sample: Sample,
}

/// What a file holds, without its pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    /// Every channel, in the file's order (by the bytes of the name).
    pub channels: Vec<ChannelInfo>,
}

impl Info {
    pub(crate) fn has(&self, name: &str) -> bool {
        self.channels.iter().any(|c| c.name == name)
    }
}

/// The size and channel names, from the header alone.
pub fn info(bytes: &[u8]) -> Result<Info> {
    guard(|| {
        let meta = MetaData::read_from_buffered(Cursor::new(bytes), false)?;
        describe(&meta.headers)
    })
}

/// Every channel, as `f32`. A `uint` channel loses precision past 2^24.
pub fn read(bytes: &[u8]) -> Result<Image> {
    let info = info(bytes)?;
    let names: Vec<&str> = info.channels.iter().map(|c| c.name.as_str()).collect();
    decode(bytes, &names)
}

/// One channel, as `f32`.
pub fn read_channel(bytes: &[u8], name: &str) -> Result<Vec<f32>> {
    let mut image = decode(bytes, &[name])?;
    Ok(image.channels.swap_remove(0).samples)
}

/// The named channels, in the order asked for.
pub(crate) fn decode(bytes: &[u8], names: &[&str]) -> Result<Image> {
    guard(|| {
        let reader = exr::block::read(Cursor::new(bytes), false)?;
        let info = describe(reader.headers())?;
        let pixels = info.width as usize * info.height as usize;
        if pixels as u64 * names.len() as u64 > MAX_SAMPLES {
            return Err(Error::TooLarge(format!(
                "{} channels of {} × {}",
                names.len(),
                info.width,
                info.height
            )));
        }
        // For each channel of the file, where its samples go, if anywhere.
        let mut slots = vec![None; info.channels.len()];
        for (slot, name) in names.iter().enumerate() {
            let index = info
                .channels
                .iter()
                .position(|c| c.name == *name)
                .ok_or_else(|| Error::NoChannel((*name).to_string()))?;
            slots[index] = Some(slot);
        }
        let mut channels: Vec<Channel> = names
            .iter()
            .map(|name| Channel::new(*name, vec![0.0; pixels]))
            .collect();

        let width = info.width as usize;
        let mut seen = HashSet::new();
        let mut covered = 0;
        let chunks = reader.all_chunks(false)?;
        let header = chunks.meta_data().headers[0].clone();
        for block in chunks.sequential_decompressor(false) {
            let block = block?;
            // Smaller mip levels are skipped.
            if block.index.level.x() != 0 || block.index.level.y() != 0 {
                continue;
            }
            let size = block.index.pixel_size;
            if block.data.len() != size.x() * size.y() * header.channels.bytes_per_pixel {
                return Err(Error::Damaged("a block has the wrong size".into()));
            }
            let at = block.index.pixel_position;
            if seen.insert((at.x(), at.y())) {
                covered += size.x() * size.y();
            }
            for line in block.lines(&header.channels) {
                let Some(slot) = slots[line.location.channel] else {
                    continue;
                };
                let start = line.location.position.y() * width + line.location.position.x();
                let out = &mut channels[slot].samples[start..start + line.location.sample_count];
                let raw = line.value;
                match header.channels.list[line.location.channel].sample_type {
                    SampleType::F16 => {
                        for (o, b) in out.iter_mut().zip(raw.as_chunks().0) {
                            *o = f16::from_bits(u16::from_ne_bytes(*b)).to_f32();
                        }
                    }
                    SampleType::F32 => {
                        for (o, b) in out.iter_mut().zip(raw.as_chunks().0) {
                            *o = f32::from_ne_bytes(*b);
                        }
                    }
                    SampleType::U32 => {
                        for (o, b) in out.iter_mut().zip(raw.as_chunks().0) {
                            *o = u32::from_ne_bytes(*b) as f32;
                        }
                    }
                }
            }
        }
        if covered != pixels {
            return Err(Error::Damaged("pixels are missing".into()));
        }
        Ok(Image {
            width: info.width,
            height: info.height,
            channels,
        })
    })
}

/// Check that the headers describe something this crate reads.
fn describe(headers: &[Header]) -> Result<Info> {
    let [header] = headers else {
        return Err(Error::Unsupported(format!(
            "it has {} parts; only one image with named channels is read",
            headers.len()
        )));
    };
    if header.deep {
        return Err(Error::Unsupported("deep data".into()));
    }
    let (width, height) = (header.layer_size.x() as u64, header.layer_size.y() as u64);
    if width == 0 || height == 0 {
        return Err(Error::Damaged("the image is empty".into()));
    }
    if width.saturating_mul(height) > MAX_PIXELS {
        return Err(Error::TooLarge(format!("{width} × {height} pixels")));
    }
    let list = &header.channels.list;
    if list.len() > MAX_CHANNELS {
        return Err(Error::TooLarge(format!("{} channels", list.len())));
    }
    let mut channels: Vec<ChannelInfo> = Vec::with_capacity(list.len());
    for channel in list {
        // OpenEXR writes UTF-8; older files may hold Latin-1.
        let name = match std::str::from_utf8(channel.name.as_slice()) {
            Ok(name) => name.to_string(),
            Err(_) => channel.name.to_string(),
        };
        if channel.sampling.x() != 1 || channel.sampling.y() != 1 {
            return Err(Error::Unsupported(format!(
                "channel {name:?} is stored at a lower resolution (chroma subsampling)"
            )));
        }
        if channels.iter().any(|c| c.name == name) {
            return Err(Error::Damaged(format!("two channels called {name:?}")));
        }
        let sample = match channel.sample_type {
            SampleType::F16 => Sample::Half,
            SampleType::F32 => Sample::Float,
            SampleType::U32 => Sample::Uint,
        };
        channels.push(ChannelInfo { name, sample });
    }
    Ok(Info {
        width: width as u32,
        height: height as u32,
        channels,
    })
}

impl From<exr::error::Error> for Error {
    fn from(error: exr::error::Error) -> Self {
        match error {
            exr::error::Error::NotSupported(what) => Error::Unsupported(what.into_owned()),
            other => Error::Damaged(other.to_string()),
        }
    }
}

/// `exr` asserts in places a crafted file can reach. A file is never a reason to
/// take the app down, so a panic in there is a damaged file.
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(Error::Damaged("the decoder gave up on it".into())))
}
