//! The crate's cutting and combining against what the shapely prototype made of
//! the same input: the real runs of the Cuts, Chords and Lattice sketches, plus
//! hard cases (a ring with a hole, cuts grazing a corner or running along an
//! edge, sharp offsets, insets that split a shape or remove it).
//! `tests/fixtures/cutting.txt` holds input and the prototype's pieces.

use preset_geometry::{
    difference, hatch, intersection, offset, split, union, LineSet, Pieces, ShapeSet,
};

struct Case {
    name: String,
    op: String,
    d: f32,
    spacing: f32,
    angle: f32,
    shapes: Vec<Vec<Vec<[f32; 2]>>>,
    other: Vec<Vec<Vec<[f32; 2]>>>,
    cuts: Vec<(Option<u32>, Vec<[f32; 2]>)>,
    areas: Vec<(u32, f64)>,
    lines: Vec<(u32, Vec<[f64; 2]>)>,
}

fn pts(s: &str) -> Vec<[f32; 2]> {
    s.split_whitespace()
        .map(|p| {
            let (x, y) = p.split_once(',').unwrap();
            [x.parse().unwrap(), y.parse().unwrap()]
        })
        .collect()
}

fn cases() -> Vec<Case> {
    let text = include_str!("fixtures/cutting.txt");
    let mut out: Vec<Case> = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let (head, rest) = line.split_once(' ').unwrap();
        if head == "case" {
            let mut it = rest.split(' ');
            let mut c = Case {
                name: it.next().unwrap().into(),
                op: it.next().unwrap().into(),
                d: 0.0,
                spacing: 0.0,
                angle: 0.0,
                shapes: vec![],
                other: vec![],
                cuts: vec![],
                areas: vec![],
                lines: vec![],
            };
            for kv in it {
                let (k, v) = kv.split_once('=').unwrap();
                let v: f32 = v.parse().unwrap();
                match k {
                    "d" => c.d = v,
                    "spacing" => c.spacing = v,
                    _ => c.angle = v,
                }
            }
            out.push(c);
            continue;
        }
        let c = out.last_mut().unwrap();
        match head {
            "shape" => c.shapes.push(rest.split(" | ").map(pts).collect()),
            "other" => c.other.push(rest.split(" | ").map(pts).collect()),
            "cut" => {
                let (t, body) = match rest.strip_prefix("shape=") {
                    Some(r) => {
                        let (n, b) = r.split_once(' ').unwrap();
                        (Some(n.parse().unwrap()), b)
                    }
                    None => (None, rest),
                };
                c.cuts.push((t, pts(body)));
            }
            _ => {
                let (src, tail) = rest.strip_prefix("src=").unwrap().split_once(' ').unwrap();
                let src: u32 = src.parse().unwrap();
                if let Some(a) = tail.strip_prefix("area=") {
                    c.areas.push((src, a.parse().unwrap()));
                } else {
                    let p = pts(tail.strip_prefix("pts ").unwrap());
                    c.lines
                        .push((src, p.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()));
                }
            }
        }
    }
    out
}

fn set(shapes: &[Vec<Vec<[f32; 2]>>]) -> ShapeSet {
    ShapeSet::from_contours(shapes.iter().cloned())
}

