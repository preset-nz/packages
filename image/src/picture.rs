//! The picture as 8-bit sRGB with straight alpha, and thumbnails.

use crate::read::{decode, info, Info};
use crate::{Channel, Error, Result, DEPTH, MASK, MAX_PIXELS};

/// 8-bit RGBA, sRGB, straight alpha, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba8 {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The `R`, `G`, `B` and `A` channels of an 8-bit sRGB picture with straight
/// alpha: linear light, premultiplied.
pub fn picture_channels(rgba: &[u8]) -> Result<Vec<Channel>> {
    let pixels = rgba.len() / 4;
    if !rgba.len().is_multiple_of(4) || pixels as u64 > MAX_PIXELS {
        return Err(Error::Invalid(format!("{} bytes of RGBA", rgba.len())));
    }
    let linear: [f32; 256] = std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0));
    let mut planes: [Vec<f32>; 4] = std::array::from_fn(|_| Vec::with_capacity(pixels));
    for p in rgba.as_chunks::<4>().0 {
        let alpha = f32::from(p[3]) / 255.0;
        for c in 0..3 {
            planes[c].push(linear[usize::from(p[c])] * alpha);
        }
        planes[3].push(alpha);
    }
    Ok(["R", "G", "B", "A"]
        .into_iter()
        .zip(planes)
        .map(|(name, samples)| Channel::new(name, samples))
        .collect())
}

/// The picture, or `None` where the file has no `R`, `G` and `B`. No `A` means
/// opaque. Values above 1 are clipped.
pub fn read_picture(bytes: &[u8]) -> Result<Option<Rgba8>> {
    let info = info(bytes)?;
    if !has_picture(&info) {
        return Ok(None);
    }
    let (width, height, planes) = picture_planes(bytes, &info)?;
    Ok(Some(to_rgba8(width, height, &planes)))
}

/// A picture no larger than `max_side` on its long side, never enlarged: from
/// the picture, or from `mask` as grey where there is none, or `depth` after that.
pub fn thumbnail(bytes: &[u8], max_side: u32) -> Result<Rgba8> {
    if max_side == 0 {
        return Err(Error::Invalid("a thumbnail needs a size above 0".into()));
    }
    let info = info(bytes)?;
    if has_picture(&info) {
        let (width, height, planes) = picture_planes(bytes, &info)?;
        // Averaged while linear and premultiplied, so edges don't darken.
        let (w, h) = fit(width, height, max_side);
        let small = planes.map(|p| shrink(&p, width, height, w, h));
        return Ok(to_rgba8(w, h, &small));
    }
    let name = [MASK, DEPTH]
        .into_iter()
        .find(|name| info.has(name))
        .ok_or(Error::NothingToShow)?;
    let image = decode(bytes, &[name])?;
    let (w, h) = fit(image.width, image.height, max_side);
    let grey = shrink(&image.channels[0].samples, image.width, image.height, w, h);
    Ok(Rgba8 {
        width: w,
        height: h,
        // Data, so no sRGB curve: the same grey as a mask or depth PNG.
        pixels: grey
            .iter()
            .flat_map(|&v| {
                let g = byte(v);
                [g, g, g, 255]
            })
            .collect(),
    })
}

fn has_picture(info: &Info) -> bool {
    ["R", "G", "B"].iter().all(|n| info.has(n))
}

fn picture_planes(bytes: &[u8], info: &Info) -> Result<(u32, u32, [Vec<f32>; 4])> {
    let names: &[&str] = if info.has("A") {
        &["R", "G", "B", "A"]
    } else {
        &["R", "G", "B"]
    };
    let image = decode(bytes, names)?;
    let mut planes = image.channels.into_iter().map(|c| c.samples);
    let opaque = || vec![1.0; image.width as usize * image.height as usize];
    let planes = std::array::from_fn(|_| planes.next().unwrap_or_else(opaque));
    Ok((image.width, image.height, planes))
}

fn to_rgba8(width: u32, height: u32, [r, g, b, a]: &[Vec<f32>; 4]) -> Rgba8 {
    let mut pixels = Vec::with_capacity(a.len() * 4);
    for i in 0..a.len() {
        let alpha = a[i].clamp(0.0, 1.0);
        let colour = |v: f32| {
            if alpha > 0.0 {
                byte(linear_to_srgb((v / alpha).clamp(0.0, 1.0)))
            } else {
                0
            }
        };
        pixels.extend([colour(r[i]), colour(g[i]), colour(b[i]), byte(alpha)]);
    }
    Rgba8 {
        width,
        height,
        pixels,
    }
}

fn byte(v: f32) -> u8 {
    // NaN casts to 0.
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// The size that fits `max_side`, keeping the shape.
fn fit(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= max_side {
        return (width, height);
    }
    let scale = |side: u32| {
        let s = (u64::from(side) * u64::from(max_side) + u64::from(long) / 2) / u64::from(long);
        (s as u32).max(1)
    };
    (scale(width), scale(height))
}

/// Area average down to `w × h`.
fn shrink(src: &[f32], width: u32, height: u32, w: u32, h: u32) -> Vec<f32> {
    if (w, h) == (width, height) {
        return src.to_vec();
    }
    // The source pixels each output pixel covers, with how much of each.
    let spans = |from: u32, to: u32| -> Vec<Vec<(usize, f64)>> {
        let step = f64::from(from) / f64::from(to);
        (0..to)
            .map(|i| {
                let (lo, hi) = (f64::from(i) * step, f64::from(i + 1) * step);
                (lo.floor() as usize..(hi.ceil() as usize).min(from as usize))
                    .map(|s| (s, (hi.min(s as f64 + 1.0) - lo.max(s as f64)) / step))
                    .collect()
            })
            .collect()
    };
    let (columns, rows) = (spans(width, w), spans(height, h));
    let mut out = Vec::with_capacity(w as usize * h as usize);
    for row in &rows {
        for column in &columns {
            let mut sum = 0.0;
            for &(y, wy) in row {
                for &(x, wx) in column {
                    sum += f64::from(src[y * width as usize + x]) * wx * wy;
                }
            }
            out.push(sum as f32);
        }
    }
    out
}
