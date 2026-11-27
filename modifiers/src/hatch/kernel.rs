//! The hatch kernel: ink coverage over a tone field, whole marks, one pass.
//!
//! Moved here from Oblique's `sidecar/kernels/src/hatch.rs` with the maths
//! untouched. The reference is Oblique's `sidecar/ops/hatch.py` (its module
//! docstring is the maths); every expression here replicates it at the exact
//! float32/float64 precision NumPy's NEP 50 promotion gives it, and the
//! identity-frame output is byte-identical (the fixtures hold it).
//!
//! **Precision.** `crosses` with two or more layers computes in `f64`: the
//! reference's `_cross_geometry` returns real `np.float64` scalars for odd layer
//! indices (`np.sqrt(2.0)`, NEP 50 strong), which promotes that layer's ink to
//! `float64`, and the layer union stays `float64` once it has been touched. Every
//! other config is `float32` throughout. [`super::coverage_precision`] says which.
//!
//! **Coordinates.** Pixel (x, y) of the tone raster is raster pixel
//! (x + ox, y + oy) of a global raster; the lattice, the hashes and the tone
//! lookups all work in that global raster, so a crop hatched with its own
//! offset sees the same marks as the full render.

// `max(0).min(1)` is NaN-quiet where `clamp` is not; the reference's
// `np.clip` semantics and the fixtures' bytes are the bar, so keep it.
#![allow(
    clippy::manual_clamp,
    clippy::needless_range_loop,
    clippy::manual_is_multiple_of
)]

#[cfg(feature = "parallel")]
use rayon::prelude::*;

use super::spec::{LayerSpec, Pattern, Spec};

const TAG_LINES: i64 = 1;
const TAG_DASHES: i64 = 2;
const TAG_CROSSES: i64 = 3;
const TAG_STIPPLE: i64 = 4;

// --- constants (mirrors module-level constants in `ops/hatch.py`) ---------

const CELL_OFFSETS: [(f32, f32); 4] = [(0.0, 0.0), (0.5, 0.5), (0.5, 0.0), (0.0, 0.5)];
const WOBBLE_WAVELENGTH: f32 = 6.0;
const DASH_PERIOD: f64 = 3.0;
const STIPPLE_BIRTH: f32 = 0.25;
const SPLITMIX_INC: u64 = 0x9E3779B97F4A7C15;

// --- `_hash01` / splitmix64 -------------------------------------------------

#[inline]
fn splitmix64_mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

/// `_hash01`: stateless hash of any number of `int64`-reinterpreted-as-
/// `uint64` values -> float in `[0, 1)`. Returns `f64` (the reference's own
/// return dtype, `.astype(np.float64)` before the final scale); callers cast
/// to `f32` at the exact point the reference does (`.astype(np.float32)` on
/// the grid it would have gathered from — mathematically the same value,
/// since gathering an already-computed value is bit-identical to hashing it
/// at that pixel directly, per the module docstring's story 7 argument).
#[inline]
fn hash_state(ints: &[i64]) -> u64 {
    let mut state: u64 = 0;
    for &v in ints {
        let x = v as u64; // bit-reinterpret, matches `.view(np.uint64)`
        state = splitmix64_mix(state.wrapping_add(x).wrapping_add(SPLITMIX_INC));
    }
    state
}

#[inline]
fn hash01(ints: &[i64]) -> f64 {
    ((hash_state(ints) >> 11) as f64) * (1.0f64 / (1u64 << 53) as f64)
}

/// A mark's id: the high 32 bits of the same splitmix chain, never 0.
#[inline]
fn mark_id(ints: &[i64]) -> u32 {
    ((hash_state(ints) >> 32) as u32).max(1)
}

/// The mark that inks the pixel most so far (ties keep the first). Only
/// tracked when `on`; it never feeds back into coverage.
struct Best {
    on: bool,
    ink: f64,
    id: u32,
}

impl Best {
    #[inline]
    fn offer(&mut self, ink: f64, id: impl FnOnce() -> u32) {
        if self.on && ink > self.ink {
            self.ink = ink;
            self.id = id();
        }
    }
}

// --- `_area` (three precision variants — see hatch-kernel.md's dtype trace) -

/// Pure-`f32` `_area`: both `d` and `h` are real `float32` arrays in the
/// reference (lines/dashes/stipple/crosses-even).
#[inline]
fn area32(d: f32, h: f32) -> f32 {
    let hi = (d + 0.5).min(h);
    let lo = (d - 0.5).max(-h);
    (hi - lo).max(0.0).min(1.0)
}

/// Pure-`f64` `_area`: both operands already real `float64` (crosses'
/// single-cell odd-`k` path, where the rotation itself was computed in
/// `f64`).
#[inline]
fn area_f64(d: f64, h: f64) -> f64 {
    let hi = (d + 0.5).min(h);
    let lo = (d - 0.5).max(-h);
    (hi - lo).max(0.0).min(1.0)
}

/// Mixed-precision `_area`: `d` is a real `float32` value (computed and
/// rounded in `f32`, exactly as the reference's `abs(across)`/`abs(along)`
/// on a real `float32` array), widened to `f64` only where NumPy's
/// `np.minimum`/`np.maximum` promote it against the real `float64` array
/// `h` — crosses' sweep path at odd `k`, where the rotation stays `f32`
/// (its own local `sqrt2` is `np.float32`) but `w_close`/`a_max` are the
/// `float64`-strong scalars `_cross_geometry` produces for odd `k`.
#[inline]
fn area_mixed(d: f32, h: f64) -> f64 {
    let hi = ((d + 0.5) as f64).min(h);
    let lo = ((d - 0.5) as f64).max(-h);
    (hi - lo).max(0.0).min(1.0)
}

// --- `_c_k` / `_jitter_fade` -------------------------------------------------

/// `_c_k`: always returns `float32` in the reference (`np.float32(weight *
/// q_k) * ramp_k`) regardless of `weight`/`layers`' own types, because the
/// scalar factor is explicitly cast before the multiply.
#[inline]
fn c_k(t_val: f32, k: usize, layers: usize, weight: f64) -> f32 {
    let ramp_k = (t_val * (layers as f32) - (k as f32)).max(0.0).min(1.0);
    let q = q_cap(layers);
    let q_k: f64 = if k < layers.saturating_sub(1) { q } else { 1.0 };
    ((weight * q_k) as f32) * ramp_k
}

