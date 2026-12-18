use preset_geometry::{draw, Canvas, Cap, Geometry, GeometryError, LineSet, PointSet, StrokeStyle};

fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn one_point(xy: [f32; 2], size: f32, opacity: f32, colour: [f32; 3]) -> PointSet {
    PointSet {
        size: Some(vec![size]),
        opacity: Some(vec![opacity]),
        colour: Some(vec![colour]),
        ..PointSet::new(vec![xy])
    }
}

fn geo_points(p: PointSet) -> Geometry {
    Geometry {
        shapes: vec![],
        points: vec![("p".into(), p)],
        lines: vec![],
    }
}

fn geo_lines(l: LineSet) -> Geometry {
    Geometry {
        shapes: vec![],
        points: vec![],
        lines: vec![("l".into(), l)],
    }
}

#[test]
fn empty_geometry_is_transparent() {
    let out = draw(&Geometry::default(), &Canvas::new(5, 4));
    assert_eq!(out, vec![0; 5 * 4 * 4]);
}

#[test]
fn one_dot_coverage_at_known_pixels() {
    // Diameter 4 centred on a pixel corner (4, 4): r = 2.
    let g = geo_points(one_point([4.0, 4.0], 4.0, 1.0, [1.0, 0.0, 0.0]));
    let out = draw(&g, &Canvas::new(8, 8));
    // Pixel (3,3) has its centre at distance sqrt(0.5) = 0.7071: coverage 1.
    assert_eq!(px(&out, 8, 3, 3), [255, 0, 0, 255]);
    // Pixel (2,2): centre (2.5, 2.5), d = 2.1213, coverage 2.5 - 2.1213 = 0.3787.
    let a = px(&out, 8, 2, 2)[3];
    assert_eq!(a, (0.378_68_f32 * 255.0).round() as u8);
    // Colour stays straight under partial coverage.
    assert_eq!(&px(&out, 8, 2, 2)[..3], &[255, 0, 0]);
    // Pixel (1,3): centre (1.5, 3.5), d = 2.5495: outside.
    assert_eq!(px(&out, 8, 1, 3), [0, 0, 0, 0]);
    // The disc is symmetric about its centre.
    assert_eq!(px(&out, 8, 2, 2), px(&out, 8, 5, 5));
    assert_eq!(px(&out, 8, 2, 5), px(&out, 8, 5, 2));
}

#[test]
fn many_faint_stamps_accumulate_in_f32() {
    // 10 000 stamps at opacity 0.001 on one pixel: alpha = 1 - 0.999^10000.
    let n = 10_000;
    let set = PointSet {
        size: Some(vec![1.0; n]),
        opacity: Some(vec![0.001; n]),
        ..PointSet::new(vec![[0.5, 0.5]; n])
    };
    let out = draw(&geo_points(set), &Canvas::new(1, 1));
    let expect = (1.0 - 0.999_f64.powi(10_000)) * 255.0;
    let got = f64::from(px(&out, 1, 0, 0)[3]);
    assert!((got - expect).abs() <= 1.0, "alpha {got}, formula {expect}");
    // u8 stamps would round 0.255 to 0 and never rise.
    assert!(got > 100.0);
}

#[test]
fn lines_draw_under_points_and_sets_keep_order() {
    let line = LineSet {
        colour: Some(vec![[0.0, 0.0, 1.0]]),
        width: Some(vec![6.0]),
        ..LineSet::from_polylines([[[0.0, 5.0], [10.0, 5.0]]])
    };
    let dot = one_point([5.0, 5.0], 8.0, 1.0, [1.0, 0.0, 0.0]);
    let later = one_point([5.0, 5.0], 4.0, 1.0, [0.0, 1.0, 0.0]);
    let earlier_line = LineSet {
        colour: Some(vec![[0.0, 1.0, 0.0]]),
        width: Some(vec![6.0]),
        ..LineSet::from_polylines([[[0.0, 5.0], [10.0, 5.0]]])
    };
    // Points listed first in the struct still draw after lines.
    let g = Geometry {
        shapes: vec![],
        points: vec![("dot".into(), dot.clone()), ("later".into(), later)],
        lines: vec![("a".into(), earlier_line), ("b".into(), line)],
    };
    let out = draw(&g, &Canvas::new(12, 12));
    // Away from the dots the later line (blue) covers the earlier (green).
    assert_eq!(px(&out, 12, 0, 5), [0, 0, 255, 255]);
    // The dot sits on the line, the later dot on the first dot.
    assert_eq!(px(&out, 12, 4, 4), [0, 255, 0, 255]);
    assert_eq!(px(&out, 12, 7, 5), [255, 0, 0, 255]);
}

