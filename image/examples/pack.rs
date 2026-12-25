//! Pack Fault's mask and depth PNGs of one view into an EXR, then read it back.
//!
//! `cargo run -p preset-image --example pack -- mask.png depth.png out-dir`
//!
//! Fault's mask is black on transparent, so its alpha is the coverage. Its depth
//! is 16-bit grey with alpha; where alpha is 0 the depth is far.

use std::error::Error;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use preset_image::{info, read_channel, thumbnail, write, Channel, Image, DEPTH, MASK};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [mask_png, depth_png, out] = args.as_slice() else {
        return Err("usage: pack mask.png depth.png out-dir".into());
    };
    let (width, height, mask) = load(mask_png)?;
    let (depth_width, depth_height, depth) = load(depth_png)?;
    if (width, height) != (depth_width, depth_height) {
        return Err("the mask and the depth aren't the same size".into());
    }
    let bytes = write(&Image {
        width,
        height,
        channels: vec![
            Channel::new(MASK, mask.iter().map(|p| p[1]).collect()),
            Channel::new(DEPTH, depth.iter().map(|p| p[0] * p[1]).collect()),
        ],
    })?;
    std::fs::write(out.join("forest.exr"), &bytes)?;

    for c in &info(&bytes)?.channels {
        println!("{} {:?}", c.name, c.sample);
    }
    let mask = read_channel(&bytes, MASK)?;
    let mask: Vec<u8> = mask.iter().map(|v| (v * 255.0).round() as u8).collect();
    save(&out.join("1-mask.png"), width, height, false, &mask)?;
    let depth = read_channel(&bytes, DEPTH)?;
    let depth: Vec<u8> = depth
        .iter()
        .flat_map(|v| ((v * 65535.0).round() as u16).to_be_bytes())
        .collect();
    save(&out.join("2-depth.png"), width, height, true, &depth)?;
    let thumb = thumbnail(&bytes, 512)?;
    let grey: Vec<u8> = thumb.pixels.iter().step_by(4).copied().collect();
    save(
        &out.join("3-thumbnail.png"),
        thumb.width,
        thumb.height,
        false,
        &grey,
    )?;
    Ok(())
}

/// Width, height, and per pixel the grey (or red) and the alpha, both 0 to 1.
type Pixels = (u32, u32, Vec<[f32; 2]>);

fn load(path: &Path) -> Result<Pixels, Box<dyn Error>> {
    let mut reader = png::Decoder::new(BufReader::new(File::open(path)?)).read_info()?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("the PNG is too large")?];
    let frame = reader.next_frame(&mut data)?;
    let channels = frame.color_type.samples();
    if !matches!(channels, 2 | 4) {
        return Err("expected a PNG with alpha".into());
    }
    let samples: Vec<f32> = match frame.bit_depth {
        png::BitDepth::Eight => data.iter().map(|&v| f32::from(v) / 255.0).collect(),
        png::BitDepth::Sixteen => data
            .as_chunks()
            .0
            .iter()
            .map(|b| f32::from(u16::from_be_bytes(*b)) / 65535.0)
            .collect(),
        _ => return Err("expected 8 or 16 bits".into()),
    };
    let pixels = samples
        .chunks_exact(channels)
        .map(|p| [p[0], p[channels - 1]])
        .collect();
    Ok((frame.width, frame.height, pixels))
}

fn save(
    path: &Path,
    width: u32,
    height: u32,
    sixteen: bool,
    data: &[u8],
) -> Result<(), Box<dyn Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Grayscale);
    if sixteen {
        encoder.set_depth(png::BitDepth::Sixteen);
    }
    encoder.write_header()?.write_image_data(data)?;
    Ok(())
}
