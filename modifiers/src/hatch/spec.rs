//! What the user sets (`Hatch`) and what the kernel runs on (`Spec`).
//!
//! `Hatch::resolve_at` ports Oblique's `_build_spec`, `_cross_geometry` and
//! `_bar_offsets` (`sidecar/ops/hatch.py`), expression by expression, in f64,
//! so a Python `float` and a Rust `f64` agree to the bit. Oblique keeps its own
//! Python `_cross_geometry` and `_bar_offsets` as the NumPy reference's oracle.

#![allow(clippy::needless_range_loop, clippy::manual_is_multiple_of)]

use std::collections::BTreeSet;

/// The mark style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Lines,
    Dashes,
    Crosses,
    Stipple,
}

/// What the user sets. `spacing` is in paper px; every other field is a ratio,
/// an angle or a count, so a frame's scale only touches `spacing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hatch {
    pub pattern: Pattern,
    /// 1..=4 (clamped).
    pub layers: u8,
    /// Distance between marks, paper px. Must be above 0.
    pub spacing: f64,
    /// Degrees.
    pub angle: f64,
    pub weight: f64,
    pub pen: f64,
    pub cross_size: f64,
    pub cross_aspect: f64,
    pub jitter: f64,
    pub seed: i64,
}

/// Layer `k`'s angle offset from `angle`, degrees, for lines and dashes.
const LAYER_ANGLE_OFFSETS: [f64; 4] = [0.0, 90.0, 45.0, 135.0];

/// A `Hatch` resolved at one raster scale: per-layer trig, cross geometry and
/// neighbour offsets, all in raster pixels. Make one with [`Hatch::resolve`]
/// and pass it to [`crate::hatch::hatch`], which resolves it again at the
/// frame's scale when that differs.
#[derive(Clone, Debug)]
pub struct Spec {
    pub(crate) hatch: Hatch,
    pub(crate) scale: f64,
    pub(crate) pattern: Pattern,
    pub(crate) layers: usize,
    /// Raster px (paper spacing times the scale).
    pub(crate) spacing: f64,
    pub(crate) weight: f64,
    pub(crate) pen: f64,
    pub(crate) cross_size: f64,
    pub(crate) cross_aspect: f64,
    pub(crate) jitter: f64,
    pub(crate) seed: i64,
    pub(crate) layer: Vec<LayerSpec>,
}

pub(crate) struct LayerSpec {
    pub(crate) cos_t: f32,
    pub(crate) sin_t: f32,
    pub(crate) reach: f64,
    pub(crate) w_close: f64,
    pub(crate) h0: f64,
    /// `(di, dj, in_bar1, in_bar2)`: the sorted union of the two bars' neighbour
    /// offsets, with membership worked out once rather than at every pixel.
    pub(crate) offsets: Vec<(i64, i64, bool, bool)>,
}

impl std::fmt::Debug for LayerSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayerSpec")
            .field("cos_t", &self.cos_t)
            .finish_non_exhaustive()
    }
}

impl Clone for LayerSpec {
    fn clone(&self) -> Self {
        LayerSpec {
            cos_t: self.cos_t,
            sin_t: self.sin_t,
            reach: self.reach,
            w_close: self.w_close,
            h0: self.h0,
            offsets: self.offsets.clone(),
        }
    }
}

/// `_cross_geometry`: `(reach, w_close, h0, p_dir, r_dir)`.
#[allow(clippy::type_complexity)]
fn cross_geometry(k: usize, s: f64) -> (f64, f64, f64, (f64, f64), (f64, f64)) {
    let (reach, w_close, p_dir, r_dir);
    if k % 2 == 0 {
        reach = s / 2.0;
        w_close = s / 2.0 + 0.5;
        p_dir = (1.0, 0.0);
        r_dir = (0.0, 1.0);
    } else {
        let sqrt2 = 2.0f64.sqrt();
        reach = s / sqrt2;
        w_close = s / (2.0 * sqrt2) + 0.5;
        p_dir = (1.0 / sqrt2, 1.0 / sqrt2);
        r_dir = (-1.0 / sqrt2, 1.0 / sqrt2);
    }
    let h0 = 0.5f64.max(0.075 * s);
    (reach, w_close, h0, p_dir, r_dir)
}

/// `_bar_offsets`: the neighbour cells (own-cell-relative) whose bar `bar` (1
/// along `p`, 2 along `r`) can reach the own cell, by an exact separating-axis
/// test, touching excluded. `pad` is `jitter * spacing / 2`.
fn bar_offsets(k: usize, bar: u8, f: f64, pen: f64, s: f64, pad: f64) -> Vec<(i64, i64)> {
    let (reach, w_close, _h0, p_dir, r_dir) = cross_geometry(k, s);
    let (e, n) = if bar == 1 {
        (p_dir, r_dir)
    } else {
        (r_dir, p_dir)
    };
    let axes = [(1.0, 0.0), (0.0, 1.0), e, n];

    let length = reach * f;
    let half_width = 0.0f64.max(pen * w_close - 0.5);
    let r_max = ((length + half_width + pad) / s).ceil() as i64 + 1;

    let mut offsets = Vec::new();
    for di in -r_max..=r_max {
        for dj in -r_max..=r_max {
            let (cx, cy) = (di as f64 * s, dj as f64 * s);
            if axes.iter().all(|&(ax, ay)| {
                (cx * ax + cy * ay).abs()
                    < (s / 2.0 + pad) * (ax.abs() + ay.abs())
                        + length * (e.0 * ax + e.1 * ay).abs()
                        + half_width * (n.0 * ax + n.1 * ay).abs()
                        - 1e-9
            }) {
                offsets.push((di, dj));
            }
        }
    }
    offsets
}

