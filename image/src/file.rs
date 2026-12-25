//! Ordinary picture files, PNG and JPEG, as 8-bit sRGB with straight alpha.
//! Moved from Oblique, which measured each rule against its webview.

mod gamma;
mod png_meta;

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use image::codecs::jpeg::JpegDecoder;
use image::codecs::png::PngDecoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, Limits};
use moxcms::{ColorProfile, DataColorSpace, Layout, RenderingIntent, TransformOptions};

use crate::Rgba8;
use gamma::gamma_to_srgb;
use png_meta::png_colour;

/// The most pixels in a PNG or JPEG, 16384 × 16384: 1 GiB as [`Rgba8`]. A
/// larger header is refused before the pixels are allocated.
pub const MAX_FILE_PIXELS: u64 = 1 << 28;

/// What a PNG decoder may allocate: the largest picture at 16 bits, and room
/// for its chunks. Without it a crafted profile chunk can unpack without end.
const MAX_PNG_ALLOC: u64 = MAX_FILE_PIXELS * 8 + (64 << 20);

/// Why a PNG or JPEG couldn't be read. The messages name the reason, fit to show.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    /// Not a PNG or a JPEG.
    #[error("not a PNG or JPEG file (only those two are supported)")]
    UnsupportedFormat,
    /// A PNG or JPEG that stops before its pixels do.
    #[error("the file is cut short: its picture data stops early")]
    Truncated,
    /// A CMYK JPEG, which isn't supported: its colours can't be matched.
    #[error("a CMYK JPEG, which isn't supported: save it as RGB and try again")]
    Cmyk,
    /// A PNG or JPEG that is damaged or uses something the decoder doesn't read.
    #[error("the file can't be decoded: {0}")]
    Corrupt(String),
    /// More than [`MAX_FILE_PIXELS`].
    #[error("can't hold a {width} x {height} picture")]
    Size { width: u32, height: u32 },
}

/// A PNG or JPEG as 8-bit sRGB RGBA with straight alpha, turned upright.
///
/// - **Orientation** from the EXIF block is applied to a JPEG and to a PNG's
///   `eXIf` chunk alike.
/// - **A colour profile** (JPEG APP2, PNG `iCCP`) is converted to sRGB, colours
///   outside sRGB clipped channel by channel; a grey profile on an 8-bit grey
///   picture likewise. A profile that can't be read is ignored.
/// - **`sRGB` beats `gAMA`**: with an `sRGB` chunk the gamma is ignored. With
///   `gAMA` alone the numbers are taken as encoded with that gamma and converted
///   to sRGB; `cHRM` beside it gives the primaries; `cHRM` alone is ignored.
/// - **16-bit** samples are rounded to 8 bits.
/// - **Alpha** is straight, and the colour of a transparent pixel is kept.
///
/// A file that is cut short is [`FileError::Truncated`], and a CMYK JPEG is
/// [`FileError::Cmyk`].
pub fn read_image_file(bytes: &[u8]) -> Result<Rgba8, FileError> {
    guard(|| {
        let Opened {
            decoder,
            orientation,
            icc,
            gamma,
        } = open(bytes, true)?;
        let mut img = match decoder {
            Decoder::Png(d) => DynamicImage::from_decoder(*d),
            Decoder::Jpeg(d) => DynamicImage::from_decoder(*d),
        }
        .map_err(decode_err)?;
        img.apply_orientation(orientation);
        let (width, height) = (img.width(), img.height());
        let mut pixels = to_srgb(img, icc.as_deref());
        if let Some((g, chrm)) = gamma {
            gamma_to_srgb(&mut pixels, g, chrm);
        }
        Ok(Rgba8 {
            width,
            height,
            pixels,
        })
    })
}

/// The width and height [`read_image_file`] would give, so turned upright,
/// without decoding any pixels. A file whose pixels are damaged or cut short
/// can still have dimensions.
pub fn image_file_dimensions(bytes: &[u8]) -> Result<(u32, u32), FileError> {
    guard(|| {
        let Opened {
            decoder,
            orientation,
            ..
        } = open(bytes, false)?;
        let (width, height) = match decoder {
            Decoder::Png(d) => d.dimensions(),
            Decoder::Jpeg(d) => d.dimensions(),
        };
        // the four that turn a quarter
        Ok(match orientation {
            Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH => (height, width),
            _ => (width, height),
        })
    })
}

enum Decoder<'a> {
    Png(Box<PngDecoder<Cursor<&'a [u8]>>>),
    Jpeg(Box<JpegDecoder<Cursor<&'a [u8]>>>),
}

/// A file whose headers have been read and passed, and no pixels yet.
struct Opened<'a> {
    decoder: Decoder<'a>,
    orientation: Orientation,
    icc: Option<Vec<u8>>,
    /// A PNG's gamma and chromaticities, where they are what the numbers mean.
    gamma: Option<(f64, Option<[f64; 8]>)>,
}

