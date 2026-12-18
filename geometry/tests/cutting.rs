use preset_geometry::{
    clip_lines, clip_shapes, difference, hatch, intersection, offset, split, union, union_of,
    LineSet, ShapeSet,
};

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn shapes<const N: usize>(list: [Vec<Vec<[f32; 2]>>; N]) -> ShapeSet {
    ShapeSet::from_contours(list)
}

fn one(x0: f32, y0: f32, x1: f32, y1: f32) -> ShapeSet {
    shapes([vec![rect(x0, y0, x1, y1)]])
}

fn ring_area(c: &[[f32; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        s += f64::from(a[0]) * f64::from(b[1]) - f64::from(b[0]) * f64::from(a[1]);
    }
    s / 2.0
}

/// Outline minus holes.
fn area(set: &ShapeSet, i: usize) -> f64 {
    set.contours_of(i)
        .enumerate()
        .map(|(k, c)| {
            if k == 0 {
                ring_area(c)
            } else {
                -ring_area(c).abs()
            }
        })
        .sum()
}

fn areas(set: &ShapeSet) -> Vec<f64> {
    (0..set.len()).map(|i| area(set, i)).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3 * b.abs().max(1.0)
}

fn lines(list: &[&[[f32; 2]]]) -> LineSet {
    LineSet::from_polylines(list.iter().map(|l| l.to_vec()))
}

// ---------------------------------------------------------------- split

#[test]
fn a_cut_across_splits_a_shape_in_two() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    let r = split(&s, &lines(&[&[[30.0, -10.0], [30.0, 110.0]]]), &[]);
    assert_eq!(r.pieces.source, [0, 0]);
    assert_eq!(r.cut, [true, true]);
    let a = areas(&r.pieces.shapes);
    // Ordered by the top left of each piece: the left one first.
    assert!(near(a[0], 3000.0) && near(a[1], 7000.0), "{a:?}");
}

#[test]
fn pieces_are_wound_clockwise_from_the_top_left() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    let r = split(&s, &lines(&[&[[30.0, -10.0], [30.0, 110.0]]]), &[]);
    for i in 0..r.pieces.shapes.len() {
        let c = r.pieces.shapes.contours_of(i).next().unwrap();
        assert!(ring_area(c) > 0.0);
        assert!(c.iter().all(|p| p[0] >= c[0][0]), "starts at the left");
        assert_eq!(c[0][1], 0.0);
    }
}

#[test]
fn a_cut_that_stops_short_is_extended_to_the_outline() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    // Both ends inside, running down and to the right: extended both ways.
    let r = split(&s, &lines(&[&[[20.0, 20.0], [40.0, 40.0]]]), &[]);
    assert_eq!(r.pieces.source.len(), 2);
    let a = areas(&r.pieces.shapes);
    // The diagonal from corner to corner halves the square.
    assert!(near(a[0], 5000.0) && near(a[1], 5000.0), "{a:?}");
}

#[test]
fn a_cut_with_both_ends_outside_is_not_extended_beyond_what_it_crosses() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    let r = split(&s, &lines(&[&[[200.0, 50.0], [150.0, 50.0]]]), &[]);
    assert_eq!(r.pieces.source, [0]);
    assert_eq!(r.cut, [false]);
}

#[test]
fn a_shape_no_cut_crosses_comes_through_unchanged() {
    let odd = vec![[3.5, 1.25], [90.0, 7.0], [60.0, 80.0], [3.5, 40.0]];
    let s = shapes([vec![odd.clone()], vec![rect(200.0, 0.0, 300.0, 100.0)]]);
    let r = split(&s, &lines(&[&[[250.0, -10.0], [250.0, 110.0]]]), &[]);
    assert_eq!(r.pieces.source, [0, 1, 1]);
    assert_eq!(r.cut, [false, true, true]);
    // Exactly as it went in, vertex for vertex.
    assert_eq!(r.pieces.shapes.contours_of(0).next().unwrap(), &odd[..]);
}