#[test]
fn default_colour_and_line_width() {
    let g = geo_lines(LineSet::from_polylines([[[0.0, 4.0], [8.0, 4.0]]]));
    let mut canvas = Canvas::new(8, 8);
    canvas.colour = [0.0, 1.0, 0.0];
    canvas.line_width = 4.0;
    let out = draw(&g, &canvas);
    // Rows 2 to 5 are covered, and nothing beyond.
    for y in 0..8 {
        let a = px(&out, 8, 4, y)[3];
        assert_eq!(a, if (2..6).contains(&y) { 255 } else { 0 }, "row {y}");
    }
    assert_eq!(px(&out, 8, 4, 3), [0, 255, 0, 255]);
    // A point takes the canvas colour and the default size of 1 page unit.
    let out = draw(&geo_points(PointSet::new(vec![[2.5, 2.5]])), &canvas);
    assert_eq!(px(&out, 8, 2, 2), [0, 255, 0, 255]);
    assert_eq!(px(&out, 8, 3, 2)[3], 0);
}

#[test]
fn scale_maps_page_units_to_pixels() {
    let mut canvas = Canvas::new(20, 20);
    canvas.scale = 4.0;
    // A 1-unit dot at (2.5, 2.5) is a 4 px disc centred at (10, 10).
    let g = geo_points(PointSet::new(vec![[2.5, 2.5]]));
    let out = draw(&g, &canvas);
    assert_eq!(px(&out, 20, 9, 9)[3], 255);
    assert_eq!(px(&out, 20, 10, 10)[3], 255);
    assert_eq!(px(&out, 20, 7, 10)[3], 0);
}

fn dashed(on: f32, off: f32, cap: Cap) -> LineSet {
    LineSet {
        stroke: Some(vec![0]),
        strokes: vec![StrokeStyle {
            width: Some(2.0),
            dash: Some(vec![on, off]),
            cap,
            ..Default::default()
        }],
        ..LineSet::from_polylines([[[0.0, 5.0], [40.0, 5.0]]])
    }
}

#[test]
fn dash_on_and_off_lengths_along_a_line() {
    let out = draw(
        &geo_lines(dashed(6.0, 4.0, Cap::Butt)),
        &Canvas::new(40, 10),
    );
    let row: Vec<u8> = (0..40).map(|x| px(&out, 40, x, 5)[3]).collect();
    for (x, &a) in row.iter().enumerate() {
        let on = x % 10 < 6;
        assert_eq!(a, if on { 255 } else { 0 }, "x {x}: {row:?}");
    }
}

#[test]
fn dash_offset_shifts_the_pattern() {
    let mut l = dashed(6.0, 4.0, Cap::Butt);
    l.strokes[0].offset = 6.0;
    let out = draw(&geo_lines(l), &Canvas::new(40, 10));
    // Starting 6 in: 4 off, then 6 on.
    assert_eq!(px(&out, 40, 0, 5)[3], 0);
    assert_eq!(px(&out, 40, 3, 5)[3], 0);
    assert_eq!(px(&out, 40, 4, 5)[3], 255);
    assert_eq!(px(&out, 40, 9, 5)[3], 255);
    assert_eq!(px(&out, 40, 10, 5)[3], 0);
}