impl Hatch {
    /// Resolves at scale 1: raster pixels are paper pixels.
    pub fn resolve(&self) -> Spec {
        self.resolve_at(1.0)
    }

    /// Resolves at `scale` raster pixels per paper pixel. The cross geometry and
    /// the neighbour offsets carry the raster's half-pixel antialiasing terms,
    /// so they are worked out from the raster spacing.
    pub fn resolve_at(&self, scale: f64) -> Spec {
        let layers = self.layers.clamp(1, 4) as usize;
        let spacing = self.spacing * scale;
        assert!(spacing > 0.0, "hatch spacing must be above 0");
        let cell_based = matches!(self.pattern, Pattern::Crosses | Pattern::Stipple);

        let mut layer = Vec::with_capacity(layers);
        for k in 0..layers {
            let theta_deg = if cell_based {
                self.angle
            } else {
                self.angle + LAYER_ANGLE_OFFSETS[k]
            };
            let theta = theta_deg * (std::f64::consts::PI / 180.0);
            let (mut reach, mut w_close, mut h0) = (0.0, 0.0, 0.0);
            let (mut o1, mut o2) = (Vec::new(), Vec::new());
            if self.pattern == Pattern::Crosses {
                (reach, w_close, h0, _, _) = cross_geometry(k, spacing);
                let pad = self.jitter * spacing / 2.0;
                o1 = bar_offsets(
                    k,
                    1,
                    self.cross_size * self.cross_aspect,
                    self.pen,
                    spacing,
                    pad,
                );
                o2 = bar_offsets(k, 2, self.cross_size, self.pen, spacing, pad);
            }
            let union: BTreeSet<(i64, i64)> = o1.iter().chain(o2.iter()).copied().collect();
            let offsets = union
                .into_iter()
                .map(|(di, dj)| (di, dj, o1.contains(&(di, dj)), o2.contains(&(di, dj))))
                .collect();
            layer.push(LayerSpec {
                cos_t: theta.cos() as f32,
                sin_t: theta.sin() as f32,
                reach,
                w_close,
                h0,
                offsets,
            });
        }

        Spec {
            hatch: *self,
            scale,
            pattern: self.pattern,
            layers,
            spacing,
            weight: self.weight,
            pen: self.pen,
            cross_size: self.cross_size,
            cross_aspect: self.cross_aspect,
            jitter: self.jitter,
            seed: self.seed,
            layer,
        }
    }
}

impl Spec {
    /// The scale this spec was resolved at.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The resolved numbers as a flat f64 list, for tests and for the wasm
    /// parity check: `layers`, then per layer `cos_t`, `sin_t`, `reach`,
    /// `w_close`, `h0`, the offset count, and `(di, dj, in_bar1, in_bar2)` for
    /// each offset. `scripts/gen_fixtures.py` writes the same layout from
    /// Oblique's Python.
    pub fn dump(&self) -> Vec<f64> {
        let mut out = vec![self.layers as f64];
        for l in &self.layer {
            out.extend([
                l.cos_t as f64,
                l.sin_t as f64,
                l.reach,
                l.w_close,
                l.h0,
                l.offsets.len() as f64,
            ]);
            for &(di, dj, a, b) in &l.offsets {
                out.extend([di as f64, dj as f64, a as u8 as f64, b as u8 as f64]);
            }
        }
        out
    }

    /// How many raster pixels of tone a caller must supply beyond the pixels it
    /// wants exact, so that a crop hatched on its own equals the same pixels of
    /// the full render (see [`crate::hatch::hatch`]). `scale` is the frame's.
    ///
    /// Lines and dashes read the tone of the pixel itself: 0. Stipple and
    /// crosses read the tone at cell centres, up to a cell's half-diagonal
    /// from the pixel, and the crosses sweep reads neighbour cells up to its
    /// widest offset further.
    pub fn tone_margin(&self, scale: f64) -> usize {
        if (self.scale - scale).abs() > 0.0 {
            return self.hatch.resolve_at(scale).tone_margin(scale);
        }
        if matches!(self.pattern, Pattern::Lines | Pattern::Dashes) {
            return 0;
        }
        let reach_cells = self
            .layer
            .iter()
            .flat_map(|l| l.offsets.iter())
            .map(|&(di, dj, _, _)| (di as f64).hypot(dj as f64))
            .fold(0.0, f64::max);
        // The own cell's centre is within sqrt(2)/2 cells of the pixel; the
        // lattice offset adds up to half a cell; rounding to a pixel adds one,
        // and one more is slack for f32 rounding.
        ((reach_cells + 1.3) * self.spacing).ceil() as usize + 2
    }
}
