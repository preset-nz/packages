//! Geometry for the preset.nz desktop apps: points with columns of attributes,
//! polylines and closed shapes with stroke styles, and their drawing on
//! `tiny-skia`.
//!
//! The types are plain data with public fields. [`draw`] turns a [`Geometry`]
//! into straight-alpha RGBA8, deterministically: the same input gives the same
//! bytes on one thread, every time.
//!
//! Positions are in page units. [`Canvas::scale`] maps a page unit to pixels,
//! and sizes, widths and dash lengths scale with it.

mod draw;
mod sprite;
mod types;

pub use draw::{draw, Canvas};
pub use sprite::{Builtin, Palette, PaletteError, Sprite, SpriteError};
pub use types::{Cap, Geometry, GeometryError, Join, LineSet, PointSet, ShapeSet, StrokeStyle};