/// `1 - layers ** (-1 / (layers - 1))`, the cap on every layer but the last. A
/// table, not `powf`, so wasm32 (Rust's libm) cannot differ from native by an
/// ulp; `q_cap_matches_powf` in the tests holds the table to `powf`.
#[inline]
fn q_cap(layers: usize) -> f64 {
    match layers {
        2 => f64::from_bits(0x3fe0000000000000),
        3 => f64::from_bits(0x3fdb0cb174df99c8),
        4 => f64::from_bits(0x3fd7aeba0ce51aea),
        _ => 1.0,
    }
}

#[inline]
fn jitter_fade(c: f32) -> f32 {
    (2.0f32 * (1.0f32 - c)).max(0.0).min(1.0)
}

#[inline]
fn mod_f32(a: f32, p: f32) -> f32 {
    let r = a % p;
    if r != 0.0 && (r < 0.0) != (p < 0.0) {
        r + p
    } else {
        r
    }
}

// --- the tone raster and the cell lattice ---------------------------------

/// The tone field and where it sits in the global raster. `ox`/`oy` are whole
/// numbers (as f32): the tone pixel (x, y) is raster pixel (x + ox, y + oy).
struct Tone<'a> {
    t: &'a [f32],
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
}

/// `_cell_centre_tone`: map the centre (in global raster coordinates) to a tone
/// pixel, round, clip to the raster, read. The rounding happens in global
/// coordinates and the offset is taken off after, so a tie rounds the same
/// way for a crop and for the full raster. A centre outside the raster reads
/// the nearest edge pixel.
#[inline]
fn cell_centre_tone(u_centre: f32, v_centre: f32, cos_t: f32, sin_t: f32, tone: &Tone) -> f32 {
    let cx = u_centre * cos_t - v_centre * sin_t;
    let cy = u_centre * sin_t + v_centre * cos_t;
    let ix = (cx.round_ties_even() - tone.ox)
        .max(0.0)
        .min((tone.w - 1) as f32) as usize;
    let iy = (cy.round_ties_even() - tone.oy)
        .max(0.0)
        .min((tone.h - 1) as f32) as usize;
    tone.t[iy * tone.w + ix]
}

/// `du, dv, cu, cv` only — mirrors `_cell_indices`.
#[inline]
fn cell_indices(u: f32, v: f32, o_u: f32, o_v: f32, s: f32) -> (f32, f32, i64, i64) {
    let cu_f = (u / s - o_u).round_ties_even();
    let cv_f = (v / s - o_v).round_ties_even();
    let u_centre = (cu_f + o_u) * s;
    let v_centre = (cv_f + o_v) * s;
    (u - u_centre, v - v_centre, cu_f as i64, cv_f as i64)
}

/// `du, dv, cu, cv, t_cell` — mirrors `_cell_lattice`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn cell_lattice(
    u: f32,
    v: f32,
    o_u: f32,
    o_v: f32,
    s: f32,
    cos_t: f32,
    sin_t: f32,
    tone: &Tone,
) -> (f32, f32, i64, i64, f32) {
    let cu_f = (u / s - o_u).round_ties_even();
    let cv_f = (v / s - o_v).round_ties_even();
    let u_centre = (cu_f + o_u) * s;
    let v_centre = (cv_f + o_v) * s;
    let du = u - u_centre;
    let dv = v - v_centre;
    let t_cell = cell_centre_tone(u_centre, v_centre, cos_t, sin_t, tone);
    (du, dv, cu_f as i64, cv_f as i64, t_cell)
}

/// `f32::hypot` is the platform's libm natively and Rust's libm in wasm32, and
/// the two differ by an ulp on some inputs. Squaring and summing two f32s in
/// f64 is exact enough that the f64 `sqrt` (correctly rounded everywhere) then
/// rounds once to f32, so every target agrees.
#[inline]
fn hypot32(x: f32, y: f32) -> f32 {
    let (x, y) = (x as f64, y as f64);
    (x * x + y * y).sqrt() as f32
}

// --- `_bar_ink` (three precision variants, matching `_area`'s) -------------

/// `a_max` is a single pre-combined value (`reach * f + 0.5`, computed by
/// the caller) that touches the array directly in one multiply, so casting
/// it to `f32` once, before that multiply, matches the reference's NEP 50
/// promotion exactly. `w_close`/`h0`/`pen` stay `f64`: the reference computes
/// `w_close - h0` and `pen * w_close` as *pure-Python* expressions — both
/// operands weak scalars, no array involved — at full `f64` precision
/// first, and only that already-combined value is cast to `f32` once, where
/// it then meets the array (`np.where`'s else-branch multiply,
/// `np.minimum`). Casting `w_close`/`h0`/`pen` to `f32` individually before
/// combining them is a different (and wrong) computation — two roundings
/// where the reference has one.
#[inline]
#[allow(clippy::too_many_arguments)]
fn bar_ink_f32(
    along: f32,
    across: f32,
    c: f32,
    a_max: f32,
    w_close: f64,
    h0: f64,
    pen: f64,
) -> f32 {
    let phase1 = c <= 0.5;
    let a = if phase1 { a_max * (c / 0.5) } else { a_max };
    let hw = if phase1 {
        h0 as f32
    } else {
        (h0 as f32) + ((w_close - h0) as f32) * ((c - 0.5) / 0.5)
    };
    let hw = hw.min((pen * w_close) as f32);
    area32(across.abs(), hw) * area32(along.abs(), a)
}

