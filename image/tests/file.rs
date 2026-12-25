//! Known answers for reading PNG and JPEG, on the pictures
//! `tests/make_pictures.py` writes and on tiny ones made here.

use std::path::Path;

use preset_image::{image_file_dimensions, read_image_file, FileError, Rgba8, MAX_FILE_PIXELS};

fn file(path: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(path);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn asset(name: &str) -> Vec<u8> {
    file(&format!("pictures/{name}"))
}

/// Every picture in the folder, by name.
fn all() -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pictures");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".png") || n.ends_with(".jpg"))
        .collect();
    names.sort();
    assert!(names.len() >= 24, "{names:?}");
    names
}

fn read(bytes: &[u8]) -> Rgba8 {
    read_image_file(bytes).unwrap()
}

fn px(img: &Rgba8, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    img.pixels[i..i + 4].try_into().unwrap()
}

fn png(w: u32, h: u32, color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(color);
    enc.set_depth(depth);
    enc.write_header().unwrap().write_image_data(data).unwrap();
    out
}

/// The picture a JPEG with EXIF orientation `n` shows, from the raw one: the
/// transform the orientation names, written out here so the crate isn't checked
/// against itself.
fn upright(raw: &Rgba8, n: u32) -> Rgba8 {
    let (w, h) = (raw.width, raw.height);
    let (ow, oh) = if n >= 5 { (h, w) } else { (w, h) };
    let mut pixels = vec![0; (ow * oh * 4) as usize];
    for y in 0..oh {
        for x in 0..ow {
            // where the output pixel comes from in the raw picture
            let (sx, sy) = match n {
                1 => (x, y),
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                8 => (w - 1 - y, x),
                _ => unreachable!(),
            };
            let to = ((y * ow + x) * 4) as usize;
            pixels[to..to + 4].copy_from_slice(&px(raw, sx, sy));
        }
    }
    Rgba8 {
        width: ow,
        height: oh,
        pixels,
    }
}

#[test]
fn every_exif_orientation_turns_the_picture_upright_and_swaps_the_size() {
    let raw = read(&asset("orient-1.jpg"));
    assert_eq!((raw.width, raw.height), (96, 64));
    for n in 2..=8 {
        let got = read(&asset(&format!("orient-{n}.jpg")));
        // the files differ only in the tag, so the pixels must be the same ones, moved
        assert_eq!(got, upright(&raw, n), "orientation {n}");
    }
}

#[test]
fn a_png_exif_chunk_turns_the_picture_too() {
    let img = read(&asset("exif.png"));
    assert_eq!((img.width, img.height), (64, 96));
}

#[test]
fn dimensions_are_those_of_the_picture_read() {
    for name in all() {
        let bytes = asset(&name);
        let img = read(&bytes);
        assert_eq!(
            image_file_dimensions(&bytes),
            Ok((img.width, img.height)),
            "{name}"
        );
        assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize);
    }
}

#[test]
fn alpha_is_straight_and_a_clear_pixel_keeps_its_colour() {
    let data = [10, 245, 70, 1, 200, 55, 120, 6, 77, 88, 99, 0, 9, 8, 7, 255];
    let img = read(&png(
        4,
        1,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &data,
    ));
    assert_eq!(img.pixels, data);
}

