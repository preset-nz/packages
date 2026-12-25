//! preset-modifiers over a shared buffer: plain exported functions, no
//! wasm-bindgen, the shape Map & Territory's render worker uses. Only
//! `scripts/verify-wasm.mjs` calls it here.
//!
//! The host allocates with `alloc`, writes the tone field, the params and the
//! output buffers into memory, calls `hatch`, and re-reads `memory.buffer`.

use preset_modifiers::hatch::{self as h, Coverage, Frame, Hatch, Pattern, Precision};
use preset_modifiers::noise::Perlin;

/// A leaked, 8-byte aligned, zeroed buffer of at least `bytes` bytes.
#[no_mangle]
pub extern "C" fn alloc(bytes: usize) -> *mut u8 {
    let v = vec![0u64; bytes.div_ceil(8)];
    Box::leak(v.into_boxed_slice()).as_mut_ptr() as *mut u8
}

/// Params, as f64: pattern (0 lines, 1 dashes, 2 crosses, 3 stipple), layers,
/// spacing, angle, weight, pen, cross_size, cross_aspect, jitter, seed, then
/// the frame: origin x, origin y, scale.
pub const PARAMS: usize = 13;

fn parse(p: &[f64]) -> (Hatch, Frame) {
    let pattern = match p[0] as i64 {
        0 => Pattern::Lines,
        1 => Pattern::Dashes,
        2 => Pattern::Crosses,
        _ => Pattern::Stipple,
    };
    (
        Hatch {
            pattern,
            layers: p[1] as u8,
            spacing: p[2],
            angle: p[3],
            weight: p[4],
            pen: p[5],
            cross_size: p[6],
            cross_aspect: p[7],
            jitter: p[8],
            seed: p[9] as i64,
        },
        Frame {
            origin: (p[10], p[11]),
            scale: p[12],
        },
    )
}

/// Hatches the `w` x `h` tone at `t_ptr` into `out_ptr` (w*h*4 bytes, or w*h*8
/// when this returns 1) and, unless `marks_ptr` is 0, the mark ids into
/// `marks_ptr` (w*h*4 bytes).
///
/// # Safety
/// Every pointer must come from `alloc` with room for what is described above.
#[no_mangle]
pub unsafe extern "C" fn hatch(
    t_ptr: *const f32,
    w: usize,
    height: usize,
    params_ptr: *const f64,
    out_ptr: *mut u8,
    marks_ptr: *mut u32,
) -> u32 {
    let t = std::slice::from_raw_parts(t_ptr, w * height);
    let (hatch, frame) = parse(std::slice::from_raw_parts(params_ptr, PARAMS));
    let spec = hatch.resolve();
    let marks = if marks_ptr.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts_mut(marks_ptr, w * height))
    };
    match h::coverage_precision(&spec) {
        Precision::F32 => {
            let out = std::slice::from_raw_parts_mut(out_ptr as *mut f32, w * height);
            h::hatch(t, w, height, &spec, &frame, Coverage::F32(out), marks);
            0
        }
        Precision::F64 => {
            let out = std::slice::from_raw_parts_mut(out_ptr as *mut f64, w * height);
            h::hatch(t, w, height, &spec, &frame, Coverage::F64(out), marks);
            1
        }
    }
}

/// Writes `Spec::dump` of the resolved params to `out_ptr` and returns how many
/// f64s it wrote (`cap` is the room, in f64s).
///
/// # Safety
/// `params_ptr` and `out_ptr` must come from `alloc`.
#[no_mangle]
pub unsafe extern "C" fn spec_dump(params_ptr: *const f64, out_ptr: *mut f64, cap: usize) -> usize {
    let (hatch, _) = parse(std::slice::from_raw_parts(params_ptr, PARAMS));
    let dump = hatch.resolve().dump();
    assert!(dump.len() <= cap, "spec dump does not fit");
    std::slice::from_raw_parts_mut(out_ptr, dump.len()).copy_from_slice(&dump);
    dump.len()
}

/// `n` points of `dim` coordinates each at `points_ptr`, sampled with the seed
/// text at `seed_ptr`: writes `n` raw values, then `n` normalised ones.
///
/// # Safety
/// Every pointer must come from `alloc`: `seed_len` bytes of UTF-8, `n * dim`
/// f64s of points and room for `2 * n` f64s out.
#[no_mangle]
pub unsafe extern "C" fn noise(
    seed_ptr: *const u8,
    seed_len: usize,
    dim: usize,
    points_ptr: *const f64,
    n: usize,
    out_ptr: *mut f64,
) {
    let seed = std::str::from_utf8(std::slice::from_raw_parts(seed_ptr, seed_len));
    let noise = Perlin::new(seed.expect("a UTF-8 seed"));
    let points = std::slice::from_raw_parts(points_ptr, n * dim);
    let (raw, normalized) = std::slice::from_raw_parts_mut(out_ptr, 2 * n).split_at_mut(n);
    for (i, p) in points.chunks_exact(dim).enumerate() {
        (raw[i], normalized[i]) = match *p {
            [x] => (noise.noise_1d(x), noise.normalized_1d(x)),
            [x, y] => (noise.noise_2d(x, y), noise.normalized_2d(x, y)),
            [x, y, z] => (noise.noise_3d(x, y, z), noise.normalized_3d(x, y, z)),
            _ => unreachable!("one to three coordinates"),
        };
    }
}