#[test]
fn a_named_cut_applies_to_one_shape_only() {
    let s = shapes([
        vec![rect(0.0, 0.0, 100.0, 100.0)],
        vec![rect(50.0, 50.0, 150.0, 150.0)],
    ]);
    let cut = lines(&[&[[75.0, 0.0], [75.0, 200.0]]]);
    let all = split(&s, &cut, &[]);
    assert_eq!(all.pieces.source, [0, 0, 1, 1]);
    let named = split(&s, &cut, &[Some(1)]);
    assert_eq!(named.pieces.source, [0, 1, 1]);
    assert_eq!(named.cut, [false, true, true]);
    // Out of range names nothing.
    let none = split(&s, &cut, &[Some(7)]);
    assert_eq!(none.pieces.source, [0, 1]);
}

#[test]
fn crossing_cuts_make_more_pieces() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    let r = split(
        &s,
        &lines(&[
            &[[50.0, -5.0], [50.0, 105.0]],
            &[[-5.0, 50.0], [105.0, 50.0]],
        ]),
        &[],
    );
    assert_eq!(r.pieces.source, [0, 0, 0, 0]);
    assert!(areas(&r.pieces.shapes).iter().all(|&a| near(a, 2500.0)));
}

#[test]
fn a_cut_through_a_ring_splits_it_around_the_hole() {
    let ring = shapes([vec![
        rect(0.0, 0.0, 100.0, 100.0),
        rect(30.0, 30.0, 70.0, 70.0),
    ]]);
    let r = split(&ring, &lines(&[&[[50.0, -10.0], [50.0, 110.0]]]), &[]);
    assert_eq!(r.pieces.source, [0, 0]);
    let a = areas(&r.pieces.shapes);
    assert!(near(a[0], 4200.0) && near(a[1], 4200.0), "{a:?}");
    // A cut between the hole and the edge keeps the hole in its piece.
    let r = split(&ring, &lines(&[&[[15.0, -10.0], [15.0, 110.0]]]), &[]);
    let a = areas(&r.pieces.shapes);
    assert!(near(a[0], 1500.0) && near(a[1], 6900.0), "{a:?}");
    assert_eq!(r.pieces.shapes.contours_of(1).count(), 2);
}

#[test]
fn a_cut_grazing_a_corner_or_along_an_edge_changes_nothing() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    for cut in [
        [[-10.0, 10.0], [10.0, -10.0]], // touches the corner (0, 0) and nothing else
        [[0.0, -10.0], [0.0, 110.0]],   // along the left edge
        [[-10.0, -10.0], [-1.0, -1.0]], // outside, aimed at the corner
    ] {
        let r = split(&s, &lines(&[&cut]), &[]);
        let a = areas(&r.pieces.shapes);
        let total: f64 = a.iter().sum();
        assert!(near(total, 10000.0), "{cut:?} {a:?}");
    }
    let r = split(&s, &lines(&[&[[0.0, -10.0], [0.0, 110.0]]]), &[]);
    assert_eq!(r.cut, [false]);
    let r = split(&s, &lines(&[&[[-10.0, 0.0], [10.0, -0.0]]]), &[]);
    assert_eq!(r.cut, [false]);
}

#[test]
fn a_cut_through_a_corner_cuts_the_shape_in_two() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    let r = split(&s, &lines(&[&[[-10.0, -10.0], [110.0, 110.0]]]), &[]);
    assert_eq!(r.pieces.source, [0, 0]);
    assert!(areas(&r.pieces.shapes).iter().all(|&a| near(a, 5000.0)));
}

#[test]
fn a_bent_cut_follows_its_bend() {
    let s = one(0.0, 0.0, 100.0, 100.0);
    let r = split(
        &s,
        &lines(&[&[[20.0, -5.0], [20.0, 50.0], [80.0, 50.0], [80.0, 105.0]]]),
        &[],
    );
    assert_eq!(r.pieces.source.len(), 2);
    let a = areas(&r.pieces.shapes);
    assert!(near(a[0] + a[1], 10000.0));
    assert!(near(a[0], 5000.0) && near(a[1], 5000.0), "{a:?}");
}

