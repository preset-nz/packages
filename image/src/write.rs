use std::io::Cursor;

use exr::prelude::{
    f16, AnyChannel, AnyChannels, Blocks, Compression, Encoding, FlatSamples, Layer,
    LayerAttributes, LineOrder, Text, WritableImage,
};

use crate::{Error, Image, Result, MASK, MAX_CHANNELS, MAX_PIXELS};

/// Write one image with named channels, losslessly compressed (ZIP, 16 lines).
///
/// The name decides the precision: `R`, `G`, `B`, `A`, `mask`, `mask.<group>`
/// and `ao` are half float, everything else is 32-bit float.
pub fn write(image: &Image) -> Result<Vec<u8>> {
    let (width, height) = (image.width as usize, image.height as usize);
    let pixels = u64::from(image.width) * u64::from(image.height);
    if pixels == 0 {
        return Err(Error::Invalid("the image is empty".into()));
    }
    if pixels > MAX_PIXELS {
        return Err(Error::TooLarge(format!("{width} × {height} pixels")));
    }
    if image.channels.is_empty() || image.channels.len() > MAX_CHANNELS {
        return Err(Error::Invalid(format!(
            "an image has 1 to {MAX_CHANNELS} channels, not {}",
            image.channels.len()
        )));
    }

    let mut list = Vec::with_capacity(image.channels.len());
    for (index, channel) in image.channels.iter().enumerate() {
        let name = channel.name.as_str();
        if name.is_empty() || name.len() > 255 || name.contains('\0') {
            return Err(Error::Invalid(format!("bad channel name {name:?}")));
        }
        if image.channels[..index].iter().any(|c| c.name == name) {
            return Err(Error::Invalid(format!("two channels called {name:?}")));
        }
        if channel.samples.len() as u64 != pixels {
            return Err(Error::Invalid(format!(
                "channel {name:?} has {} samples for {width} × {height} pixels",
                channel.samples.len()
            )));
        }
        let samples = if is_half(name) {
            FlatSamples::F16(channel.samples.iter().map(|&v| f16::from_f32(v)).collect())
        } else {
            FlatSamples::F32(channel.samples.clone())
        };
        // The name's UTF-8 bytes as they are: `Text::from(&str)` panics past U+00FF.
        let text = Text::from_slice_unchecked(name.as_bytes());
        list.push(AnyChannel::new(text, samples));
    }

    let layer = Layer::new(
        (width, height),
        LayerAttributes::default(),
        Encoding {
            compression: Compression::ZIP16,
            blocks: Blocks::ScanLines,
            line_order: LineOrder::Increasing,
        },
        AnyChannels::sort(list.into_iter().collect()),
    );
    let mut bytes = Cursor::new(Vec::new());
    exr::prelude::Image::from_layer(layer)
        .write()
        .to_buffered(&mut bytes)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(bytes.into_inner())
}

fn is_half(name: &str) -> bool {
    matches!(name, "R" | "G" | "B" | "A" | "ao" | MASK)
        || name
            .strip_prefix(MASK)
            .is_some_and(|rest| rest.starts_with('.'))
}