/// Crosses' single-cell odd-`k` path: `along`/`across` are already real
/// `float64` (the rotation itself ran in `f64`, matching `_cross_geometry`'s
/// `np.float64`-strong `sqrt2`); `c` stays `float32` (the reference's `c_k`
/// is always `float32`, and `c / 0.5`, `c - 0.5` run in `f32` before the
/// promoting multiply by the `float64`-strong `a_max`/`w_close - h0`).
#[inline]
#[allow(clippy::too_many_arguments)]
fn bar_ink_full64(
    along: f64,
    across: f64,
    c: f32,
    a_max: f64,
    w_close: f64,
    h0: f64,
    pen: f64,
) -> f64 {
    let phase1 = c <= 0.5;
    let c_over = c / 0.5;
    let a: f64 = if phase1 {
        a_max * (c_over as f64)
    } else {
        a_max
    };
    let c_minus = (c - 0.5) / 0.5;
    let hw: f64 = if phase1 {
        h0
    } else {
        h0 + (w_close - h0) * (c_minus as f64)
    };
    let hw = hw.min(pen * w_close);
    area_f64(across.abs(), hw) * area_f64(along.abs(), a)
}

/// Crosses' sweep odd-`k` path: `along`/`across` stay `float32` (the
/// sweep's own local `sqrt2` is `np.float32`-explicit), `c` is `float32`;
/// `a_max`/`w_close`/`h0`/`pen` are the `float64`-strong scalars the
/// reference's `_bar_offsets`/`_cross_geometry` carry for odd `k`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn bar_ink_mixed(
    along: f32,
    across: f32,
    c: f32,
    a_max: f64,
    w_close: f64,
    h0: f64,
    pen: f64,
) -> f64 {
    let phase1 = c <= 0.5;
    let c_over = c / 0.5;
    let a: f64 = if phase1 {
        a_max * (c_over as f64)
    } else {
        a_max
    };
    let c_minus = (c - 0.5) / 0.5;
    let hw: f64 = if phase1 {
        h0
    } else {
        h0 + (w_close - h0) * (c_minus as f64)
    };
    let hw = hw.min(pen * w_close);
    area_mixed(across.abs(), hw) * area_mixed(along.abs(), a)
}

// --- `lines` / `dashes` -----------------------------------------------------