// ---------------------------------------------------------------- offset

#[test]
fn offset_grows_and_inset_shrinks_with_sharp_corners() {
    let s = one(10.0, 10.0, 110.0, 110.0);
    let big = offset(&s, 10.0);
    assert_eq!(big.source, [0]);
    assert!(near(area(&big.shapes, 0), 120.0 * 120.0));
    assert_eq!(big.shapes.contours_of(0).next().unwrap().len(), 4);
    let small = offset(&s, -10.0);
    assert!(near(area(&small.shapes, 0), 80.0 * 80.0));
    let same = offset(&s, 0.0);
    assert_eq!(same.shapes.contours_of(0).next().unwrap().len(), 4);
}

#[test]
fn a_hole_moves_the_other_way() {
    let ring = shapes([vec![
        rect(0.0, 0.0, 100.0, 100.0),
        rect(30.0, 30.0, 70.0, 70.0),
    ]]);
    let r = offset(&ring, 5.0);
    assert!(near(area(&r.shapes, 0), 110.0 * 110.0 - 30.0 * 30.0));
    let r = offset(&ring, -5.0);
    assert!(near(area(&r.shapes, 0), 90.0 * 90.0 - 50.0 * 50.0));
}

#[test]
fn an_inset_can_remove_a_shape_or_split_it() {
    let s = shapes([
        vec![rect(0.0, 0.0, 10.0, 10.0)],
        vec![rect(100.0, 0.0, 200.0, 100.0)],
    ]);
    let r = offset(&s, -6.0);
    assert_eq!(r.source, [1], "the small square vanishes");
    // A dumbbell: two 40 x 40 blocks joined by a 10 wide neck.
    let dumb = shapes([vec![vec![
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 15.0],
        [60.0, 15.0],
        [60.0, 0.0],
        [100.0, 0.0],
        [100.0, 40.0],
        [60.0, 40.0],
        [60.0, 25.0],
        [40.0, 25.0],
        [40.0, 40.0],
        [0.0, 40.0],
    ]]]);
    let r = offset(&dumb, -6.0);
    assert_eq!(r.source, [0, 0]);
    let a = areas(&r.shapes);
    assert!(near(a[0], 28.0 * 28.0) && near(a[1], 28.0 * 28.0), "{a:?}");
}

#[test]
fn grown_shapes_that_meet_become_one_piece() {
    let s = shapes([vec![
        rect(0.0, 0.0, 10.0, 10.0),
        // A second contour not inside the first is a second island of the shape.
        rect(14.0, 0.0, 24.0, 10.0),
    ]]);
    // Even-odd: two separate contours are two islands.
    let r = offset(&s, 3.0);
    assert_eq!(r.source, [0]);
    assert!(area(&r.shapes, 0) > 300.0);
}

// ---------------------------------------------------------------- booleans

#[test]
fn union_melts_overlapping_and_touching_shapes() {
    let s = shapes([
        vec![rect(0.0, 0.0, 100.0, 100.0)],
        vec![rect(50.0, 50.0, 150.0, 150.0)],
        vec![rect(300.0, 0.0, 310.0, 10.0)],
        vec![rect(310.0, 0.0, 320.0, 10.0)],
    ]);
    let r = union(&s);
    assert_eq!(r.source, [0, 2]);
    let a = areas(&r.shapes);
    assert!(near(a[0], 17500.0) && near(a[1], 200.0), "{a:?}");
}

#[test]
fn union_of_two_sets_numbers_a_then_b() {
    let a = shapes([
        vec![rect(0.0, 0.0, 10.0, 10.0)],
        vec![rect(100.0, 0.0, 110.0, 10.0)],
    ]);
    let b = shapes([
        vec![rect(5.0, 0.0, 15.0, 10.0)],
        vec![rect(500.0, 0.0, 510.0, 10.0)],
    ]);
    let r = union_of(&a, &b);
    assert_eq!(r.source, [0, 1, 3]);
    assert!(near(area(&r.shapes, 0), 150.0));
}

