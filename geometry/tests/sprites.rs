use std::sync::Arc;

use preset_geometry::*;

fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn geo(p: PointSet) -> Geometry {
    Geometry {
        shapes: vec![],
        points: vec![("p".into(), p)],
        lines: vec![],
    }
}

fn one(xy: [f32; 2], size: f32, sprite: u32, angle: f32) -> PointSet {
    PointSet {
        size: Some(vec![size]),
        sprite: Some(vec![sprite]),
        angle: Some(vec![angle]),
        ..PointSet::new(vec![xy])
    }
}

#[test]
fn ring_has_a_hole() {
    let c = Canvas::new(40, 40);
    let b = draw(&geo(one([20.0, 20.0], 30.0, 2, 0.0)), &c);
    assert_eq!(px(&b, 40, 20, 20)[3], 0); // centre
    assert_eq!(px(&b, 40, 20 + 10, 20)[3], 0); // inside 0.8r = 12
    assert_eq!(px(&b, 40, 20 + 13, 20)[3], 255); // in the band
    assert_eq!(px(&b, 40, 20 + 16, 20)[3], 0); // outside r = 15
}

#[test]
fn streak_lies_along_angle() {
    let c = Canvas::new(60, 60);
    let flat = draw(&geo(one([30.0, 30.0], 40.0, 1, 0.0)), &c);
    assert_eq!(px(&flat, 60, 30 + 12, 30)[3], 255);
    assert_eq!(px(&flat, 60, 30, 30 + 12)[3], 0);
    let up = draw(
        &geo(one([30.0, 30.0], 40.0, 1, std::f32::consts::FRAC_PI_2)),
        &c,
    );
    assert_eq!(px(&up, 60, 30, 30 + 12)[3], 255);
    assert_eq!(px(&up, 60, 30 + 12, 30)[3], 0);
}

#[test]
fn puff_falls_off_and_ends_at_the_size() {
    let c = Canvas::new(80, 80);
    let b = draw(&geo(one([40.0, 40.0], 60.0, 3, 0.0)), &c);
    let a0 = px(&b, 80, 40, 40)[3];
    let a_half = px(&b, 80, 40 + 15, 40)[3];
    let a_edge = px(&b, 80, 40 + 29, 40)[3];
    assert!(a0 > 240, "{a0}");
    assert!(a_half < a0 && a_half > 20, "{a_half}");
    assert!(a_edge < 3, "{a_edge}");
    assert_eq!(px(&b, 80, 40 + 31, 40)[3], 0);
}

fn pattern4() -> Sprite {
    // Red on the left half, blue on the right; top row opaque, the rest half.
    let mut rgba = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            let a = if y == 0 { 255 } else { 128 };
            if x < 2 {
                rgba.extend_from_slice(&[255, 0, 0, a]);
            } else {
                rgba.extend_from_slice(&[0, 0, 255, a]);
            }
        }
    }
    Sprite::new(4, 4, rgba).unwrap()
}

fn with_sprite(s: Sprite) -> Canvas {
    let mut c = Canvas::new(8, 8);
    c.sprites = vec![Arc::new(s)];
    c
}

#[test]
fn user_sprite_reproduces_and_turns() {
    let c = with_sprite(pattern4());
    let b = draw(&geo(one([4.0, 4.0], 4.0, 4, 0.0)), &c);
    assert_eq!(px(&b, 8, 2, 2), [255, 0, 0, 255]);
    assert_eq!(px(&b, 8, 5, 2), [0, 0, 255, 255]);
    assert_eq!(px(&b, 8, 2, 3), [255, 0, 0, 128]);
    assert_eq!(px(&b, 8, 1, 2), [0, 0, 0, 0]);
    // A quarter turn clockwise: the opaque top row goes to the right column,
    // and the red left half goes to the top.
    let t = draw(
        &geo(one([4.0, 4.0], 4.0, 4, std::f32::consts::FRAC_PI_2)),
        &c,
    );
    assert_eq!(px(&t, 8, 5, 2)[3], 255);
    assert_eq!(px(&t, 8, 2, 2)[3], 128);
    assert_eq!(px(&t, 8, 5, 2)[0], 255); // top-left red lands top-right
    assert_eq!(px(&t, 8, 5, 5)[2], 255);
}

#[test]
fn opacity_halves_sprite_alpha() {
    let c = with_sprite(pattern4());
    let mut p = one([4.0, 4.0], 4.0, 4, 0.0);
    p.opacity = Some(vec![0.5]);
    let b = draw(&geo(p), &c);
    assert_eq!(px(&b, 8, 2, 2)[3], 128);
}

