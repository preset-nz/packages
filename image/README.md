# image

One EXR file with named channels: a picture, its masks and its depth. Fault writes it, Strata shows it and Oblique imports it, and this crate is the one place that says what each channel means. Pure Rust, on the [`exr`](https://crates.io/crates/exr) crate. With the `png-jpeg` feature it also [reads PNG and JPEG files](#png-and-jpeg-files), so every app reads a picture the same way.

```toml
[dependencies]
preset-image = "0.1"
```

```rust
use preset_image::{group_mask, picture_channels, thumbnail, write, Channel, Image, DEPTH, MASK};

let (width, height) = (64, 48);
let pixels = (width * height) as usize;
let rgba = vec![255u8; pixels * 4]; // 8-bit sRGB, straight alpha

let mut channels = picture_channels(&rgba)?;
channels.push(Channel::new(MASK, vec![1.0; pixels]));
channels.push(Channel::new(group_mask("left arm"), vec![0.0; pixels]));
channels.push(Channel::new(DEPTH, vec![0.5; pixels]));

let bytes = write(&Image { width, height, channels })?;
let small = thumbnail(&bytes, 256)?;
# Ok::<(), preset_image::Error>(())
```

| To | Call |
|---|---|
| Write | `write(&Image)`, returns the file's bytes |
| List the channels without decoding pixels | `info(bytes)` |
| Read every channel, or one, as `f32` | `read(bytes)`, `read_channel(bytes, name)` |
| Get the picture as 8-bit sRGB RGBA | `read_picture(bytes)`, `None` where there is none |
| Get a small picture to show | `thumbnail(bytes, max_side)`: the picture, else `mask`, else `depth` |

## What's in the file

One image with named channels, not several parts, compressed without loss (ZIP).

| Name | Holds | Stored as |
|---|---|---|
| `R` `G` `B` | the picture, linear light, premultiplied by `A` | half float |
| `A` | the picture's alpha | half float |
| `mask`, `mask.<group>` | coverage, 0 to 1 | half float |
| `ao` | ambient occlusion | half float |
| `depth` | **near is 1, far is 0** | 32-bit float |
| any other | as given | 32-bit float |

An 8-bit picture comes back exactly wherever alpha is above 0. At alpha 0 the colour is gone and reads back black.

## Files from other programs

Channels the crate doesn't know are listed and readable, `beauty.R` and the like included. Files with several parts, deep data or chroma subsampling give `Error::Unsupported`; damaged files give `Error::Damaged`. A picture may have up to 8192 × 8192 pixels in all (`MAX_PIXELS`), and larger headers are refused before anything is allocated.

## PNG and JPEG files

```toml
[dependencies]
preset-image = { version = "0.1", features = ["png-jpeg"] }
```

The feature is off unless asked for, so a program that only handles EXR doesn't compile the decoders.

| To | Call |
|---|---|
| Get a file's picture as 8-bit sRGB RGBA, straight alpha | `read_image_file(bytes)` |
| Get its width and height without decoding pixels | `image_file_dimensions(bytes)` |

Both take the file's bytes, and give the size as the picture is seen: turned by its EXIF orientation. What comes back is the same `Rgba8` the EXR side uses.

- A colour profile is converted to sRGB, and colours outside sRGB are clipped. A grey profile is applied to an 8-bit grey picture and ignored on a 16-bit one. A profile that can't be read is ignored.
- A PNG with `gAMA` and no profile or `sRGB` chunk is converted from that gamma, in the primaries of `cHRM` if it has one.
- 16-bit samples are rounded to 8 bits.
- A file cut short, a CMYK JPEG, any other format and a picture over 16384 × 16384 pixels in all (`MAX_FILE_PIXELS`) are refused, each with its own `FileError`. `image_file_dimensions` reads headers only, so it can't tell that a file is cut short.

The rules come from Oblique, which measured them against what a webview shows.