#[test]
fn intersection_and_difference_keep_each_shape_of_a() {
    let a = shapes([
        vec![rect(0.0, 0.0, 100.0, 100.0)],
        vec![rect(200.0, 0.0, 300.0, 100.0)],
    ]);
    // b is two overlapping shapes: "all of b" is their union.
    let b = shapes([
        vec![rect(50.0, 20.0, 250.0, 60.0)],
        vec![rect(60.0, 40.0, 90.0, 90.0)],
    ]);
    let i = intersection(&a, &b);
    assert_eq!(i.source, [0, 1]);
    let ai = areas(&i.shapes);
    // 50 x 40 plus the part of the second below y = 60: 30 x 30; and 50 x 40.
    assert!(near(ai[0], 50.0 * 40.0 + 30.0 * 30.0), "{ai:?}");
    assert!(near(ai[1], 50.0 * 40.0), "{ai:?}");
    let d = difference(&a, &b);
    let total: f64 = areas(&d.shapes).iter().sum();
    assert!(near(total, 20000.0 - (50.0 * 40.0 * 2.0 + 900.0)));
    assert!(d.source.iter().all(|&s| s < 2));
    // clip is the same as intersection.
    assert_eq!(clip_shapes(&a, &b), i);
}

#[test]
fn a_shape_outside_or_inside_b_is_dropped_by_the_right_operation() {
    let a = one(10.0, 10.0, 20.0, 20.0);
    let big = one(0.0, 0.0, 100.0, 100.0);
    let far = one(500.0, 500.0, 600.0, 600.0);
    assert!(difference(&a, &big).source.is_empty());
    assert_eq!(intersection(&a, &big).source, [0]);
    assert!(intersection(&a, &far).source.is_empty());
    assert_eq!(difference(&a, &far).source, [0]);
    assert_eq!(difference(&a, &ShapeSet::default()).source, [0]);
    assert!(intersection(&a, &ShapeSet::default()).source.is_empty());
}

#[test]
fn a_difference_through_the_middle_leaves_a_hole() {
    let a = one(0.0, 0.0, 100.0, 100.0);
    let b = one(30.0, 30.0, 70.0, 70.0);
    let d = difference(&a, &b);
    assert_eq!(d.source, [0]);
    assert_eq!(d.shapes.contours_of(0).count(), 2);
    assert!(near(area(&d.shapes, 0), 8400.0));
}

// ---------------------------------------------------------------- lines

#[test]
fn clip_lines_keeps_the_inside_with_its_source() {
    let mask = shapes([vec![
        rect(0.0, 0.0, 100.0, 100.0),
        rect(40.0, 40.0, 60.0, 60.0),
    ]]);
    let l = lines(&[
        &[[-50.0, 10.0], [150.0, 10.0]],
        &[[-50.0, 50.0], [150.0, 50.0]],
        &[[-50.0, 200.0], [150.0, 200.0]],
    ]);
    let r = clip_lines(&l, &mask);
    assert_eq!(r.source, [0, 1, 1]);
    assert_eq!(r.lines.line(0), &[[0.0, 10.0], [100.0, 10.0]]);
    assert_eq!(r.lines.line(1), &[[0.0, 50.0], [40.0, 50.0]]);
    assert_eq!(r.lines.line(2), &[[60.0, 50.0], [100.0, 50.0]]);
}

#[test]
fn hatch_fills_a_square_with_parallel_lines() {
    let s = one(0.0, 0.0, 10.0, 10.0);
    // Horizontal, 2 apart from the origin: y = 0, 2, ... 10.
    let h = hatch(&s, 2.0, 0.0);
    assert_eq!(h.lines.len(), 6);
    assert_eq!(h.source, [0; 6]);
    assert_eq!(h.lines.line(1), &[[0.0, 2.0], [10.0, 2.0]]);
    // 90 degrees runs up the page: each line goes from y = 10 to y = 0.
    let v = hatch(&s, 2.0, 90.0);
    assert_eq!(v.lines.len(), 6);
    assert_eq!(v.lines.line(0), &[[0.0, 10.0], [0.0, 0.0]]);
    // Anchored to the origin: a shifted shape takes the lines it meets.
    let moved = one(1.0, 0.0, 11.0, 10.0);
    let m = hatch(&moved, 2.0, 90.0);
    assert_eq!(m.lines.line(0), &[[2.0, 10.0], [2.0, 0.0]]);
}

