#![allow(dead_code, clippy::chunks_exact_to_as_chunks)]
//! Fixture loading shared by the integration tests.

use preset_modifiers::hatch::{Hatch, Pattern};
use serde_json::Value;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub fn read(name: &str) -> Vec<u8> {
    std::fs::read(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn json(name: &str) -> Value {
    serde_json::from_slice(&read(name)).unwrap()
}

pub fn hatch_from(p: &Value) -> Hatch {
    let f = |k: &str| p[k].as_f64().unwrap_or_else(|| panic!("missing {k}"));
    Hatch {
        pattern: match p["pattern"].as_str().unwrap() {
            "lines" => Pattern::Lines,
            "dashes" => Pattern::Dashes,
            "crosses" => Pattern::Crosses,
            "stipple" => Pattern::Stipple,
            other => panic!("pattern {other}"),
        },
        layers: p["layers"].as_u64().unwrap() as u8,
        spacing: f("spacing"),
        angle: f("angle"),
        weight: f("weight"),
        pen: f("pen"),
        cross_size: f("cross_size"),
        cross_aspect: f("cross_aspect"),
        jitter: f("jitter"),
        seed: p["seed"].as_i64().unwrap(),
    }
}

pub fn f32s(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

pub fn f64s(bytes: &[u8]) -> Vec<f64> {
    bytes
        .chunks_exact(8)
        .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

/// FNV-1a over little-endian u32s: the checksum the mark-id golden file and
/// `scripts/verify-wasm.mjs` share.
pub fn fnv(marks: &[u32]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for m in marks {
        for b in m.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}

pub enum Cov {
    F32(Vec<f32>),
    F64(Vec<f64>),
}

impl Cov {
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Cov::F32(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
            Cov::F64(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        }
    }
    pub fn positive(&self, i: usize) -> bool {
        match self {
            Cov::F32(v) => v[i] > 0.0,
            Cov::F64(v) => v[i] > 0.0,
        }
    }
}

/// Runs the kernel in whichever precision the spec asks for.
pub fn run(
    t: &[f32],
    w: usize,
    h: usize,
    hatch: &Hatch,
    frame: &preset_modifiers::hatch::Frame,
    marks: Option<&mut [u32]>,
) -> Cov {
    use preset_modifiers::hatch::{coverage_precision, hatch as run_hatch, Coverage, Precision};
    let spec = hatch.resolve();
    match coverage_precision(&spec) {
        Precision::F32 => {
            let mut out = vec![0f32; w * h];
            run_hatch(t, w, h, &spec, frame, Coverage::F32(&mut out), marks);
            Cov::F32(out)
        }
        Precision::F64 => {
            let mut out = vec![0f64; w * h];
            run_hatch(t, w, h, &spec, frame, Coverage::F64(&mut out), marks);
            Cov::F64(out)
        }
    }
}
