//! One EXR file with named channels: a picture, its masks and its depth.
//!
//! With the `png-jpeg` feature it also reads ordinary picture files, PNG and
//! JPEG, the same way for every app: `read_image_file`.
//!
//! # What the channels hold
//!
//! | Name | Holds | Stored as |
//! |---|---|---|
//! | `R` `G` `B` | the picture, linear light, **premultiplied** by `A` | half float |
//! | `A` | the picture's alpha | half float |
//! | `mask`, `mask.<group>` | coverage, 0 to 1 | half float |
//! | `ao` | ambient occlusion | half float |
//! | `depth` | **near is 1, far is 0** | 32-bit float |
//! | any other | as given | 32-bit float |
//!
//! Colour is premultiplied because that is the EXR convention, and other
//! programs assume it. [`picture_channels`] and [`read_picture`] convert from
//! and to 8-bit sRGB with straight alpha. The round trip is exact wherever
//! alpha is above 0; at 0 the colour is gone and reads back black.
//!
//! `depth` is relative, scaled to what is visible, as a depth map PNG is. It is
//! not a distance from the camera.
//!
//! ```
//! use preset_image::{picture_channels, read_channel, write, Channel, Image, MASK};
//!
//! let mut channels = picture_channels(&[255, 128, 0, 255, 0, 0, 0, 0])?;
//! channels.push(Channel::new(MASK, vec![1.0, 0.0]));
//! let bytes = write(&Image { width: 2, height: 1, channels })?;
//! assert_eq!(read_channel(&bytes, MASK)?, [1.0, 0.0]);
//! # Ok::<(), preset_image::Error>(())
//! ```

#[cfg(feature = "png-jpeg")]
mod file;
mod picture;
mod read;
mod write;

#[cfg(feature = "png-jpeg")]
pub use file::{image_file_dimensions, read_image_file, FileError, MAX_FILE_PIXELS};
pub use picture::{picture_channels, read_picture, thumbnail, Rgba8};
pub use read::{info, read, read_channel, ChannelInfo, Info, Sample};
pub use write::write;

/// The whole shape's mask.
pub const MASK: &str = "mask";
/// Depth: near is 1, far is 0.
pub const DEPTH: &str = "depth";

/// The most pixels in an EXR's picture, 8192 × 8192.
pub const MAX_PIXELS: u64 = 1 << 26;
/// The most channels in a file.
pub const MAX_CHANNELS: usize = 1024;
/// The most samples (pixels × channels) decoded in one call: 2 GiB as `f32`.
pub const MAX_SAMPLES: u64 = 1 << 29;

/// The channel name of one group's mask: `mask.<group>`.
pub fn group_mask(group: &str) -> String {
    format!("{MASK}.{group}")
}

/// One named channel: `width × height` samples, row by row from the top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub name: String,
    pub samples: Vec<f32>,
}

impl Channel {
    pub fn new(name: impl Into<String>, samples: Vec<f32>) -> Self {
        Self {
            name: name.into(),
            samples,
        }
    }
}

/// A size and its channels.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub channels: Vec<Channel>,
}

impl Image {
    /// The samples of the channel called `name`.
    pub fn channel(&self, name: &str) -> Option<&[f32]> {
        self.channels
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.samples.as_slice())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// What the caller passed in doesn't make an image.
    #[error("{0}")]
    Invalid(String),
    /// Not an EXR, cut short or corrupted.
    #[error("not a readable EXR file: {0}")]
    Damaged(String),
    /// A good EXR of a kind this crate doesn't read.
    #[error("this kind of EXR isn't supported: {0}")]
    Unsupported(String),
    #[error("too large: {0}")]
    TooLarge(String),
    #[error("the file has no channel called {0:?}")]
    NoChannel(String),
    /// A thumbnail was asked for and there is no picture, `mask` or `depth`.
    #[error("the file has no picture, mask or depth to show")]
    NothingToShow,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Compiles the README's example.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
