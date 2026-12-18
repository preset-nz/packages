use preset_geometry::{
    draw, Canvas, Geometry, GeometryError, LineSet, PointSet, ShapeSet, StrokeStyle,
};

fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn geo(s: ShapeSet) -> Geometry {
    Geometry {
        shapes: vec![("s".into(), s)],
        ..Geometry::default()
    }
}

fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

#[test]
fn a_filled_square_covers_exactly_its_pixels() {
    let set = ShapeSet {
        fill: Some(vec![[1.0, 0.0, 0.0]]),
        ..ShapeSet::from_contours([[square(2.0, 2.0, 6.0, 6.0)]])
    };
    let out = draw(&geo(set), &Canvas::new(8, 8));
    assert_eq!(px(&out, 8, 2, 2), [255, 0, 0, 255]);
    assert_eq!(px(&out, 8, 5, 5), [255, 0, 0, 255]);
    assert_eq!(px(&out, 8, 1, 3), [0, 0, 0, 0]);
    assert_eq!(px(&out, 8, 6, 3), [0, 0, 0, 0]);
}

#[test]
fn a_second_contour_is_a_hole() {
    let set = ShapeSet::from_contours([vec![
        square(1.0, 1.0, 9.0, 9.0),
        // Wound the same way: even-odd cuts it anyway.
        square(3.0, 3.0, 7.0, 7.0),
    ]]);
    let out = draw(&geo(set), &Canvas::new(10, 10));
    assert_eq!(px(&out, 10, 2, 2)[3], 255);
    assert_eq!(px(&out, 10, 5, 5), [0, 0, 0, 0]);
}

#[test]
fn an_outline_with_no_fill_leaves_the_middle_clear() {
    let set = ShapeSet {
        fill_opacity: Some(vec![0.0]),
        stroke: Some(vec![0]),
        strokes: vec![StrokeStyle {
            width: Some(2.0),
            ..StrokeStyle::default()
        }],
        ..ShapeSet::from_contours([[square(4.0, 4.0, 16.0, 16.0)]])
    };
    let out = draw(&geo(set), &Canvas::new(20, 20));
    assert_eq!(px(&out, 20, 4, 10)[3], 255, "on the outline");
    assert_eq!(px(&out, 20, 10, 10), [0, 0, 0, 0], "the middle");
}

#[test]
fn no_stroke_index_draws_no_outline() {
    let set = ShapeSet {
        fill_opacity: Some(vec![0.0]),
        stroke: Some(vec![-1]),
        strokes: vec![StrokeStyle::default()],
        ..ShapeSet::from_contours([[square(4.0, 4.0, 16.0, 16.0)]])
    };
    assert!(draw(&geo(set), &Canvas::new(20, 20))
        .iter()
        .all(|&b| b == 0));
}

#[test]
fn opacity_covers_fill_and_outline_together() {
    // Red fill, blue outline 4 wide centred on the edge at x = 4: half of it
    // lies over the fill. At opacity 0.5 the whole shape reads half, with no
    // darker band where outline meets fill.
    let mk = |opacity: f32| ShapeSet {
        fill: Some(vec![[1.0, 0.0, 0.0]]),
        stroke: Some(vec![0]),
        stroke_colour: Some(vec![[0.0, 0.0, 1.0]]),
        opacity: Some(vec![opacity]),
        strokes: vec![StrokeStyle {
            width: Some(4.0),
            ..StrokeStyle::default()
        }],
        ..ShapeSet::from_contours([[square(4.0, 4.0, 16.0, 16.0)]])
    };
    let out = draw(&geo(mk(0.5)), &Canvas::new(20, 20));
    // Inside the outline's inner half: opaque blue at half opacity.
    assert_eq!(px(&out, 20, 5, 10), [0, 0, 255, 128]);
    // Outside the edge, the outline's outer half: the same, not a lighter band.
    assert_eq!(px(&out, 20, 3, 10), [0, 0, 255, 128]);
    // Fill only.
    assert_eq!(px(&out, 20, 10, 10), [255, 0, 0, 128]);
    // The same shape at full opacity is drawn straight.
    let full = draw(&geo(mk(1.0)), &Canvas::new(20, 20));
    assert_eq!(px(&full, 20, 5, 10), [0, 0, 255, 255]);
}