fn ring_area(c: &[[f32; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        s += a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64;
    }
    s / 2.0
}

fn piece_area(set: &ShapeSet, i: usize) -> f64 {
    set.contours_of(i)
        .enumerate()
        .map(|(k, c)| {
            if k == 0 {
                ring_area(c).abs()
            } else {
                -ring_area(c).abs()
            }
        })
        .sum()
}

fn run(c: &Case) -> Pieces {
    let a = set(&c.shapes);
    match c.op.as_str() {
        "split" => {
            let lines = LineSet::from_polylines(c.cuts.iter().map(|(_, p)| p.clone()));
            let target: Vec<Option<u32>> = c.cuts.iter().map(|(t, _)| *t).collect();
            split(&a, &lines, &target).pieces
        }
        "offset" => offset(&a, c.d),
        "union" => union(&a),
        "intersection" => intersection(&a, &set(&c.other)),
        "difference" => difference(&a, &set(&c.other)),
        op => panic!("op {op}"),
    }
}

/// Worst differences seen: (piece area, total area per case, relative to the
/// case's total area).
#[derive(Default)]
struct Worst {
    piece: f64,
    piece_case: String,
    piece_rel: f64,
    rel_case: String,
    total: f64,
    total_case: String,
    pieces: usize,
    cases: usize,
}

fn compare_areas(c: &Case, got: &Pieces, w: &mut Worst, problems: &mut Vec<String>) {
    // Per source: same number of pieces, areas equal when sorted.
    let mut want: Vec<(u32, f64)> = c.areas.clone();
    let mut have: Vec<(u32, f64)> = (0..got.source.len())
        .map(|i| (got.source[i], piece_area(&got.shapes, i)))
        .collect();
    let key = |a: &(u32, f64), b: &(u32, f64)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
    want.sort_by(key);
    have.sort_by(key);
    if want.len() != have.len() || want.iter().zip(&have).any(|(a, b)| a.0 != b.0) {
        problems.push(format!(
            "{} {}: pieces {} (prototype {}) {:?} vs {:?}",
            c.name,
            c.op,
            have.len(),
            want.len(),
            have.iter()
                .map(|p| (p.0, (p.1 * 100.0).round() / 100.0))
                .collect::<Vec<_>>(),
            want.iter()
                .map(|p| (p.0, (p.1 * 100.0).round() / 100.0))
                .collect::<Vec<_>>(),
        ));
        return;
    }
    w.cases += 1;
    w.pieces += want.len();
    for (a, b) in want.iter().zip(&have) {
        let d = (a.1 - b.1).abs();
        let rel = d / a.1.abs().max(1.0);
        if rel > w.piece_rel {
            w.piece_rel = rel;
            w.rel_case = format!("{} {}", c.name, c.op);
        }
        if d > w.piece {
            w.piece = d;
            w.piece_case = format!("{} {}", c.name, c.op);
        }
    }
    let (ta, tb): (f64, f64) = (
        want.iter().map(|p| p.1).sum(),
        have.iter().map(|p| p.1).sum(),
    );
    let rel = (ta - tb).abs() / ta.abs().max(1.0);
    if rel > w.total {
        w.total = rel;
        w.total_case = format!("{} {}", c.name, c.op);
    }
}

/// Cuts the prototype didn't make: it only kept the part of a cut that holds the
/// cut's midpoint, and in these the midpoint is in a hole, a notch or between
/// two shapes. They are hand-checked in `cutting.rs` instead.
const PROTOTYPE_MISSES: [&str; 3] = ["ring_through_hole", "notch_cut_three", "two_shapes_all"];

// The prototype computes in f64; this crate takes f32 vertices and puts them on
// an i32 grid. Cuts, booleans and ordinary offsets agree to about 1e-7 of a
// piece's area. A sharp corner is the exception: the prototype bevels past a
// miter limit of 4 and i_overlay clips the miter, so offsets of a spiky star
// differ by up to 4e-5 of its area.
const PIECE_REL_TOL: f64 = 1e-4;
const TOTAL_TOL: f64 = 1e-4; // relative

#[test]
fn shape_operations_match_the_prototype() {
    let mut w = Worst::default();
    let mut problems = Vec::new();
    for c in cases()
        .iter()
        .filter(|c| c.op != "hatch" && !PROTOTYPE_MISSES.contains(&c.name.as_str()))
    {
        let got = run(c);
        compare_areas(c, &got, &mut w, &mut problems);
    }
    eprintln!(
        "cases {} pieces {} worst piece area diff {:.3e} ({}), worst piece rel diff {:.3e} ({}), worst total rel diff {:.3e} ({})",
        w.cases, w.pieces, w.piece, w.piece_case, w.piece_rel, w.rel_case, w.total, w.total_case
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        w.piece_rel <= PIECE_REL_TOL,
        "{} {}",
        w.piece_rel,
        w.rel_case
    );
    assert!(w.total <= TOTAL_TOL, "{} {}", w.total, w.total_case);
}

#[test]
fn split_pieces_tile_the_shape() {
    // No gaps and no overlaps: the pieces of every cut shape add up to the
    // shape, and melted back together give the shape's area again.
    let mut worst = 0.0f64;
    for c in cases().iter().filter(|c| c.op == "split") {
        let a = set(&c.shapes);
        let got = run(c);
        for i in 0..a.len() {
            let own: Vec<usize> = (0..got.source.len())
                .filter(|&k| got.source[k] as usize == i)
                .collect();
            let sum: f64 = own.iter().map(|&k| piece_area(&got.shapes, k)).sum();
            let whole = piece_area(&a, i);
            worst = worst.max((sum - whole).abs() / whole.abs().max(1.0));
            if own.len() > 1 {
                let rings: Vec<Vec<Vec<[f32; 2]>>> = own
                    .iter()
                    .map(|&k| {
                        got.shapes
                            .contours_of(k)
                            .map(<[[f32; 2]]>::to_vec)
                            .collect()
                    })
                    .collect();
                let melted = union(&ShapeSet::from_contours(rings));
                let m: f64 = (0..melted.source.len())
                    .map(|k| piece_area(&melted.shapes, k))
                    .sum();
                assert!(
                    (m - sum).abs() / whole.abs().max(1.0) < 1e-5,
                    "{}: overlap {m} vs {sum}",
                    c.name
                );
            }
        }
    }
    eprintln!("worst relative gap or overlap: {worst:.3e}");
    assert!(worst < 1e-5);
}

fn length(l: &[[f32; 2]]) -> f64 {
    l.windows(2)
        .map(|w| ((w[1][0] - w[0][0]) as f64).hypot((w[1][1] - w[0][1]) as f64))
        .sum()
}

#[test]
fn hatch_matches_the_prototype() {
    // The prototype's lines are a fixed length from the origin, so it drops the
    // far ends of lines on shapes far from it (cuts1, cuts2), and lines lying
    // on an outline come out differently (one line or three, one edge or
    // none). Those cases are checked on total length against area / spacing
    // instead, which holds for any hatch.
    let (mut worst_end, mut worst_len, mut exact, mut by_length) = (0.0f64, 0.0f64, 0, 0);
    for c in cases().iter().filter(|c| c.op == "hatch") {
        let a = set(&c.shapes);
        let got = hatch(&a, c.spacing, c.angle);
        let mut have: Vec<(u32, Vec<[f64; 2]>)> = (0..got.source.len())
            .map(|i| {
                let mut p: Vec<[f64; 2]> = got
                    .lines
                    .line(i)
                    .iter()
                    .map(|p| [p[0] as f64, p[1] as f64])
                    .collect();
                if p[0] > p[p.len() - 1] {
                    p.reverse();
                }
                (got.source[i], p)
            })
            .collect();
        let mut want = c.lines.clone();
        let key = |a: &(u32, Vec<[f64; 2]>), b: &(u32, Vec<[f64; 2]>)| {
            a.0.cmp(&b.0)
                .then(a.1[0][0].round().total_cmp(&b.1[0][0].round()))
                .then(a.1[0][1].total_cmp(&b.1[0][1]))
        };
        have.sort_by(|a, b| key(a, b));
        want.sort_by(|a, b| key(a, b));
        let mut case_end = 0.0f64;
        let mut case_len = 0.0f64;
        let same = have.len() == want.len()
            && have.iter().zip(&want).all(|(a, b)| {
                let (fa, la, fb, lb) = (a.1[0], a.1[a.1.len() - 1], b.1[0], b.1[b.1.len() - 1]);
                case_end = case_end
                    .max((fa[0] - fb[0]).hypot(fa[1] - fb[1]))
                    .max((la[0] - lb[0]).hypot(la[1] - lb[1]));
                case_len = case_len.max(
                    ((fa[0] - la[0]).hypot(fa[1] - la[1]) - (fb[0] - lb[0]).hypot(fb[1] - lb[1]))
                        .abs(),
                );
                a.0 == b.0
            })
            && case_end < 1e-3;
        if same {
            exact += 1;
            worst_end = worst_end.max(case_end);
            worst_len = worst_len.max(case_len);
        } else {
            by_length += 1;
            let total: f64 = (0..got.lines.len())
                .map(|i| length(got.lines.line(i)))
                .sum();
            let area: f64 = (0..a.len()).map(|i| piece_area(&a, i)).sum();
            let ideal = area / c.spacing as f64;
            let outline: f64 = (0..a.len())
                .flat_map(|i| a.contours_of(i))
                .map(|r| {
                    (0..r.len())
                        .map(|k| {
                            let (p, q) = (r[k], r[(k + 1) % r.len()]);
                            ((q[0] - p[0]) as f64).hypot((q[1] - p[1]) as f64)
                        })
                        .sum::<f64>()
                })
                .sum();
            eprintln!(
                "  hatch {}: {} lines (prototype {}), length {:.1}, area / spacing {:.1}, outline {:.0}",
                c.name, have.len(), want.len(), total, ideal, outline
            );
            // A line on an outline counts once for each side it could belong to.
            assert!(
                (total - ideal).abs() <= 0.01 * ideal + outline,
                "{}",
                c.name
            );
        }
    }
    eprintln!("hatch: {exact} cases with the same lines (worst end distance {worst_end:.3e}, length {worst_len:.3e}), {by_length} by length");
    assert!(worst_end < 1e-3);
}