fn open(bytes: &[u8], whole: bool) -> Result<Opened<'_>, FileError> {
    let is_png = bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    let is_jpeg = bytes.starts_with(&[0xff, 0xd8, 0xff]);
    let mut gamma = None;
    let (decoder, icc, orientation) = if is_png {
        let colour = png_colour(bytes);
        // a profile outranks an sRGB chunk, which outranks a gamma; chromaticities only count with one
        if !colour.has_profile && !colour.srgb {
            gamma = colour.gamma.map(|g| (g, colour.chromaticities));
        }
        let mut limits = Limits::no_limits();
        limits.max_alloc = Some(MAX_PNG_ALLOC);
        let mut d = PngDecoder::with_limits(Cursor::new(bytes), limits).map_err(decode_err)?;
        check_size(d.dimensions())?;
        let icc = d.icc_profile().map_err(decode_err)?;
        let o = d.orientation().map_err(decode_err)?;
        (Decoder::Png(Box::new(d)), icc, o)
    } else if is_jpeg {
        if whole && !jpeg_is_whole(bytes) {
            return Err(FileError::Truncated);
        }
        if jpeg_components(bytes) == Some(4) {
            return Err(FileError::Cmyk);
        }
        let mut d = JpegDecoder::new(Cursor::new(bytes)).map_err(decode_err)?;
        check_size(d.dimensions())?;
        let icc = d.icc_profile().map_err(decode_err)?;
        let o = d.orientation().map_err(decode_err)?;
        (Decoder::Jpeg(Box::new(d)), icc, o)
    } else {
        return Err(FileError::UnsupportedFormat);
    };
    Ok(Opened {
        decoder,
        orientation,
        icc,
        gamma,
    })
}

fn check_size((width, height): (u32, u32)) -> Result<(), FileError> {
    if u64::from(width) * u64::from(height) > MAX_FILE_PIXELS {
        return Err(FileError::Size { width, height });
    }
    Ok(())
}

/// A file is never a reason to take the app down, so a panic in a decoder is a
/// damaged file.
fn guard<T>(f: impl FnOnce() -> Result<T, FileError>) -> Result<T, FileError> {
    catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(FileError::Corrupt("the decoder gave up on it".into())))
}

fn decode_err(e: image::ImageError) -> FileError {
    let message = e.to_string();
    let cut_short = matches!(&e, image::ImageError::IoError(io) if io.kind() == std::io::ErrorKind::UnexpectedEof)
        || message.contains("end of file")
        || message.contains("Not enough bytes");
    if cut_short {
        FileError::Truncated
    } else {
        FileError::Corrupt(message)
    }
}

/// The JPEG decoder is lenient: a file cut off in its last scan decodes, with the rest grey.
/// A whole file has an end-of-image marker after its last start-of-scan.
fn jpeg_is_whole(bytes: &[u8]) -> bool {
    let last_scan = bytes.windows(2).rposition(|w| w == [0xff, 0xda]);
    match last_scan {
        Some(at) => bytes[at..].windows(2).any(|w| w == [0xff, 0xd9]),
        None => false,
    }
}

/// The number of colour components in a JPEG's frame header (3 for YCbCr, 1 for grey, 4 for
/// CMYK or YCCK), walking the marker segments up to the first start-of-frame.
fn jpeg_components(bytes: &[u8]) -> Option<u8> {
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xff {
            return None;
        }
        let marker = bytes[at + 1];
        if marker == 0xff {
            at += 1; // fill byte
            continue;
        }
        let len = u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]) as usize;
        // SOF0 to SOF15, except DHT (C4), JPG (C8) and DAC (CC)
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            return bytes.get(at + 9).copied();
        }
        if marker == 0xda {
            return None; // a scan before any frame header
        }
        at += 2 + len;
    }
    None
}

/// The picture as straight RGBA8 in sRGB: the profile's colours converted, a grey widened.
fn to_srgb(img: DynamicImage, icc: Option<&[u8]>) -> Vec<u8> {
    let profile = icc.and_then(|b| ColorProfile::new_from_slice(b).ok());
    let srgb = ColorProfile::new_srgb();
    let opts = TransformOptions {
        rendering_intent: RenderingIntent::Perceptual,
        ..TransformOptions::default()
    };
    let grey = matches!(
        img,
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageLumaA8(_)
    );
    if let Some(p) = profile.filter(|p| (p.color_space == DataColorSpace::Gray) == grey) {
        if p.color_space == DataColorSpace::Gray || p.color_space == DataColorSpace::Rgb {
            let (src_layout, src) = match &img {
                DynamicImage::ImageLuma8(i) => (Layout::Gray, i.as_raw().clone()),
                DynamicImage::ImageLumaA8(i) => (Layout::GrayAlpha, i.as_raw().clone()),
                other => (Layout::Rgba, other.to_rgba8().into_raw()),
            };
            let mut out = vec![0u8; (img.width() * img.height() * 4) as usize];
            if let Ok(t) = p.create_transform_8bit(src_layout, &srgb, Layout::Rgba, opts) {
                if t.transform(&src, &mut out).is_ok() {
                    return out;
                }
            }
        }
    }
    img.to_rgba8().into_raw()
}