#[test]
fn opacity_without_an_outline_scales_the_fill() {
    let set = ShapeSet {
        fill: Some(vec![[0.0, 1.0, 0.0]]),
        fill_opacity: Some(vec![0.5]),
        opacity: Some(vec![0.5]),
        ..ShapeSet::from_contours([[square(0.0, 0.0, 4.0, 4.0)]])
    };
    assert_eq!(
        px(&draw(&geo(set), &Canvas::new(4, 4)), 4, 1, 1),
        [0, 255, 0, 64]
    );
}

#[test]
fn shapes_draw_under_lines_and_points() {
    let shapes = ShapeSet {
        fill: Some(vec![[1.0, 0.0, 0.0]]),
        ..ShapeSet::from_contours([[square(0.0, 0.0, 8.0, 8.0)]])
    };
    let lines = LineSet {
        colour: Some(vec![[0.0, 1.0, 0.0]]),
        ..LineSet::from_polylines([[[0.0, 4.0], [8.0, 4.0]]])
    };
    let points = PointSet {
        size: Some(vec![6.0]),
        colour: Some(vec![[0.0, 0.0, 1.0]]),
        ..PointSet::new(vec![[4.0, 4.0]])
    };
    let g = Geometry {
        points: vec![("p".into(), points)],
        lines: vec![("l".into(), lines)],
        shapes: vec![("s".into(), shapes)],
    };
    let out = draw(&g, &Canvas::new(8, 8));
    assert_eq!(px(&out, 8, 1, 1), [255, 0, 0, 255]);
    let mixed = px(&out, 8, 0, 4);
    assert!(
        mixed[0] > 100 && mixed[1] > 100 && mixed[2] == 0,
        "line over the fill"
    );
    assert_eq!(px(&out, 8, 4, 4), [0, 0, 255, 255], "point over both");
}

#[test]
fn drawing_shapes_is_deterministic() {
    let set = ShapeSet {
        stroke: Some(vec![0, 0]),
        opacity: Some(vec![0.4, 0.8]),
        strokes: vec![StrokeStyle {
            width: Some(1.5),
            dash: Some(vec![2.0, 1.0]),
            ..StrokeStyle::default()
        }],
        ..ShapeSet::from_contours([
            vec![square(3.0, 3.0, 40.0, 40.0)],
            vec![
                square(20.0, 10.0, 55.0, 60.0),
                square(30.0, 20.0, 40.0, 30.0),
            ],
        ])
    };
    let g = geo(set);
    let c = Canvas::new(64, 64);
    assert_eq!(draw(&g, &c), draw(&g, &c));
}

#[test]
fn a_degenerate_or_off_page_shape_draws_nothing_and_does_not_panic() {
    let set = ShapeSet::from_contours([
        vec![vec![[1.0, 1.0]]],
        vec![vec![[f32::NAN, 0.0], [1.0, 1.0], [2.0, 0.0]]],
        vec![square(100.0, 100.0, 120.0, 120.0)],
        vec![],
    ]);
    assert!(draw(&geo(set), &Canvas::new(8, 8)).iter().all(|&b| b == 0));
}

#[test]
fn validate_refuses_malformed_shapes() {
    let ok = ShapeSet::from_contours([[square(0.0, 0.0, 1.0, 1.0)]]);
    assert_eq!(ok.validate(), Ok(()));
    assert_eq!(ok.len(), 1);
    assert_eq!(ShapeSet::default().validate(), Ok(()));

    let short = ShapeSet {
        fill: Some(vec![]),
        ..ok.clone()
    };
    assert!(matches!(
        short.validate(),
        Err(GeometryError::ColumnLength { column: "fill", .. })
    ));
    let past = ShapeSet {
        contours: vec![0, 9],
        ..ok.clone()
    };
    assert_eq!(past.validate(), Err(GeometryError::BadStarts));
    let falls = ShapeSet {
        starts: vec![1, 0],
        ..ok.clone()
    };
    assert_eq!(falls.validate(), Err(GeometryError::BadStarts));
    let no_end = ShapeSet {
        starts: vec![0],
        ..ok
    };
    assert_eq!(no_end.validate(), Err(GeometryError::BadStarts));
    assert!(geo(no_end).validate().is_err());
}