#[test]
fn hatch_at_45_is_clipped_to_each_shape_and_carries_its_source() {
    let s = shapes([
        vec![rect(0.0, 0.0, 10.0, 10.0)],
        vec![rect(1000.0, 1000.0, 1010.0, 1010.0)],
    ]);
    let h = hatch(&s, 1.0, 45.0);
    assert!(h.source.contains(&0) && h.source.contains(&1));
    // Far from the origin the lines still cross the shape fully.
    let far: f64 = (0..h.lines.len())
        .filter(|&i| h.source[i] == 1)
        .map(|i| {
            let l = h.lines.line(i);
            f64::from(l[1][0] - l[0][0]).hypot(f64::from(l[1][1] - l[0][1]))
        })
        .sum();
    assert!((far - 100.0 / 1.0).abs() < 1.0, "{far}");
    // 45 degrees points up and to the right on a y-down page.
    let l = h.lines.line(h.source.iter().position(|&x| x == 0).unwrap());
    assert!(l[1][0] > l[0][0] && l[1][1] < l[0][1]);
}

#[test]
fn hatch_breaks_at_a_hole() {
    let ring = shapes([vec![
        rect(0.0, 0.0, 100.0, 100.0),
        rect(30.0, 30.0, 70.0, 70.0),
    ]]);
    let h = hatch(&ring, 10.0, 0.0);
    // y = 50 crosses the hole: two pieces, left then right.
    let at: Vec<&[[f32; 2]]> = (0..h.lines.len())
        .map(|i| h.lines.line(i))
        .filter(|l| l[0][1] == 50.0)
        .collect();
    assert_eq!(
        at,
        vec![
            &[[0.0, 50.0], [30.0, 50.0]][..],
            &[[70.0, 50.0], [100.0, 50.0]][..]
        ]
    );
}

// ---------------------------------------------------------------- degenerate input

#[test]
fn bad_input_gives_nothing_and_no_panic() {
    let nan = f32::NAN;
    let bad = shapes([
        vec![vec![[0.0, 0.0], [nan, 0.0], [10.0, 10.0]]],
        vec![vec![[0.0, 0.0], [f32::INFINITY, 0.0], [10.0, 10.0]]],
        vec![vec![[0.0, 0.0], [1e30, 0.0], [10.0, 10.0]]],
        vec![vec![[0.0, 0.0], [5.0, 5.0]]],
        vec![vec![[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]]],
        vec![],
        vec![rect(0.0, 0.0, 10.0, 10.0)],
    ]);
    let good = one(0.0, 0.0, 100.0, 100.0);
    let cut = lines(&[
        &[[nan, 0.0], [5.0, 5.0]],
        &[[5.0, 5.0]],
        &[[5.0, 5.0], [5.0, 5.0]],
        &[[5.0, -1.0], [5.0, 11.0]],
    ]);
    let r = split(&bad, &cut, &[None, Some(u32::MAX)]);
    assert_eq!(r.pieces.source.len(), r.cut.len());
    // Unusable shapes pass through split unchanged; the good one is cut.
    assert_eq!(r.pieces.source, [0, 1, 2, 3, 4, 5, 6, 6]);
    for d in [0.0, 1.0, -1.0, f32::NAN, f32::INFINITY, -1e30, 1e30] {
        let _ = offset(&bad, d);
        let _ = offset(&good, d);
    }
    assert!(offset(&good, f32::NAN).source.is_empty());
    assert_eq!(offset(&bad, 1.0).source, [6]);
    assert_eq!(union(&bad).source, [6]);
    assert_eq!(intersection(&bad, &good).source, [6]);
    assert_eq!(difference(&good, &bad).source, [0]);
    let _ = clip_lines(&cut, &bad);
    for (s, a) in [
        (0.0, 0.0),
        (-1.0, 0.0),
        (nan, 0.0),
        (1.0, nan),
        (1e-30, 0.0),
        (1.0, 1e30),
    ] {
        let _ = hatch(&bad, s, a);
        let h = hatch(&good, s, a);
        if !(s > 0.0 && s.is_finite()) {
            assert!(h.lines.is_empty());
        }
    }
    // Empty sets.
    let none = ShapeSet::default();
    assert!(split(&none, &cut, &[]).pieces.source.is_empty());
    assert!(offset(&none, 1.0).source.is_empty());
    assert!(union(&none).source.is_empty());
    assert!(hatch(&none, 1.0, 0.0).source.is_empty());
    assert!(clip_lines(&LineSet::default(), &good).source.is_empty());
}

