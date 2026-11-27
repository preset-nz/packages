//! The identity frame against Oblique's kernel: bytes, precisions, resolved
//! specs and mark ids. The fixtures come from `scripts/gen_fixtures.py`.

#![allow(clippy::needless_range_loop)]

mod common;

use common::*;
use preset_modifiers::hatch::{coverage_precision, Frame, Precision};

#[test]
fn identity_frame_equals_the_fixtures_byte_for_byte() {
    let index = json("fixtures.json");
    let outputs = read("outputs.bin");
    let mut f64_seen = 0;
    for c in index.as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let (w, h) = (
            c["w"].as_u64().unwrap() as usize,
            c["h"].as_u64().unwrap() as usize,
        );
        let tone = f32s(&read(&format!("tones/{}.bin", c["tone"].as_str().unwrap())));
        let hatch = hatch_from(&c["params"]);
        let want = &outputs[c["offset"].as_u64().unwrap() as usize..]
            [..c["length"].as_u64().unwrap() as usize];

        let got = run(&tone, w, h, &hatch, &Frame::IDENTITY, None);
        let want_f64 = c["dtype"] == "float64";
        assert_eq!(matches!(got, Cov::F64(_)), want_f64, "{name}: precision");
        assert_eq!(
            coverage_precision(&hatch.resolve()) == Precision::F64,
            want_f64,
            "{name}"
        );
        f64_seen += want_f64 as usize;
        assert!(
            got.bytes() == want,
            "{name}: bytes differ from Oblique's kernel"
        );

        // Asking for ids never moves coverage, and every inked pixel has one.
        let mut marks = vec![0u32; w * h];
        let with = run(&tone, w, h, &hatch, &Frame::IDENTITY, Some(&mut marks));
        assert!(with.bytes() == want, "{name}: marks changed coverage");
        for i in 0..w * h {
            assert!(
                !with.positive(i) || marks[i] != 0,
                "{name}: pixel {i} is inked and has no mark"
            );
        }
    }
    assert!(f64_seen >= 8, "the matrix must cover the f64 case");
}

#[test]
fn resolved_specs_equal_oblique_s_bit_for_bit() {
    let index = json("specs.json");
    let bits = f64s(&read("specs.bin"));
    for (i, s) in index.as_array().unwrap().iter().enumerate() {
        let (off, n) = (
            s["offset"].as_u64().unwrap() as usize,
            s["count"].as_u64().unwrap() as usize,
        );
        let want = &bits[off..off + n];
        let got = hatch_from(&s["params"]).resolve().dump();
        assert_eq!(got.len(), want.len(), "spec {i} {}", s["params"]);
        for (j, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(
                g.to_bits(),
                w.to_bits(),
                "spec {i} value {j}: {} vs {} for {}",
                g,
                w,
                s["params"]
            );
        }
    }
}

#[test]
fn mark_ids_match_the_golden_checksums() {
    // The ids are new with this crate, so the golden file is ours: rewrite it
    // with UPDATE_MARKS=1 when the id scheme changes on purpose. The wasm check
    // compares against the same file.
    let index = json("fixtures.json");
    let mut sums = serde_json::Map::new();
    for c in index.as_array().unwrap() {
        let (w, h) = (
            c["w"].as_u64().unwrap() as usize,
            c["h"].as_u64().unwrap() as usize,
        );
        let tone = f32s(&read(&format!("tones/{}.bin", c["tone"].as_str().unwrap())));
        let mut marks = vec![0u32; w * h];
        run(
            &tone,
            w,
            h,
            &hatch_from(&c["params"]),
            &Frame::IDENTITY,
            Some(&mut marks),
        );
        sums.insert(c["name"].as_str().unwrap().to_string(), fnv(&marks).into());
    }
    let path = dir().join("marks.json");
    if std::env::var_os("UPDATE_MARKS").is_some() {
        std::fs::write(&path, serde_json::to_string_pretty(&sums).unwrap() + "\n").unwrap();
    }
    assert_eq!(
        json("marks.json"),
        serde_json::Value::Object(sums),
        "mark ids moved"
    );
}

#[test]
fn q_cap_matches_powf() {
    // The kernel's table for `layers ** (-1 / (layers - 1))`, against the
    // platform's powf: the table exists so wasm32 needs no libm for it.
    for layers in 2..=4u32 {
        let q = 1.0 - (layers as f64).powf(-1.0 / ((layers - 1) as f64));
        let table = [
            0x3fe0000000000000u64,
            0x3fdb0cb174df99c8,
            0x3fd7aeba0ce51aea,
        ][layers as usize - 2];
        assert_eq!(q.to_bits(), table, "layers {layers}");
    }
}