#[test]
fn mip_chain_averages_a_checker() {
    let mut rgba = Vec::new();
    for y in 0..256 {
        for x in 0..256 {
            let v = if (x + y) % 2 == 0 { 255 } else { 0 };
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let mut c = Canvas::new(16, 16);
    c.sprites = vec![Arc::new(Sprite::new(256, 256, rgba).unwrap())];
    let b = draw(&geo(one([8.0, 8.0], 8.0, 4, 0.0)), &c);
    for (x, y) in [(6, 6), (8, 8), (5, 7)] {
        let p = px(&b, 16, x, y);
        assert!((i32::from(p[0]) - 128).abs() <= 2 && p[3] == 255, "{p:?}");
    }
}

#[test]
fn tint_multiplies_only_when_the_point_has_colour_or_value() {
    let c = with_sprite(pattern4());
    let plain = draw(&geo(one([4.0, 4.0], 4.0, 4, 0.0)), &c);
    assert_eq!(px(&plain, 8, 2, 2), [255, 0, 0, 255]);
    let mut p = one([4.0, 4.0], 4.0, 4, 0.0);
    p.colour = Some(vec![[0.5, 1.0, 1.0]]);
    let b = draw(&geo(p), &c);
    assert_eq!(px(&b, 8, 2, 2), [128, 0, 0, 255]);
    let mut c = with_sprite(pattern4());
    c.palette = Some(Palette::new(vec![(0.0, [0.0; 3]), (1.0, [1.0; 3])]).unwrap());
    let mut p = one([4.0, 4.0], 4.0, 4, 0.0);
    p.value = Some(vec![0.5]);
    let b = draw(&geo(p), &c);
    assert_eq!(px(&b, 8, 2, 2), [128, 0, 0, 255]);
}

#[test]
fn palette_interpolates_clamps_and_refuses_empty() {
    assert_eq!(Palette::new(vec![]), Err(PaletteError::Empty));
    let p = Palette::new(vec![(1.0, [1.0, 1.0, 1.0]), (0.0, [0.0, 0.0, 0.0])]).unwrap();
    assert_eq!(p.at(0.0), [0.0; 3]);
    assert_eq!(p.at(0.25), [0.25; 3]);
    assert_eq!(p.at(1.0), [1.0; 3]);
    assert_eq!(p.at(-3.0), [0.0; 3]);
    assert_eq!(p.at(7.0), [1.0; 3]);
    assert_eq!(p.at(f32::NAN), [0.0; 3]);
}

#[test]
fn value_picks_colour_and_colour_beats_value() {
    let mut c = Canvas::new(8, 8);
    c.palette = Some(Palette::new(vec![(0.0, [1.0, 0.0, 0.0]), (1.0, [0.0, 0.0, 1.0])]).unwrap());
    let mut p = PointSet::new(vec![[4.0, 4.0]]);
    p.size = Some(vec![6.0]);
    p.value = Some(vec![1.0]);
    assert_eq!(px(&draw(&geo(p.clone()), &c), 8, 4, 4), [0, 0, 255, 255]);
    p.colour = Some(vec![[0.0, 1.0, 0.0]]);
    assert_eq!(px(&draw(&geo(p.clone()), &c), 8, 4, 4), [0, 255, 0, 255]);
    // No palette: the canvas colour (black).
    c.palette = None;
    p.colour = None;
    assert_eq!(px(&draw(&geo(p), &c), 8, 4, 4), [0, 0, 0, 255]);
}

#[test]
fn index_past_the_set_draws_a_dot() {
    let c = Canvas::new(8, 8);
    let a = draw(&geo(one([4.0, 4.0], 6.0, 9, 0.0)), &c);
    let b = draw(&geo(one([4.0, 4.0], 6.0, 0, 0.0)), &c);
    assert_eq!(a, b);
    assert_eq!(px(&a, 8, 4, 4), [0, 0, 0, 255]);
}

#[test]
fn stride_takes_every_nth_and_lifts_opacity() {
    let mut p = PointSet::new((0..12).map(|i| [i as f32 * 4.0 + 2.0, 2.0]).collect());
    p.size = Some(vec![4.0; 12]);
    p.opacity = Some(vec![0.25; 12]);
    let mut c = Canvas::new(48, 4);
    c.stride = 4;
    let a = draw(&geo(p.clone()), &c);
    for i in 0..12 {
        let alpha = px(&a, 48, i * 4 + 2, 2)[3];
        if i % 4 == 0 {
            assert_eq!(alpha, 255, "point {i}"); // 0.25 * 4 = 1
        } else {
            assert_eq!(alpha, 0, "point {i}");
        }
    }
    assert_eq!(a, draw(&geo(p), &c));
    // Three points, stride 4: the first only.
    let mut q = PointSet::new(vec![[2.0, 2.0], [10.0, 2.0], [18.0, 2.0]]);
    q.size = Some(vec![4.0; 3]);
    let b = draw(&geo(q), &c);
    assert_eq!(px(&b, 48, 2, 2)[3], 255);
    assert_eq!(px(&b, 48, 10, 2)[3], 0);
}

#[test]
fn validate_checks_the_new_columns() {
    let mut p = PointSet::new(vec![[0.0, 0.0]]);
    p.value = Some(vec![]);
    assert!(p.validate().is_err());
    p.value = None;
    p.sprite = Some(vec![1, 2]);
    assert!(p.validate().is_err());
    assert!(Sprite::new(2, 2, vec![0; 3]).is_err());
}

fn swirl(n: usize) -> PointSet {
    let mut s = 12345u32;
    let mut r = move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        (s >> 8) as f32 / (1u32 << 24) as f32
    };
    let xy: Vec<[f32; 2]> = (0..n).map(|_| [r() * 300.0, r() * 300.0]).collect();
    PointSet {
        size: Some((0..n).map(|_| 4.0 + r() * 30.0).collect()),
        angle: Some((0..n).map(|_| r() * 6.0).collect()),
        opacity: Some((0..n).map(|_| 0.05 + r() * 0.3).collect()),
        value: Some((0..n).map(|_| r()).collect()),
        sprite: Some((0..n).map(|_| (r() * 6.0) as u32).collect()),
        ..PointSet::new(xy)
    }
}

#[test]
fn bands_give_the_same_bytes_at_any_thread_count() {
    let g = geo(swirl(20_000));
    let mut c = Canvas::new(300, 300);
    c.sprites = vec![
        Arc::new(pattern4()),
        Arc::new(Sprite::new(2, 1, vec![255, 255, 0, 255, 0, 255, 255, 80]).unwrap()),
    ];
    c.palette = Some(Palette::new(vec![(0.0, [1.0, 0.0, 0.0]), (1.0, [0.0, 0.0, 1.0])]).unwrap());
    let run = |n: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap()
            .install(|| draw(&g, &c))
    };
    let one = run(1);
    assert_eq!(one, run(2));
    assert_eq!(one, run(8));
    assert!(one.iter().any(|&b| b != 0));
}

