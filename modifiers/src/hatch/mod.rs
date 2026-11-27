//! Hatch: redraw a tone field as ink marks (lines, dashes, crosses or stipple)
//! whose density follows the darkness.
//!
//! ```
//! use preset_modifiers::hatch::{hatch, Coverage, Frame, Hatch, Pattern};
//!
//! let (w, h) = (32, 24);
//! let tone = vec![0.5f32; w * h];
//! let spec = Hatch {
//!     pattern: Pattern::Lines, layers: 1, spacing: 6.0, angle: 45.0,
//!     weight: 1.0, pen: 1.0, cross_size: 1.0, cross_aspect: 1.0, jitter: 0.0, seed: 0,
//! }
//! .resolve();
//! let mut cov = vec![0f32; w * h];
//! hatch(&tone, w, h, &spec, &Frame::IDENTITY, Coverage::F32(&mut cov), None);
//! assert!(cov.iter().any(|&c| c > 0.0));
//! ```

mod kernel;
mod spec;

pub use spec::{Hatch, Pattern, Spec};

/// Raster pixel to paper: `paper = origin + pixel / scale`. A raster pixel
/// (x, y) of the tone field is global raster pixel
/// (x + origin.0 * scale, y + origin.1 * scale); the lattice lives in the
/// global raster, so hatching stays still when a caller pans or crops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: (f64, f64),
    pub scale: f64,
}

impl Frame {
    /// Oblique's frame: the raster is the paper.
    pub const IDENTITY: Frame = Frame {
        origin: (0.0, 0.0),
        scale: 1.0,
    };

    /// The frame of a crop whose top-left pixel is `(dx, dy)` whole raster
    /// pixels right and down of this frame's raster.
    pub fn shifted(&self, dx: i64, dy: i64) -> Frame {
        Frame {
            origin: (
                self.origin.0 + dx as f64 / self.scale,
                self.origin.1 + dy as f64 / self.scale,
            ),
            scale: self.scale,
        }
    }
}

/// Where the coverage goes. Which one is [`coverage_precision`]'s call.
pub enum Coverage<'a> {
    F32(&'a mut [f32]),
    F64(&'a mut [f64]),
}

/// The buffer type a spec needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    F32,
    F64,
}

/// `F64` for crosses with two or more layers (the NumPy reference computes
/// those in float64), `F32` for everything else.
pub fn coverage_precision(spec: &Spec) -> Precision {
    if spec.pattern == Pattern::Crosses && spec.layers >= 2 {
        Precision::F64
    } else {
        Precision::F32
    }
}

/// Hatches `t`, a row-major `w` x `h` darkness field (0 white, 1 black), into
/// `out` as ink coverage in 0..=1. `marks`, when given, receives per pixel the
/// id of the mark that inks it most (0 where nothing does): a hash of what
/// identifies the mark, the seed included. Asking for ids never changes
/// coverage.
///
/// **Frame.** `spec` is resolved again at `frame.scale` when it was resolved at
/// another, so the lengths in it are paper px and the antialiasing stays one
/// raster pixel wide. A raster offset that is not a whole pixel shifts the marks
/// by the fraction, and tone lookups use the nearest whole pixel.
///
/// **Crops.** Lines and dashes read the tone of each pixel and nothing else.
/// Stipple and crosses read it at cell centres, which can sit outside a crop; a
/// centre outside the raster reads the nearest edge pixel. For a crop hatched
/// with its own frame ([`Frame::shifted`]) to equal the same pixels of the
/// full render, the crop's tone must extend [`Spec::tone_margin`] pixels past
/// every pixel you need, with the full render's tone in that margin. The
/// pixels within the margin of the crop's edge are the ones that may differ.
///
/// Panics if a buffer's length is not `w * h` or `out` is not the precision
/// [`coverage_precision`] gives.
pub fn hatch(
    t: &[f32],
    w: usize,
    h: usize,
    spec: &Spec,
    frame: &Frame,
    out: Coverage,
    marks: Option<&mut [u32]>,
) {
    assert_eq!(t.len(), w * h, "tone is not w * h");
    if let Some(m) = &marks {
        assert_eq!(m.len(), w * h, "marks is not w * h");
    }
    if w == 0 || h == 0 {
        return;
    }
    let rescaled;
    let spec = if spec.scale == frame.scale {
        spec
    } else {
        rescaled = spec.hatch.resolve_at(frame.scale);
        &rescaled
    };
    let offset = (frame.origin.0 * frame.scale, frame.origin.1 * frame.scale);
    match (coverage_precision(spec), out) {
        (Precision::F32, Coverage::F32(o)) => {
            assert_eq!(o.len(), w * h, "out is not w * h");
            kernel::render_f32(spec, t, w, h, offset, o, marks)
        }
        (Precision::F64, Coverage::F64(o)) => {
            assert_eq!(o.len(), w * h, "out is not w * h");
            kernel::render_f64(spec, t, w, h, offset, o, marks)
        }
        (p, _) => panic!("this spec needs {p:?} coverage"),
    }
}