fn be(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

const SIXTEEN: [u16; 7] = [0, 0x00ff, 0x0100, 0x7fff, 0x8080, 0xfeff, 0xffff];
/// `round(v / 257)`, not `v >> 8`.
const EIGHT: [u8; 7] = [0, 1, 1, 127, 128, 254, 255];

#[test]
fn sixteen_bit_samples_become_eight() {
    let data: Vec<u16> = SIXTEEN.iter().flat_map(|&v| [v, v, v]).collect();
    let img = read(&png(
        7,
        1,
        png::ColorType::Rgb,
        png::BitDepth::Sixteen,
        &be(&data),
    ));
    let got: Vec<u8> = (0..7).map(|x| px(&img, x, 0)[0]).collect();
    assert_eq!(got, EIGHT);
}

#[test]
fn sixteen_bit_grey_and_grey_alpha_widen_to_rgba() {
    let img = read(&png(
        7,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Sixteen,
        &be(&SIXTEEN),
    ));
    for (x, v) in EIGHT.into_iter().enumerate() {
        assert_eq!(px(&img, x as u32, 0), [v, v, v, 255]);
    }
    let img = read(&png(
        1,
        1,
        png::ColorType::GrayscaleAlpha,
        png::BitDepth::Sixteen,
        &be(&[0x8080, 0x0100]),
    ));
    assert_eq!(img.pixels, [128, 128, 128, 1]);
}

#[test]
fn grey_and_grey_alpha_widen_to_rgba() {
    let img = read(&png(
        2,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        &[10, 200],
    ));
    assert_eq!(img.pixels, [10, 10, 10, 255, 200, 200, 200, 255]);
    let img = read(&png(
        1,
        1,
        png::ColorType::GrayscaleAlpha,
        png::BitDepth::Eight,
        &[200, 128],
    ));
    assert_eq!(img.pixels, [200, 200, 200, 128]);
}

#[test]
fn a_profile_with_a_wider_gamut_is_converted_and_clipped() {
    // p3.jpg's patches are drawn in P3's own numbers; these are the webview's
    // answers at their centres
    let img = read(&asset("p3.jpg"));
    assert_eq!(
        px(&img, 12, 8),
        [255, 0, 0, 255],
        "P3 red is outside sRGB: clipped"
    );
    assert_eq!(px(&img, 36, 8), [0, 255, 0, 255]);
    let [r, g, b, _] = px(&img, 36, 40); // an in-gamut green: moves, doesn't clip
    assert!(
        r.abs_diff(84) <= 2 && g.abs_diff(182) <= 2 && b.abs_diff(102) <= 2,
        "{r} {g} {b}"
    );
}

#[test]
fn a_garbage_profile_is_ignored() {
    let with = read(&asset("bad-profile.jpg"));
    let without = read(&asset("orient-1.jpg"));
    // the same picture at the same quality, one with a profile that isn't one
    let off: u64 = with
        .pixels
        .iter()
        .zip(&without.pixels)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    let mean = off as f64 / with.pixels.len() as f64;
    assert!(mean <= 1.0, "mean {mean}");
}

#[test]
fn gamma_is_applied_unless_an_srgb_chunk_says_otherwise() {
    let linear = read(&asset("gama.png"));
    let srgb = read(&asset("srgb-gama.png"));
    // the same ramp row (y = 55): gAMA 1.0 lifts it, sRGB beside it leaves it
    assert!(px(&linear, 10, 55)[0] > 80, "{:?}", px(&linear, 10, 55));
    assert!(px(&srgb, 10, 55)[0] < 40, "{:?}", px(&srgb, 10, 55));
}

#[test]
fn what_isnt_a_png_or_jpeg_is_refused_by_name() {
    for bytes in [&b""[..], b"GIF89a.....", b"RIFF....WEBPVP8 "] {
        assert_eq!(read_image_file(bytes), Err(FileError::UnsupportedFormat));
        assert_eq!(
            image_file_dimensions(bytes),
            Err(FileError::UnsupportedFormat)
        );
    }
    assert!(FileError::UnsupportedFormat
        .to_string()
        .contains("PNG or JPEG"));
}

#[test]
fn a_file_cut_short_is_an_error_not_half_a_picture() {
    for name in ["exif.png", "texture-srgb.jpg", "progressive.jpg"] {
        let b = asset(name);
        for frac in [0.1, 0.5, 0.97] {
            let cut = &b[..(b.len() as f64 * frac) as usize];
            assert_eq!(
                read_image_file(cut),
                Err(FileError::Truncated),
                "{name} cut at {frac}"
            );
        }
    }
    assert!(FileError::Truncated.to_string().contains("cut short"));
}

#[test]
fn a_cmyk_jpeg_is_refused_with_a_way_out() {
    let b = file("refused/cmyk.jpg");
    assert_eq!(read_image_file(&b), Err(FileError::Cmyk));
    assert_eq!(image_file_dimensions(&b), Err(FileError::Cmyk));
    assert!(FileError::Cmyk.to_string().contains("save it as RGB"));
}

#[test]
fn a_damaged_png_says_so() {
    let mut b = asset("grey.png");
    let at = b.len() / 2;
    b[at] ^= 0xff;
    b[at + 1] ^= 0xff;
    match read_image_file(&b) {
        Err(FileError::Corrupt(_) | FileError::Truncated) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_header_too_large_is_refused_before_the_pixels() {
    let side = 20_000;
    assert!(u64::from(side) * u64::from(side) > MAX_FILE_PIXELS);
    let too_large = Err(FileError::Size {
        width: side,
        height: side,
    });

    let mut png_file = vec![];
    let mut writer = png::Encoder::new(&mut png_file, side, side)
        .write_header()
        .unwrap();
    writer.write_chunk(png::chunk::IDAT, &[]).unwrap();
    drop(writer);
    assert_eq!(read_image_file(&png_file), too_large);

    let mut jpeg = asset("orient-1.jpg");
    let frame = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
    let [hi, lo] = (side as u16).to_be_bytes();
    jpeg[frame + 5..frame + 9].copy_from_slice(&[hi, lo, hi, lo]);
    assert_eq!(read_image_file(&jpeg), too_large);
    assert_eq!(
        image_file_dimensions(&jpeg),
        Err(FileError::Size {
            width: side,
            height: side
        })
    );
}

/// Bytes flipped and files cut all over every small picture: each is read or
/// refused, and none takes the process down.
#[test]
fn a_crafted_file_is_read_or_refused() {
    for name in all() {
        let whole = asset(&name);
        if whole.len() > 4096 {
            continue;
        }
        for at in (0..whole.len()).step_by(7) {
            for flip in [0x01, 0x80, 0xff] {
                let mut b = whole.clone();
                b[at] ^= flip;
                let _ = read_image_file(&b);
                let _ = image_file_dimensions(&b);
            }
            let _ = read_image_file(&whole[..at]);
        }
    }
}
