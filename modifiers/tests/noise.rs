//! `noise` against Map & Territory's own, bit for bit (`fixtures/noise.json`,
//! from `scripts/gen_noise_fixtures.mjs`).

use preset_modifiers::noise::Perlin;
use serde_json::Value;

fn f(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}

#[test]
fn every_point_is_map_and_territorys_to_the_bit() {
    let fixture: Value = serde_json::from_str(include_str!("../fixtures/noise.json")).unwrap();
    let mut seen = [0usize; 3];
    for case in fixture["cases"].as_array().unwrap() {
        let seed = case["seed"].as_str().unwrap();
        let noise = if case["number"].as_bool().unwrap() {
            Perlin::from_u32(seed.parse().unwrap())
        } else {
            Perlin::new(seed)
        };
        for (i, p) in case["points"].as_array().unwrap().iter().enumerate() {
            let p: Vec<f64> = p.as_array().unwrap().iter().map(f).collect();
            let (raw, normalized) = match p[..] {
                [x] => (noise.noise_1d(x), noise.normalized_1d(x)),
                [x, y] => (noise.noise_2d(x, y), noise.normalized_2d(x, y)),
                [x, y, z] => (noise.noise_3d(x, y, z), noise.normalized_3d(x, y, z)),
                _ => panic!("a point has one to three coordinates"),
            };
            let at = format!("seed {seed:?} at {p:?}");
            assert_eq!(raw.to_bits(), f(&case["raw"][i]).to_bits(), "{at}");
            assert_eq!(
                normalized.to_bits(),
                f(&case["normalized"][i]).to_bits(),
                "{at}"
            );
            seen[p.len() - 1] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n >= 100), "all three: {seen:?}");
}