#[test]
fn zero_dash_with_round_cap_draws_separate_dots() {
    let mut l = dashed(0.0, 8.0, Cap::Round);
    l.strokes[0].width = Some(4.0);
    let out = draw(&geo_lines(l), &Canvas::new(40, 10));
    let row: Vec<u8> = (0..40).map(|x| px(&out, 40, x, 5)[3]).collect();
    // Dots every 8 px, each 4 px across, with clear gaps between.
    for k in 0..4u32 {
        let c = k * 8;
        assert!(px(&out, 40, c, 5)[3] > 200, "dot {k} missing: {row:?}");
        assert_eq!(px(&out, 40, c + 5, 5)[3], 0, "gap after dot {k}: {row:?}");
        assert_eq!(px(&out, 40, c + 4, 5)[3], 0, "gap after dot {k}: {row:?}");
    }
}

#[test]
fn width_column_beats_the_strokes_width() {
    let mut l = dashed(40.0, 1.0, Cap::Butt);
    l.width = Some(vec![6.0]);
    let out = draw(&geo_lines(l), &Canvas::new(40, 10));
    let rows = (0..10).filter(|&y| px(&out, 40, 10, y)[3] == 255).count();
    assert_eq!(rows, 6);
    // Without the column the stroke's 2 applies.
    let l = dashed(40.0, 1.0, Cap::Butt);
    let out = draw(&geo_lines(l), &Canvas::new(40, 10));
    let rows = (0..10).filter(|&y| px(&out, 40, 10, y)[3] == 255).count();
    assert_eq!(rows, 2);
}

#[test]
fn line_opacity_and_colour_columns() {
    let l = LineSet {
        colour: Some(vec![[1.0, 0.0, 0.0]]),
        opacity: Some(vec![0.5]),
        width: Some(vec![4.0]),
        ..LineSet::from_polylines([[[0.0, 4.0], [8.0, 4.0]]])
    };
    let out = draw(&geo_lines(l), &Canvas::new(8, 8));
    assert_eq!(px(&out, 8, 4, 4), [255, 0, 0, 128]);
}

#[test]
fn drawing_is_deterministic() {
    let n = 500;
    let xy: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let t = i as f32 * 0.37;
            [
                32.0 + 28.0 * t.cos() * (t * 0.1).sin(),
                32.0 + 28.0 * t.sin(),
            ]
        })
        .collect();
    let g = Geometry {
        shapes: vec![],
        points: vec![(
            "p".into(),
            PointSet {
                size: Some((0..n).map(|i| 1.0 + (i % 5) as f32).collect()),
                opacity: Some(vec![0.4; n]),
                colour: Some((0..n).map(|i| [(i % 7) as f32 / 7.0, 0.5, 1.0]).collect()),
                ..PointSet::new(xy.clone())
            },
        )],
        lines: vec![("l".into(), LineSet::from_polylines([xy]))],
    };
    let canvas = Canvas::new(64, 64);
    let a = draw(&g, &canvas);
    assert_eq!(a, draw(&g, &canvas));
    // A checksum pins the bytes across machines and releases: a change here is a
    // change in what the crate draws, made on purpose.
    let sum = a.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    println!("fnv1a {sum:016x}");
    assert_eq!(sum, PINNED);
}

const PINNED: u64 = 0x308c_bae0_c025_144c;

#[test]
fn validate_names_a_short_column() {
    let p = PointSet {
        size: Some(vec![1.0]),
        ..PointSet::new(vec![[0.0; 2]; 3])
    };
    assert_eq!(
        p.validate(),
        Err(GeometryError::ColumnLength {
            column: "size",
            expected: 3,
            found: 1
        })
    );
    let mut l = LineSet::from_polylines([vec![[0.0; 2]; 2], vec![[1.0; 2]; 3]]);
    assert_eq!(l.validate(), Ok(()));
    assert_eq!(l.line(1).len(), 3);
    l.starts = vec![0, 9];
    assert_eq!(l.validate(), Err(GeometryError::BadStarts));
    // Drawing a malformed set doesn't panic.
    draw(&geo_lines(l), &Canvas::new(4, 4));
}
