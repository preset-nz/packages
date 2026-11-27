//! Frames: a crop hatched with its own frame equals the same pixels of the full
//! render, bit for bit, at any scale; ids follow; a scale is a longer spacing.

#![allow(clippy::manual_is_multiple_of)]

mod common;

use common::*;
use preset_modifiers::hatch::{Frame, Hatch, Pattern};

fn tone_field(w: usize, h: usize) -> Vec<f32> {
    // Smooth, with steps, so neighbouring cells read different tones.
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            let v = 0.5
                + 0.35 * (x * 0.13).sin() * (y * 0.11).cos()
                + if (x as usize / 17 + y as usize / 13) % 2 == 0 {
                    0.12
                } else {
                    -0.12
                };
            v.clamp(0.0, 1.0) as f32
        })
        .collect()
}

fn base(pattern: Pattern, layers: u8) -> Hatch {
    Hatch {
        pattern,
        layers,
        spacing: 6.0,
        angle: 30.0,
        weight: 1.0,
        pen: 1.0,
        cross_size: 1.0,
        cross_aspect: 1.0,
        jitter: 0.0,
        seed: 7,
    }
}

fn configs() -> Vec<(&'static str, Hatch)> {
    vec![
        ("lines", base(Pattern::Lines, 2)),
        (
            "lines-jitter",
            Hatch {
                jitter: 0.5,
                ..base(Pattern::Lines, 3)
            },
        ),
        (
            "dashes-jitter",
            Hatch {
                jitter: 0.4,
                ..base(Pattern::Dashes, 2)
            },
        ),
        ("stipple", base(Pattern::Stipple, 2)),
        ("crosses-l1", base(Pattern::Crosses, 1)),
        ("crosses-l2", base(Pattern::Crosses, 2)),
        (
            "crosses-sweep",
            Hatch {
                cross_size: 1.6,
                cross_aspect: 2.0,
                ..base(Pattern::Crosses, 2)
            },
        ),
        (
            "crosses-jitter",
            Hatch {
                jitter: 0.6,
                ..base(Pattern::Crosses, 4)
            },
        ),
    ]
}

fn crop(t: &[f32], w: usize, x0: usize, y0: usize, cw: usize, ch: usize) -> Vec<f32> {
    (0..ch)
        .flat_map(|y| t[(y0 + y) * w + x0..][..cw].to_vec())
        .collect()
}