#[inline]
#[allow(clippy::too_many_arguments)]
fn lines_ink(
    u: f32,
    v: f32,
    t_val: f32,
    k: usize,
    spec: &Spec,
    pen_f32: f32,
    wobble: Option<&LineWobbleCache>,
    best: &mut Best,
) -> f32 {
    let (layers, spacing, weight, jitter, seed) = (
        spec.layers,
        spec.spacing,
        spec.weight,
        spec.jitter,
        spec.seed,
    );
    let spacing_f32 = spacing as f32;
    let n0 = (v / spacing_f32).round_ties_even();
    let c_val = c_k(t_val, k, layers, weight);
    let stroke_h = c_val.min(pen_f32) * (((spacing + 1.0) / 2.0) as f32);

    if jitter > 0.0 {
        let wobble = wobble.expect("wobble cache built whenever jitter > 0");
        let disp = ((jitter * spacing / 2.0) as f32) * jitter_fade(c_val);
        let wavelength = WOBBLE_WAVELENGTH * spacing_f32;
        let x = u / wavelength;
        let i_f = x.floor();
        let frac = x - i_f;
        let i_i = i_f as i64;
        let smooth = frac * frac * (3.0f32 - 2.0f32 * frac);
        let n0_i = n0 as i64;

        let mut ink_not = 1.0f32;
        for dn in -1i64..=1 {
            let m_i = n0_i + dn;
            let m = n0 + (dn as f32);
            let delta = wobble_gather(wobble, m_i, i_i, smooth, disp);
            let d_m = (v - (m * spacing_f32 + delta)).abs();
            let ink = area32(d_m, stroke_h);
            best.offer(ink as f64, || mark_id(&[TAG_LINES, k as i64, m_i, seed]));
            ink_not *= 1.0 - ink;
        }
        1.0 - ink_not
    } else {
        let d = (v - n0 * spacing_f32).abs();
        let ink = area32(d, stroke_h);
        best.offer(ink as f64, || {
            mark_id(&[TAG_LINES, k as i64, n0 as i64, seed])
        });
        ink
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn dashes_ink(
    u: f32,
    v: f32,
    t_val: f32,
    k: usize,
    spec: &Spec,
    pen_f32: f32,
    wobble: Option<&LineWobbleCache>,
    phase: &PhaseCache,
    best: &mut Best,
) -> f32 {
    let (layers, spacing, weight, jitter, seed) = (
        spec.layers,
        spec.spacing,
        spec.weight,
        spec.jitter,
        spec.seed,
    );
    let spacing_f32 = spacing as f32;
    let n0 = (v / spacing_f32).round_ties_even();
    let c_val = c_k(t_val, k, layers, weight);
    let a = c_val.sqrt();
    let across_h = a.min(pen_f32) * (((spacing + 1.0) / 2.0) as f32);
    let period = (DASH_PERIOD * spacing) as f32;
    let along_h = a * ((period + 1.0f32) / 2.0f32);
    let dash_of = |u: f32, phi: f32| ((u + phi * period) / period).floor() as i64;

    if jitter > 0.0 {
        let wobble = wobble.expect("wobble cache built whenever jitter > 0");
        let disp = ((jitter * spacing / 2.0) as f32) * jitter_fade(c_val);
        let wavelength = WOBBLE_WAVELENGTH * spacing_f32;
        let x = u / wavelength;
        let i_f = x.floor();
        let frac = x - i_f;
        let i_i = i_f as i64;
        let smooth = frac * frac * (3.0f32 - 2.0f32 * frac);
        let n0_i = n0 as i64;

        let mut ink_not = 1.0f32;
        for dn in -1i64..=1 {
            let m_i = n0_i + dn;
            let m = n0 + (dn as f32);
            let delta = wobble_gather(wobble, m_i, i_i, smooth, disp);
            let d_m = (v - (m * spacing_f32 + delta)).abs();
            let ink_across = area32(d_m, across_h);

            let phi = phase_gather(phase, m_i);
            let e = (mod_f32(u + phi * period, period) - period / 2.0f32).abs();
            let ink_along = area32(e, along_h);

            best.offer((ink_across * ink_along) as f64, || {
                mark_id(&[TAG_DASHES, k as i64, m_i, dash_of(u, phi), seed])
            });
            ink_not *= 1.0 - ink_across * ink_along;
        }
        1.0 - ink_not
    } else {
        let d = (v - n0 * spacing_f32).abs();
        let ink_k = area32(d, across_h);

        let n0_i = n0 as i64;
        let phi = phase_gather(phase, n0_i);
        let e = (mod_f32(u + phi * period, period) - period / 2.0f32).abs();
        let ink = ink_k * area32(e, along_h);
        best.offer(ink as f64, || {
            mark_id(&[TAG_DASHES, k as i64, n0_i, dash_of(u, phi), seed])
        });
        ink
    }
}

// --- `stipple` ---------------------------------------------------------------

#[inline]
#[allow(clippy::too_many_arguments)]
fn stipple_ink(
    du: f32,
    dv: f32,
    c: f32,
    cu: i64,
    cv: i64,
    k: usize,
    seed: i64,
    spacing: f64,
    best: &mut Best,
) -> f32 {
    let h1 = hash01(&[cu, cv, k as i64, seed, 1]) as f32;
    let h2 = hash01(&[cu, cv, k as i64, seed, 2]) as f32;
    let h3 = hash01(&[cu, cv, k as i64, seed, 3]) as f32;

    let birth = STIPPLE_BIRTH;
    let beta = birth * h1;
    let r0 = (0.75f64.max(0.12 * spacing)) as f32;
    let r_close = ((spacing / 2.0f64.sqrt()) + 0.5) as f32;

    let r = if c < beta {
        0.0f32
    } else if c <= birth {
        r0
    } else {
        r0 + (r_close - r0) * (c - birth) / (1.0f32 - birth)
    };

    let j = 0.0f32.max(((spacing / 2.0) as f32) - r);
    let jx = (h2 - 0.5f32) * 2.0f32 * j;
    let jy = (h3 - 0.5f32) * 2.0f32 * j;
    let dist = hypot32(du - jx, dv - jy);

    let ink = if r <= 0.0 {
        0.0
    } else {
        (r - dist + 0.5).max(0.0).min(1.0)
    };
    best.offer(ink as f64, || {
        mark_id(&[TAG_STIPPLE, k as i64, cu, cv, seed])
    });
    ink
}

// --- `crosses` ---------------------------------------------------------------

/// Whether this config takes the neighbour sweep (arms that can reach past
/// their own cell, or a jittered mark).
#[inline]
fn takes_sweep(spec: &Spec) -> bool {
    let f1 = spec.cross_size * spec.cross_aspect;
    let f2 = spec.cross_size;
    f1.max(f2) > 1.0 || spec.jitter > 0.0
}

#[allow(clippy::too_many_arguments)]
fn crosses_layer_even(
    u: f32,
    v: f32,
    cos_t: f32,
    sin_t: f32,
    k: usize,
    spec: &Spec,
    layer: &LayerSpec,
    tone: &Tone,
    cache: Option<&CrossesCache>,
    best: &mut Best,
) -> f32 {
    let s = spec.spacing as f32;
    let o = CELL_OFFSETS[k];
    let f1 = spec.cross_size * spec.cross_aspect;
    let f2 = spec.cross_size;
    let a1_max = layer.reach * f1 + 0.5;
    let a2_max = layer.reach * f2 + 0.5;

    if !takes_sweep(spec) {
        let (du, dv, cu, cv, t_cell) = cell_lattice(u, v, o.0, o.1, s, cos_t, sin_t, tone);
        let c_val = c_k(t_cell, k, spec.layers, spec.weight);
        let a1_max32 = a1_max as f32;
        let a2_max32 = a2_max as f32;
        let bar1 = bar_ink_f32(du, dv, c_val, a1_max32, layer.w_close, layer.h0, spec.pen);
        let bar2 = bar_ink_f32(dv, du, c_val, a2_max32, layer.w_close, layer.h0, spec.pen);
        let ink = 1.0 - (1.0 - bar1) * (1.0 - bar2);
        best.offer(ink as f64, || {
            mark_id(&[TAG_CROSSES, k as i64, cu, cv, spec.seed])
        });
        ink
    } else {
        let cache = cache.expect("crosses cache built whenever the sweep path is taken");
        crosses_sweep_even(u, v, k, spec, layer, a1_max, a2_max, cache, best)
    }
}

#[allow(clippy::too_many_arguments)]
fn crosses_layer_odd(
    u: f32,
    v: f32,
    cos_t: f32,
    sin_t: f32,
    k: usize,
    spec: &Spec,
    layer: &LayerSpec,
    tone: &Tone,
    cache: Option<&CrossesCache>,
    best: &mut Best,
) -> f64 {
    let s = spec.spacing as f32;
    let o = CELL_OFFSETS[k];
    let f1 = spec.cross_size * spec.cross_aspect;
    let f2 = spec.cross_size;
    let a1_max = layer.reach * f1 + 0.5;
    let a2_max = layer.reach * f2 + 0.5;

    if !takes_sweep(spec) {
        let (du, dv, cu, cv, t_cell) = cell_lattice(u, v, o.0, o.1, s, cos_t, sin_t, tone);
        let c_val = c_k(t_cell, k, spec.layers, spec.weight);
        let sqrt2 = 2.0f64.sqrt();
        let sum = du + dv; // real f32 addition, rounded, exactly as the reference
        let diff = dv - du;
        let p = (sum as f64) / sqrt2;
        let r = (diff as f64) / sqrt2;
        let bar1 = bar_ink_full64(p, r, c_val, a1_max, layer.w_close, layer.h0, spec.pen);
        let bar2 = bar_ink_full64(r, p, c_val, a2_max, layer.w_close, layer.h0, spec.pen);
        let ink = 1.0 - (1.0 - bar1) * (1.0 - bar2);
        best.offer(ink, || mark_id(&[TAG_CROSSES, k as i64, cu, cv, spec.seed]));
        ink
    } else {
        let cache = cache.expect("crosses cache built whenever the sweep path is taken");
        crosses_sweep_odd(u, v, k, spec, layer, a1_max, a2_max, cache, best)
    }
}

#[allow(clippy::too_many_arguments)]
fn crosses_sweep_even(
    u: f32,
    v: f32,
    k: usize,
    spec: &Spec,
    layer: &LayerSpec,
    a1_max: f64,
    a2_max: f64,
    cache: &CrossesCache,
    best: &mut Best,
) -> f32 {
    let s = spec.spacing as f32;
    let o = CELL_OFFSETS[k];
    let (du, dv, cu, cv) = cell_indices(u, v, o.0, o.1, s);
    let a1_max32 = a1_max as f32;
    let a2_max32 = a2_max as f32;

    let mut not_bar1 = 1.0f32;
    let mut not_bar2 = 1.0f32;
    for &(di, dj, in1, in2) in &layer.offsets {
        let cu_n = cu + di;
        let cv_n = cv + dj;
        let (c_n, ju_n, jv_n) = crosses_cache_gather(cache, cu_n, cv_n, spec.jitter);

        let du_n = du - (di as f32) * s - ju_n;
        let dv_n = dv - (dj as f32) * s - jv_n;

        let mut ink1 = 0.0f32;
        let mut ink2 = 0.0f32;
        if in1 {
            ink1 = bar_ink_f32(du_n, dv_n, c_n, a1_max32, layer.w_close, layer.h0, spec.pen);
            not_bar1 *= 1.0 - ink1;
        }
        if in2 {
            ink2 = bar_ink_f32(dv_n, du_n, c_n, a2_max32, layer.w_close, layer.h0, spec.pen);
            not_bar2 *= 1.0 - ink2;
        }
        best.offer(1.0 - ((1.0 - ink1) * (1.0 - ink2)) as f64, || {
            mark_id(&[TAG_CROSSES, k as i64, cu_n, cv_n, spec.seed])
        });
    }

    let bar1_union = 1.0 - not_bar1;
    let bar2_union = 1.0 - not_bar2;
    1.0 - (1.0 - bar1_union) * (1.0 - bar2_union)
}

#[allow(clippy::too_many_arguments)]
fn crosses_sweep_odd(
    u: f32,
    v: f32,
    k: usize,
    spec: &Spec,
    layer: &LayerSpec,
    a1_max: f64,
    a2_max: f64,
    cache: &CrossesCache,
    best: &mut Best,
) -> f64 {
    let s = spec.spacing as f32;
    let o = CELL_OFFSETS[k];
    let (du, dv, cu, cv) = cell_indices(u, v, o.0, o.1, s);
    let w_close = layer.w_close;
    let h0 = layer.h0;
    let pen = spec.pen;
    let sqrt2_f32 = 2.0f64.sqrt() as f32; // sweep's own local sqrt2 is np.float32-explicit

    let mut not_bar1 = 1.0f64;
    let mut not_bar2 = 1.0f64;
    for &(di, dj, in1, in2) in &layer.offsets {
        let cu_n = cu + di;
        let cv_n = cv + dj;
        let (c_n, ju_n, jv_n) = crosses_cache_gather(cache, cu_n, cv_n, spec.jitter);

        let du_n = du - (di as f32) * s - ju_n;
        let dv_n = dv - (dj as f32) * s - jv_n;
        let sum = du_n + dv_n;
        let diff = dv_n - du_n;
        let p_n = sum / sqrt2_f32;
        let r_n = diff / sqrt2_f32;

        let mut ink1 = 0.0f64;
        let mut ink2 = 0.0f64;
        if in1 {
            ink1 = bar_ink_mixed(p_n, r_n, c_n, a1_max, w_close, h0, pen);
            not_bar1 *= 1.0 - ink1;
        }
        if in2 {
            ink2 = bar_ink_mixed(r_n, p_n, c_n, a2_max, w_close, h0, pen);
            not_bar2 *= 1.0 - ink2;
        }
        best.offer(1.0 - (1.0 - ink1) * (1.0 - ink2), || {
            mark_id(&[TAG_CROSSES, k as i64, cu_n, cv_n, spec.seed])
        });
    }

    let bar1_union = 1.0 - not_bar1;
    let bar2_union = 1.0 - not_bar2;
    1.0 - (1.0 - bar1_union) * (1.0 - bar2_union)
}

// --- per-layer caches ---------------------------------------------------
//
// A per-pixel `hash01`/`cell_centre_tone` call recomputes a value that is a
// pure function of a lattice index (line index, wavelength cell, cell
// lattice `(cu, cv)`) shared by every pixel that lands on it — the same
// observation the reference's own story 7 acts on (module docstring), just
// applied over the *whole* image at once (the kernel is not row-banded) and
// entirely as a performance measure: every gather below reads a value
// `build_layer_runtime` already computed by calling the exact same
// functions (`hash01`, `cell_centre_tone`, `c_k`) with the exact same
// integer inputs a direct per-pixel call would use, so it cannot change a
// single bit of output — only how many times the work happens. Measured
// necessary (hatch-kernel.md's shipped note): direct per-pixel hashing
// missed the epic's `crosses`/`lines` budgets by 3x/2x.

/// Bounding `(u_min, u_max, v_min, v_max)` a layer's rotated coordinates
/// take anywhere in the image: `u`/`v` are affine in `(x, y)`, so their
/// extrema over the pixel rectangle occur at one of its four corners.
#[inline]
fn corner_extrema(
    w: usize,
    h: usize,
    ox: f64,
    oy: f64,
    cos_t: f32,
    sin_t: f32,
) -> (f32, f32, f32, f32) {
    let (x0, x1) = (ox as f32, ((w - 1) as f64 + ox) as f32);
    let (y0, y1) = (oy as f32, ((h - 1) as f64 + oy) as f32);
    let xs = [x0, x1, x0, x1];
    let ys = [y0, y0, y1, y1];
    let mut u_min = f32::INFINITY;
    let mut u_max = f32::NEG_INFINITY;
    let mut v_min = f32::INFINITY;
    let mut v_max = f32::NEG_INFINITY;
    for i in 0..4 {
        let u = xs[i] * cos_t + ys[i] * sin_t;
        let v = -xs[i] * sin_t + ys[i] * cos_t;
        u_min = u_min.min(u);
        u_max = u_max.max(u);
        v_min = v_min.min(v);
        v_max = v_max.max(v);
    }
    (u_min, u_max, v_min, v_max)
}

/// `lines`/`dashes`' wobble hash grid (mirrors `_wobble_grid`), built once
/// over the whole image's `(m, i)` index range rather than per pixel. `m`
/// is the line index (`v_min..v_max` rounded, padded for `dn in -1..=1`);
/// `i` is the wavelength-cell index (`u_min..u_max`, padded `+1` so the
/// same grid gathers both `g0` (`i`) and `g1` (`i + 1`), matching
/// `_wobble_grid`'s own `i_hi = i.max() + 1`).
struct LineWobbleCache {
    m_lo: i64,
    i_lo: i64,
    n_i: i64,
    grid: Vec<f32>,
}

/// `dashes`' per-line phase hash grid (mirrors `_phase_grid`).
struct PhaseCache {
    m_lo: i64,
    grid: Vec<f32>,
}

#[inline]
fn line_m_range(v_min: f32, v_max: f32, spacing_f32: f32) -> (i64, i64) {
    let n0_min = (v_min / spacing_f32).round_ties_even();
    let n0_max = (v_max / spacing_f32).round_ties_even();
    (n0_min as i64 - 2, n0_max as i64 + 2) // -2/+2: dn in -1..=1, plus a rounding margin
}

#[inline]
fn wobble_i_range(u_min: f32, u_max: f32, wavelength: f32) -> (i64, i64) {
    let i_min = (u_min / wavelength).floor();
    let i_max = (u_max / wavelength).floor();
    (i_min as i64 - 1, i_max as i64 + 2) // -1 margin; +2 so `i + 1` (g1) stays in range
}

fn build_wobble_cache(
    spacing_f32: f32,
    k: usize,
    seed: i64,
    u_min: f32,
    u_max: f32,
    v_min: f32,
    v_max: f32,
) -> LineWobbleCache {
    let wavelength = WOBBLE_WAVELENGTH * spacing_f32;
    let (i_lo, i_hi) = wobble_i_range(u_min, u_max, wavelength);
    let (m_lo, m_hi) = line_m_range(v_min, v_max, spacing_f32);
    let n_i = i_hi - i_lo + 1;
    let n_m = m_hi - m_lo + 1;
    let mut grid = vec![0f32; (n_m * n_i) as usize];
    for mi in 0..n_m {
        let m = m_lo + mi;
        for ii in 0..n_i {
            let iv = i_lo + ii;
            let hv = hash01(&[m, iv, k as i64, seed, 4]) as f32;
            grid[(mi * n_i + ii) as usize] = hv;
        }
    }
    LineWobbleCache {
        m_lo,
        i_lo,
        n_i,
        grid,
    }
}

fn build_phase_cache(k: usize, seed: i64, v_min: f32, v_max: f32, spacing_f32: f32) -> PhaseCache {
    let (m_lo, m_hi) = line_m_range(v_min, v_max, spacing_f32);
    let n_m = m_hi - m_lo + 1;
    let mut grid = vec![0f32; n_m as usize];
    for mi in 0..n_m {
        let m = m_lo + mi;
        grid[mi as usize] = hash01(&[m, k as i64, seed]) as f32;
    }
    PhaseCache { m_lo, grid }
}

#[inline]
fn wobble_gather(cache: &LineWobbleCache, m_i: i64, i_i: i64, smooth: f32, disp: f32) -> f32 {
    let idx = ((m_i - cache.m_lo) * cache.n_i + (i_i - cache.i_lo)) as usize;
    let g0 = 2.0f32 * cache.grid[idx] - 1.0f32;
    let g1 = 2.0f32 * cache.grid[idx + 1] - 1.0f32;
    let wv = g0 + (g1 - g0) * smooth;
    disp * wv
}

#[inline]
fn phase_gather(cache: &PhaseCache, m_i: i64) -> f32 {
    cache.grid[(m_i - cache.m_lo) as usize]
}

/// `crosses`' sweep per-cell cache (mirrors `_crosses_ink_sweep`'s own
/// per-layer grid, story 7): `c_n_grid` is `_c_k` at every neighbour cell
/// the whole image's offset sweep can reach; `ju_grid`/`jv_grid` (only
/// built when `jitter > 0`) are that cell's own jitter displacement.
struct CrossesCache {
    cu_lo: i64,
    cv_lo: i64,
    n_v: i64,
    c_n_grid: Vec<f32>,
    ju_grid: Vec<f32>,
    jv_grid: Vec<f32>,
}

#[inline]
fn cell_index_range(min_val: f32, max_val: f32, s: f32, o: f32) -> (i64, i64) {
    let lo = (min_val / s - o).floor() as i64 - 2;
    let hi = (max_val / s - o).ceil() as i64 + 2;
    (lo, hi)
}

#[allow(clippy::too_many_arguments)]
fn build_crosses_cache(
    k: usize,
    spec: &Spec,
    layer: &LayerSpec,
    cos_t: f32,
    sin_t: f32,
    tone: &Tone,
    u_min: f32,
    u_max: f32,
    v_min: f32,
    v_max: f32,
) -> CrossesCache {
    let s = spec.spacing as f32;
    let o = CELL_OFFSETS[k];

    let (cu_img_lo, cu_img_hi) = cell_index_range(u_min, u_max, s, o.0);
    let (cv_img_lo, cv_img_hi) = cell_index_range(v_min, v_max, s, o.1);

    let di_lo = layer.offsets.iter().map(|&(di, ..)| di).min().unwrap_or(0);
    let di_hi = layer.offsets.iter().map(|&(di, ..)| di).max().unwrap_or(0);
    let dj_lo = layer
        .offsets
        .iter()
        .map(|&(_, dj, ..)| dj)
        .min()
        .unwrap_or(0);
    let dj_hi = layer
        .offsets
        .iter()
        .map(|&(_, dj, ..)| dj)
        .max()
        .unwrap_or(0);

    let cu_lo = cu_img_lo + di_lo;
    let cu_hi = cu_img_hi + di_hi;
    let cv_lo = cv_img_lo + dj_lo;
    let cv_hi = cv_img_hi + dj_hi;
    let n_v = cv_hi - cv_lo + 1;
    let n_u = cu_hi - cu_lo + 1;

    let d_disp = (spec.jitter * spec.spacing / 2.0) as f32;
    let mut c_n_grid = vec![0f32; (n_u * n_v) as usize];
    let mut ju_grid = if spec.jitter > 0.0 {
        vec![0f32; (n_u * n_v) as usize]
    } else {
        Vec::new()
    };
    let mut jv_grid = if spec.jitter > 0.0 {
        vec![0f32; (n_u * n_v) as usize]
    } else {
        Vec::new()
    };

    for ui in 0..n_u {
        let cu_n = cu_lo + ui;
        for vi in 0..n_v {
            let cv_n = cv_lo + vi;
            let idx = (ui * n_v + vi) as usize;
            let u_centre_n = (cu_n as f32 + o.0) * s;
            let v_centre_n = (cv_n as f32 + o.1) * s;
            let t_cell_n = cell_centre_tone(u_centre_n, v_centre_n, cos_t, sin_t, tone);
            let c_n = c_k(t_cell_n, k, spec.layers, spec.weight);
            c_n_grid[idx] = c_n;
            if spec.jitter > 0.0 {
                let disp_n = d_disp * jitter_fade(c_n);
                let h5 = hash01(&[cu_n, cv_n, k as i64, spec.seed, 5]) as f32;
                let h6 = hash01(&[cu_n, cv_n, k as i64, spec.seed, 6]) as f32;
                ju_grid[idx] = disp_n * (2.0f32 * h5 - 1.0f32);
                jv_grid[idx] = disp_n * (2.0f32 * h6 - 1.0f32);
            }
        }
    }

    CrossesCache {
        cu_lo,
        cv_lo,
        n_v,
        c_n_grid,
        ju_grid,
        jv_grid,
    }
}

#[inline]
fn crosses_cache_gather(
    cache: &CrossesCache,
    cu_n: i64,
    cv_n: i64,
    jitter: f64,
) -> (f32, f32, f32) {
    let idx = ((cu_n - cache.cu_lo) * cache.n_v + (cv_n - cache.cv_lo)) as usize;
    let c_n = cache.c_n_grid[idx];
    let (ju_n, jv_n) = if jitter > 0.0 {
        (cache.ju_grid[idx], cache.jv_grid[idx])
    } else {
        (0.0f32, 0.0f32)
    };
    (c_n, ju_n, jv_n)
}

/// One layer's precomputed caches — `None` for whichever this pattern/
/// config doesn't need (e.g. no wobble cache at `jitter == 0`, no crosses
/// cache outside the sweep path).
struct LayerRuntime {
    wobble: Option<LineWobbleCache>,
    phase: Option<PhaseCache>,
    crosses: Option<CrossesCache>,
}

fn build_layer_runtime(spec: &Spec, k: usize, tone: &Tone, ox: f64, oy: f64) -> LayerRuntime {
    let layer = &spec.layer[k];
    let cos_t = layer.cos_t;
    let sin_t = layer.sin_t;
    let (u_min, u_max, v_min, v_max) = corner_extrema(tone.w, tone.h, ox, oy, cos_t, sin_t);
    let spacing_f32 = spec.spacing as f32;

    let mut wobble = None;
    let mut phase = None;
    let mut crosses = None;

    match spec.pattern {
        Pattern::Lines => {
            if spec.jitter > 0.0 {
                wobble = Some(build_wobble_cache(
                    spacing_f32,
                    k,
                    spec.seed,
                    u_min,
                    u_max,
                    v_min,
                    v_max,
                ));
            }
        }
        Pattern::Dashes => {
            if spec.jitter > 0.0 {
                wobble = Some(build_wobble_cache(
                    spacing_f32,
                    k,
                    spec.seed,
                    u_min,
                    u_max,
                    v_min,
                    v_max,
                ));
            }
            phase = Some(build_phase_cache(k, spec.seed, v_min, v_max, spacing_f32));
        }
        Pattern::Crosses => {
            if takes_sweep(spec) {
                crosses = Some(build_crosses_cache(
                    k, spec, layer, cos_t, sin_t, tone, u_min, u_max, v_min, v_max,
                ));
            }
        }
        Pattern::Stipple => {}
    }

    LayerRuntime {
        wobble,
        phase,
        crosses,
    }
}

fn build_all_layer_runtimes(spec: &Spec, tone: &Tone, ox: f64, oy: f64) -> Vec<LayerRuntime> {
    #[cfg(feature = "parallel")]
    {
        (0..spec.layers)
            .into_par_iter()
            .map(|k| build_layer_runtime(spec, k, tone, ox, oy))
            .collect()
    }
    #[cfg(not(feature = "parallel"))]
    {
        (0..spec.layers)
            .map(|k| build_layer_runtime(spec, k, tone, ox, oy))
            .collect()
    }
}

// --- per-pixel dispatch -----------------------------------------------------

/// What one render call works with: the resolved spec, the tone raster and the
/// raster offset (`origin * scale`) of its top-left pixel.
struct Ctx<'a> {
    spec: &'a Spec,
    tone: Tone<'a>,
    ox: f64,
    oy: f64,
}

fn compute_pixel_f32(
    ctx: &Ctx,
    runtimes: &[LayerRuntime],
    y: usize,
    x: usize,
    best: &mut Best,
) -> f32 {
    let spec = ctx.spec;
    let tone = &ctx.tone;
    let xs = (x as f64 + ctx.ox) as f32;
    let ys = (y as f64 + ctx.oy) as f32;
    let pen_f32 = spec.pen as f32;
    let mut coverage = 0.0f32;

    for k in 0..spec.layers {
        let layer = &spec.layer[k];
        let rt = &runtimes[k];
        let cos_t = layer.cos_t;
        let sin_t = layer.sin_t;
        let u = xs * cos_t + ys * sin_t;
        let v = -xs * sin_t + ys * cos_t;

        let ink_k = match spec.pattern {
            Pattern::Lines => {
                let t_val = tone.t[y * tone.w + x];
                lines_ink(u, v, t_val, k, spec, pen_f32, rt.wobble.as_ref(), best)
            }
            Pattern::Dashes => {
                let t_val = tone.t[y * tone.w + x];
                dashes_ink(
                    u,
                    v,
                    t_val,
                    k,
                    spec,
                    pen_f32,
                    rt.wobble.as_ref(),
                    rt.phase
                        .as_ref()
                        .expect("phase cache always built for dashes"),
                    best,
                )
            }
            Pattern::Stipple => {
                let o = CELL_OFFSETS[k];
                let s = spec.spacing as f32;
                let (du, dv, cu, cv, t_cell) = cell_lattice(u, v, o.0, o.1, s, cos_t, sin_t, tone);
                let c_val = c_k(t_cell, k, spec.layers, spec.weight);
                stipple_ink(du, dv, c_val, cu, cv, k, spec.seed, spec.spacing, best)
            }
            Pattern::Crosses => crosses_layer_even(
                u,
                v,
                cos_t,
                sin_t,
                k,
                spec,
                layer,
                tone,
                rt.crosses.as_ref(),
                best,
            ),
        };

        coverage = 1.0 - (1.0 - coverage) * (1.0 - ink_k);
    }

    coverage
}

fn compute_pixel_crosses_f64(
    ctx: &Ctx,
    runtimes: &[LayerRuntime],
    y: usize,
    x: usize,
    best: &mut Best,
) -> f64 {
    let spec = ctx.spec;
    let tone = &ctx.tone;
    let xs = (x as f64 + ctx.ox) as f32;
    let ys = (y as f64 + ctx.oy) as f32;
    let mut coverage = 0.0f64;

    for k in 0..spec.layers {
        let layer = &spec.layer[k];
        let rt = &runtimes[k];
        let cos_t = layer.cos_t;
        let sin_t = layer.sin_t;
        let u = xs * cos_t + ys * sin_t;
        let v = -xs * sin_t + ys * cos_t;

        if k % 2 == 0 {
            let ink_k = crosses_layer_even(
                u,
                v,
                cos_t,
                sin_t,
                k,
                spec,
                layer,
                tone,
                rt.crosses.as_ref(),
                best,
            );
            coverage = 1.0 - (1.0 - coverage) * (1.0 - (ink_k as f64));
        } else {
            let ink_k = crosses_layer_odd(
                u,
                v,
                cos_t,
                sin_t,
                k,
                spec,
                layer,
                tone,
                rt.crosses.as_ref(),
                best,
            );
            coverage = 1.0 - (1.0 - coverage) * (1.0 - ink_k);
        }
    }

    coverage
}

// --- rows ---------------------------------------------------------------------

/// Runs `f(y, row, marks_row)` over every row, on rayon with the `parallel`
/// feature and in order without it.
fn for_rows<T: Send>(
    out: &mut [T],
    marks: Option<&mut [u32]>,
    w: usize,
    f: impl Fn(usize, &mut [T], Option<&mut [u32]>) + Sync + Send,
) {
    #[cfg(feature = "parallel")]
    {
        match marks {
            Some(m) => out
                .par_chunks_mut(w)
                .zip(m.par_chunks_mut(w))
                .enumerate()
                .for_each(|(y, (row, mrow))| f(y, row, Some(mrow))),
            None => out
                .par_chunks_mut(w)
                .enumerate()
                .for_each(|(y, row)| f(y, row, None)),
        }
    }
    #[cfg(not(feature = "parallel"))]
    {
        match marks {
            Some(m) => out
                .chunks_mut(w)
                .zip(m.chunks_mut(w))
                .enumerate()
                .for_each(|(y, (row, mrow))| f(y, row, Some(mrow))),
            None => out
                .chunks_mut(w)
                .enumerate()
                .for_each(|(y, row)| f(y, row, None)),
        }
    }
}

/// The f32 render: every pattern except crosses with two or more layers.
pub(super) fn render_f32(
    spec: &Spec,
    t: &[f32],
    w: usize,
    h: usize,
    (ox, oy): (f64, f64),
    out: &mut [f32],
    marks: Option<&mut [u32]>,
) {
    let tone = Tone {
        t,
        w,
        h,
        ox: ox.round_ties_even() as f32,
        oy: oy.round_ties_even() as f32,
    };
    let runtimes = build_all_layer_runtimes(spec, &tone, ox, oy);
    let ctx = Ctx { spec, tone, ox, oy };
    let on = marks.is_some();
    for_rows(out, marks, w, |y, row, mut mrow| {
        for (x, cell) in row.iter_mut().enumerate() {
            let mut best = Best {
                on,
                ink: 0.0,
                id: 0,
            };
            *cell = compute_pixel_f32(&ctx, &runtimes, y, x, &mut best);
            if let Some(m) = mrow.as_deref_mut() {
                m[x] = best.id;
            }
        }
    });
}

/// The f64 render: crosses with two or more layers.
pub(super) fn render_f64(
    spec: &Spec,
    t: &[f32],
    w: usize,
    h: usize,
    (ox, oy): (f64, f64),
    out: &mut [f64],
    marks: Option<&mut [u32]>,
) {
    let tone = Tone {
        t,
        w,
        h,
        ox: ox.round_ties_even() as f32,
        oy: oy.round_ties_even() as f32,
    };
    let runtimes = build_all_layer_runtimes(spec, &tone, ox, oy);
    let ctx = Ctx { spec, tone, ox, oy };
    let on = marks.is_some();
    for_rows(out, marks, w, |y, row, mut mrow| {
        for (x, cell) in row.iter_mut().enumerate() {
            let mut best = Best {
                on,
                ink: 0.0,
                id: 0,
            };
            *cell = compute_pixel_crosses_f64(&ctx, &runtimes, y, x, &mut best);
            if let Some(m) = mrow.as_deref_mut() {
                m[x] = best.id;
            }
        }
    });
}