#[test]
fn results_are_the_same_every_time() {
    let s = shapes([
        vec![rect(0.0, 0.0, 100.0, 100.0), rect(30.0, 30.0, 70.0, 70.0)],
        vec![rect(50.0, 50.0, 150.0, 150.0)],
    ]);
    let cut = lines(&[
        &[[20.0, -5.0], [20.0, 200.0]],
        &[[-5.0, 60.0], [200.0, 80.0]],
    ]);
    assert_eq!(split(&s, &cut, &[]), split(&s, &cut, &[]));
    assert_eq!(offset(&s, -4.0), offset(&s, -4.0));
    assert_eq!(union(&s), union(&s));
    assert_eq!(hatch(&s, 3.0, 30.0), hatch(&s, 3.0, 30.0));
}

// ---------------------------------------------------------------- islands and tiny shapes

#[test]
fn a_cut_between_the_islands_of_a_shape_changes_nothing() {
    let two = vec![rect(0.0, 0.0, 10.0, 10.0), rect(20.0, 0.0, 30.0, 10.0)];
    let s = shapes([two.clone()]);
    let r = split(&s, &lines(&[&[[15.0, -5.0], [15.0, 15.0]]]), &[]);
    assert_eq!(r.pieces.source, [0]);
    assert_eq!(r.cut, [false]);
    assert_eq!(r.pieces.shapes, s);
    // Through one island, the other is a piece of its own.
    let r = split(&s, &lines(&[&[[5.0, -5.0], [5.0, 15.0]]]), &[]);
    assert_eq!(r.pieces.source, [0, 0, 0]);
    assert_eq!(r.cut, [true, true, true]);
}

#[test]
fn union_keeps_every_island_of_a_shape() {
    let s = shapes([vec![
        rect(0.0, 0.0, 10.0, 10.0),
        rect(20.0, 0.0, 30.0, 10.0),
    ]]);
    let r = union(&s);
    assert_eq!(r.source, [0, 0]);
    assert!(near(areas(&r.shapes).iter().sum(), 200.0));
    // A bow tie crosses itself: two triangles.
    let tie = shapes([vec![vec![
        [0.0, 0.0],
        [10.0, 10.0],
        [10.0, 0.0],
        [0.0, 10.0],
    ]]]);
    let r = union(&tie);
    assert!(near(areas(&r.shapes).iter().sum(), 50.0), "{r:?}");
    assert!(r.source.iter().all(|&s| s == 0));
}

#[test]
fn union_keeps_small_shapes_on_a_large_page() {
    let mut list = vec![vec![rect(0.0, 0.0, 3000.0, 3000.0)]];
    for k in 0..200 {
        let (x, y) = (3100.0 + k as f32 * 1.37, 17.3 + k as f32 * 3.11);
        list.push(vec![rect(x, y, x + 0.5, y + 0.5)]);
    }
    let s = ShapeSet::from_contours(list);
    assert_eq!(union(&s).source.len(), 201);
}