#[test]
fn a_crop_with_its_own_frame_equals_the_full_render() {
    let (w, h) = (420usize, 320usize);
    let tone = tone_field(w, h);
    // The wanted region sits well inside the full raster, at odd and even offsets.
    for scale in [1.0, 2.0, 1.7, 3.0] {
        let full_frame = Frame {
            origin: (0.0, 0.0),
            scale,
        };
        for (name, hatch) in configs() {
            let mut full_marks = vec![0u32; w * h];
            let full = run(&tone, w, h, &hatch, &full_frame, Some(&mut full_marks));
            let margin = hatch.resolve().tone_margin(scale);
            for (rx, ry, rw, rh) in [
                (150usize, 110usize, 31usize, 23usize),
                (161, 120, 24, 30),
                (157, 129, 40, 17),
            ] {
                // The crop is the wanted region plus the tone margin on each side.
                let (cx, cy) = (rx - margin, ry - margin);
                let (cw, ch) = (rw + 2 * margin, rh + 2 * margin);
                let t = crop(&tone, w, cx, cy, cw, ch);
                let mut marks = vec![0u32; cw * ch];
                let got = run(
                    &t,
                    cw,
                    ch,
                    &hatch,
                    &full_frame.shifted(cx as i64, cy as i64),
                    Some(&mut marks),
                );
                for y in 0..rh {
                    for x in 0..rw {
                        let (fi, ci) = ((ry + y) * w + rx + x, (margin + y) * cw + margin + x);
                        let same = match (&full, &got) {
                            (Cov::F32(a), Cov::F32(b)) => a[fi].to_bits() == b[ci].to_bits(),
                            (Cov::F64(a), Cov::F64(b)) => a[fi].to_bits() == b[ci].to_bits(),
                            _ => panic!("precision"),
                        };
                        assert!(same, "{name} scale {scale} region ({rx},{ry}) pixel ({x},{y}) margin {margin}");
                        assert_eq!(
                            full_marks[fi], marks[ci],
                            "{name} scale {scale}: mark id at ({x},{y})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn lines_and_dashes_crops_need_no_margin() {
    let (w, h) = (150usize, 110usize);
    let tone = tone_field(w, h);
    for (name, hatch) in configs()
        .into_iter()
        .filter(|(n, _)| n.starts_with("lines") || n.starts_with("dashes"))
    {
        assert_eq!(hatch.resolve().tone_margin(2.0), 0);
        let f = Frame {
            origin: (0.0, 0.0),
            scale: 2.0,
        };
        let full = run(&tone, w, h, &hatch, &f, None);
        let (cx, cy, cw, ch) = (37usize, 29usize, 50usize, 41usize);
        let got = run(
            &crop(&tone, w, cx, cy, cw, ch),
            cw,
            ch,
            &hatch,
            &f.shifted(cx as i64, cy as i64),
            None,
        );
        let (Cov::F32(a), Cov::F32(b)) = (&full, &got) else {
            panic!()
        };
        for y in 0..ch {
            for x in 0..cw {
                assert_eq!(
                    a[(cy + y) * w + cx + x].to_bits(),
                    b[y * cw + x].to_bits(),
                    "{name} ({x},{y})"
                );
            }
        }
    }
}

#[test]
fn a_scale_is_a_longer_spacing() {
    // Hatching 5 paper px at scale 2 is hatching 10 px at the identity.
    let (w, h) = (90usize, 70usize);
    let tone = tone_field(w, h);
    for (name, hatch) in configs() {
        let at_scale = run(
            &tone,
            w,
            h,
            &hatch,
            &Frame {
                origin: (0.0, 0.0),
                scale: 2.0,
            },
            None,
        );
        let doubled = Hatch {
            spacing: hatch.spacing * 2.0,
            ..hatch
        };
        let plain = run(&tone, w, h, &doubled, &Frame::IDENTITY, None);
        assert!(at_scale.bytes() == plain.bytes(), "{name}");
    }
}

#[test]
fn marks_are_stable_by_seed_and_move_with_it() {
    let (w, h) = (80usize, 60usize);
    let tone = tone_field(w, h);
    for (name, hatch) in configs() {
        let ids = |seed: i64| {
            let mut m = vec![0u32; w * h];
            let c = run(
                &tone,
                w,
                h,
                &Hatch { seed, ..hatch },
                &Frame::IDENTITY,
                Some(&mut m),
            );
            (m, c)
        };
        let (a, ca) = ids(7);
        let (b, _) = ids(7);
        let (c, _) = ids(8);
        assert_eq!(a, b, "{name}: same seed");
        assert!(
            a.iter().zip(&c).any(|(x, y)| x != y),
            "{name}: a new seed gives new ids"
        );
        assert!(
            (0..w * h).all(|i| !ca.positive(i) || a[i] != 0),
            "{name}: inked pixels have an id"
        );
        // Marks are told apart: more than a handful of distinct ids on a busy field.
        let mut distinct = a.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(distinct.len() > 8, "{name}: only {} ids", distinct.len());
    }
}

#[test]
fn without_the_tone_margin_a_cell_based_crop_can_differ() {
    // The margin is real: a stipple crop with no margin reads clamped edge tone
    // at its border, and the full render does not.
    let (w, h) = (420usize, 320usize);
    let tone = tone_field(w, h);
    let hatch = base(Pattern::Stipple, 1);
    let f = Frame::IDENTITY;
    let full = run(&tone, w, h, &hatch, &f, None);
    let (cx, cy, cw, ch) = (150usize, 110usize, 40usize, 30usize);
    let got = run(
        &crop(&tone, w, cx, cy, cw, ch),
        cw,
        ch,
        &hatch,
        &f.shifted(cx as i64, cy as i64),
        None,
    );
    let (Cov::F32(a), Cov::F32(b)) = (&full, &got) else {
        panic!()
    };
    let differs = (0..ch)
        .any(|y| (0..cw).any(|x| a[(cy + y) * w + cx + x].to_bits() != b[y * cw + x].to_bits()));
    assert!(differs);
}