#[test]
fn many_faint_user_stamps_accumulate_in_f32() {
    let c = with_sprite(Sprite::new(1, 1, vec![255, 255, 255, 255]).unwrap());
    let n = 400;
    let mut p = PointSet::new(vec![[4.0, 4.0]; n]);
    p.size = Some(vec![8.0; n]);
    p.sprite = Some(vec![4; n]);
    p.opacity = Some(vec![0.01; n]);
    let b = draw(&geo(p), &c);
    // 1 - 0.99^400 is about 0.98; u8 rounding per stamp would have lost it.
    assert!(px(&b, 8, 4, 4)[3] > 240, "{:?}", px(&b, 8, 4, 4));
}

/// Timing at A4 300 dpi, 200 000 stamps: `cargo test -p preset-geometry --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn bench_draw_cost() {
    let n = 200_000;
    let mut p = swirl(n);
    p.xy = p.xy.iter().map(|q| [q[0] * 8.0, q[1] * 11.0]).collect();
    p.size = Some(vec![24.0; n]);
    let mut c = Canvas::new(2480, 3508);
    c.sprites = vec![Arc::new(
        Sprite::new(128, 128, vec![200; 128 * 128 * 4]).unwrap(),
    )];
    for (name, idx) in [
        ("dot", 0u32),
        ("streak", 1),
        ("ring", 2),
        ("puff", 3),
        ("sprite128", 4),
    ] {
        p.sprite = Some(vec![idx; n]);
        let g = geo(p.clone());
        for threads in [1usize, 8] {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap();
            let t = std::time::Instant::now();
            pool.install(|| draw(&g, &c));
            println!("{name} {threads} threads: {:?}", t.elapsed());
        }
    }
}
