//! Cutting and combining: polygon operations on [`ShapeSet`]s and [`LineSet`]s,
//! on `i_overlay`.
//!
//! Every function is pure and deterministic, and every result says which input
//! shape (or line) each piece came from in `source`, so a caller can carry its
//! columns across. Pieces come back as geometry only; the other columns of the
//! input set are the caller's to copy.
//!
//! Shapes are filled even-odd: a shape's first contour is its outline and any
//! further contour is a hole (or an island inside a hole). Pieces come back
//! with the outline wound clockwise as seen on a y-down page (a positive
//! shoelace sum) and holes the other way, each contour starting at the vertex
//! nearest the top left of its bounds. Pieces are ordered by input shape, then
//! by the top left of their bounds (x, then y).
//!
//! `i_overlay` works on an integer grid fitted to the input, so results land on
//! that grid: with page-sized shapes (hundreds of units) the grid is finer than
//! `f32` can tell apart. Input that can't be used, a vertex that is not finite
//! or beyond ±1e9, drops that shape from the result (only [`split`] keeps it,
//! unchanged); a contour of fewer than three vertices is dropped, and a shape
//! left with no outline vanishes. Nothing here panics on such input.

use crate::{LineSet, ShapeSet};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::clip::FloatClip;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::float::slice::FloatSlice;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
use i_overlay::string::clip::ClipRule;

type Pt = [f64; 2];
type Contours = Vec<Vec<Pt>>;
/// Outline first, then holes, as `i_overlay` returns them.
type Region = Vec<Vec<Pt>>;

/// Vertices beyond this are treated as unusable, so the integer grid keeps a
/// sane scale.
const LIMIT: f64 = 1e9;
/// Offset joins sharper than this (the interior angle, in radians) are
/// bevelled: the same cut-off as a miter limit of 4.
const MITER_ANGLE: f64 = 0.505_361_0;

/// Shapes cut or combined, each piece with the input shape it came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pieces {
    /// Geometry only: no columns.
    pub shapes: ShapeSet,
    /// For each piece, the index of the input shape it came from. For
    /// [`union_of`] the index runs over `a`'s shapes then `b`'s.
    pub source: Vec<u32>,
}

/// The result of [`split`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Split {
    pub pieces: Pieces,
    /// For each piece, whether its source was cut into more than one piece. A
    /// shape no cut crosses comes through once, unchanged, with `false`.
    pub cut: Vec<bool>,
}

/// Lines cut from lines or made from shapes, each with the input it came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinePieces {
    /// Geometry only: no columns.
    pub lines: LineSet,
    /// For each line, the index of the input line ([`clip_lines`]) or shape
    /// ([`hatch`]) it came from.
    pub source: Vec<u32>,
}

// ---------------------------------------------------------------- reading input

fn usable(p: &[f32; 2]) -> bool {
    p[0].is_finite()
        && p[1].is_finite()
        && f64::from(p[0]).abs() <= LIMIT
        && f64::from(p[1]).abs() <= LIMIT
}

fn widen(c: &[[f32; 2]]) -> Vec<Pt> {
    c.iter()
        .map(|p| [f64::from(p[0]), f64::from(p[1])])
        .collect()
}

/// The contours of shape `i` as f64, or `None` when the shape can't be used:
/// a vertex unusable, or no outline of three vertices.
fn read_shape(set: &ShapeSet, i: usize) -> Option<Contours> {
    let mut out = Contours::new();
    for (k, c) in set.contours_of(i).enumerate() {
        if c.iter().any(|p| !usable(p)) {
            return None;
        }
        if c.len() < 3 {
            if k == 0 {
                return None;
            }
            continue;
        }
        out.push(widen(c));
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// A shape's own regions: its contours resolved even-odd into outlines with
/// holes, wound the way `i_overlay` wants.
fn resolve(contours: &Contours) -> Vec<Region> {
    contours.simplify_shape(FillRule::EvenOdd)
}

fn flat(regions: &[Region]) -> Contours {
    regions.iter().flatten().cloned().collect()
}

/// Every shape of `set` melted into one set of contours (non-zero fill).
fn melt(set: &ShapeSet) -> Contours {
    let mut all = Contours::new();
    for i in 0..set.len() {
        if let Some(c) = read_shape(set, i) {
            all.extend(flat(&resolve(&c)));
        }
    }
    if all.len() < 2 {
        return all;
    }
    flat(&all.simplify_shape(FillRule::NonZero))
}

fn extent(points: impl Iterator<Item = Pt>) -> Option<[f64; 4]> {
    let mut b: Option<[f64; 4]> = None;
    for p in points {
        let e = b.get_or_insert([p[0], p[1], p[0], p[1]]);
        e[0] = e[0].min(p[0]);
        e[1] = e[1].min(p[1]);
        e[2] = e[2].max(p[0]);
        e[3] = e[3].max(p[1]);
    }
    b
}

fn diag(b: [f64; 4]) -> f64 {
    (b[2] - b[0]).hypot(b[3] - b[1])
}

// ---------------------------------------------------------------- writing output

fn signed_area(c: &[Pt]) -> f64 {
    let mut s = 0.0;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// The contour wound as asked (`positive`: positive shoelace sum), starting at
/// the vertex nearest the top left of its bounds, in f32.
fn tidy(c: &[Pt], positive: bool) -> Vec<[f32; 2]> {
    let mut v: Vec<Pt> = c.to_vec();
    if (signed_area(&v) > 0.0) != positive {
        v.reverse();
    }
    let b = extent(v.iter().copied()).unwrap_or([0.0; 4]);
    let mut best = 0;
    let mut best_d = f64::INFINITY;
    for (k, p) in v.iter().enumerate() {
        let d = (p[0] - b[0]).powi(2) + (p[1] - b[1]).powi(2);
        if d < best_d {
            best_d = d;
            best = k;
        }
    }
    v.rotate_left(best);
    v.iter().map(|p| [p[0] as f32, p[1] as f32]).collect()
}

/// Pieces gathered per source, ordered on the way out.
#[derive(Default)]
struct Gather {
    items: Vec<(u32, Region, bool)>,
}

impl Gather {
    fn add(&mut self, source: usize, region: Region, cut: bool, min_area: f64) {
        let Some(outer) = region.first() else { return };
        if outer.len() < 3 || signed_area(outer).abs() <= min_area {
            return;
        }
        self.items.push((source as u32, region, cut));
    }

    fn finish(mut self) -> Split {
        let key = |r: &Region| {
            extent(r[0].iter().copied())
                .map_or([0.0; 2], |b| [b[0] as f32 as f64, b[1] as f32 as f64])
        };
        // A stable sort on (source, top left): ties keep i_overlay's own
        // (deterministic) order.
        self.items.sort_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| {
                let (ka, kb) = (key(&a.1), key(&b.1));
                ka[0].total_cmp(&kb[0]).then(ka[1].total_cmp(&kb[1]))
            })
        });
        let mut out = Split::default();
        let mut rings: Vec<Vec<Vec<[f32; 2]>>> = Vec::new();
        for (source, region, cut) in self.items {
            let shape: Vec<Vec<[f32; 2]>> = region
                .iter()
                .enumerate()
                .filter(|(k, c)| *k == 0 || c.len() >= 3)
                .map(|(k, c)| tidy(c, k == 0))
                .collect();
            rings.push(shape);
            out.pieces.source.push(source);
            out.cut.push(cut);
        }
        out.pieces.shapes = ShapeSet::from_contours(rings);
        out
    }
}

/// The smallest piece worth keeping: grid-sized slivers go.
fn min_area(bounds: Option<[f64; 4]>) -> f64 {
    bounds.map_or(0.0, |b| 1e-9 * diag(b).max(1.0).powi(2))
}

fn bounds_of(sets: &[&ShapeSet]) -> Option<[f64; 4]> {
    extent(
        sets.iter()
            .flat_map(|s| s.xy.iter())
            .filter(|p| usable(p))
            .map(|p| [f64::from(p[0]), f64::from(p[1])]),
    )
}

// ---------------------------------------------------------------- split

struct Cut {
    pts: Vec<Pt>,
    target: Option<u32>,
}

fn read_cuts(cuts: &LineSet, target: &[Option<u32>]) -> Vec<Cut> {
    let mut out = Vec::new();
    for j in 0..cuts.len() {
        let line = cuts.line(j);
        if line.len() < 2 || line.iter().any(|p| !usable(p)) {
            continue;
        }
        let mut pts: Vec<Pt> = Vec::with_capacity(line.len());
        for p in widen(line) {
            if pts.last() != Some(&p) {
                pts.push(p);
            }
        }
        if pts.len() < 2 {
            continue;
        }
        out.push(Cut {
            pts,
            target: target.get(j).copied().flatten(),
        });
    }
    out
}

/// Where the ray `from + t * dir` first meets a contour edge, with `t > skip`.
fn ray_hit(contours: &Contours, from: Pt, dir: Pt, skip: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for c in contours {
        for k in 0..c.len() {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let den = dir[0] * e[1] - dir[1] * e[0];
            if den.abs() < 1e-300 {
                continue;
            }
            let w = [a[0] - from[0], a[1] - from[1]];
            let t = (w[0] * e[1] - w[1] * e[0]) / den;
            let u = (w[0] * dir[1] - w[1] * dir[0]) / den;
            if t > skip && (-1e-12..=1.0 + 1e-12).contains(&u) && best.is_none_or(|b| t < b) {
                best = Some(t);
            }
        }
    }
    best
}

fn dist_to_edges(contours: &Contours, p: Pt) -> f64 {
    let mut best = f64::INFINITY;
    for c in contours {
        for k in 0..c.len() {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let l2 = e[0] * e[0] + e[1] * e[1];
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            best = best.min((p[0] - a[0] - t * e[0]).hypot(p[1] - a[1] - t * e[1]));
        }
    }
    best
}

fn inside_even_odd(contours: &Contours, p: Pt) -> bool {
    let mut inside = false;
    for c in contours {
        for k in 0..c.len() {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                inside = !inside;
            }
        }
    }
    inside
}

/// Pushes the end `end` (reached by moving along `dir`) on to the outline when
/// it stops short inside the shape, and a hair past it when it already sits on
/// the outline, so the cut crosses the outline cleanly on the grid.
fn extend_end(contours: &Contours, end: Pt, dir: Pt, tol: f64) -> Pt {
    let near = dist_to_edges(contours, end);
    let reach = if near <= tol {
        Some(0.0)
    } else if inside_even_odd(contours, end) {
        ray_hit(contours, end, dir, tol)
    } else {
        None
    };
    match reach {
        Some(t) => {
            let t = t + 4.0 * tol;
            [end[0] + dir[0] * t, end[1] + dir[1] * t]
        }
        None => end,
    }
}

fn unit(a: Pt, b: Pt) -> Option<Pt> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    (l > 0.0 && l.is_finite()).then(|| [d[0] / l, d[1] / l])
}

/// Cuts shapes along polylines.
///
/// `target[j]` names the one shape cut `j` applies to; `None`, or a `target`
/// shorter than `cuts`, means every shape the cut crosses. A cut that stops
/// short of the outline, inside the shape, is extended straight on (along its
/// last segment) to the outline; an end outside the shape isn't. A shape no
/// cut crosses comes through once and unchanged, exactly as it went in, even one
/// of several islands; once a cut divides it, each island is a piece. A cut
/// that only touches a corner or runs along an edge leaves its shape in one
/// piece, and so unchanged.
///
/// Holes (extra contours, even-odd) are kept by the pieces they fall in, and a
/// cut through one splits the shape around it.
pub fn split(shapes: &ShapeSet, cuts: &LineSet, target: &[Option<u32>]) -> Split {
    let cuts = read_cuts(cuts, target);
    let bounds = bounds_of(&[shapes]);
    let min_area = min_area(bounds);
    let n = shapes.len();
    let mut per: Vec<Vec<usize>> = vec![Vec::new(); n];
    let cut_boxes: Vec<[f64; 4]> = cuts
        .iter()
        .map(|c| extent(c.pts.iter().copied()).unwrap_or([0.0; 4]))
        .collect();
    let read: Vec<Option<Contours>> = (0..n).map(|i| read_shape(shapes, i)).collect();
    let boxes: Vec<Option<[f64; 4]>> = read
        .iter()
        .map(|r| r.as_ref().and_then(|c| extent(c.iter().flatten().copied())))
        .collect();
    for (j, cut) in cuts.iter().enumerate() {
        let hits = |i: usize| match (&boxes[i], &cut_boxes[j]) {
            (Some(s), c) => s[0] <= c[2] && c[0] <= s[2] && s[1] <= c[3] && c[1] <= s[3],
            _ => false,
        };
        match cut.target {
            Some(t) if (t as usize) < n => per[t as usize].push(j),
            Some(_) => {}
            None => {
                for (i, list) in per.iter_mut().enumerate() {
                    if hits(i) {
                        list.push(j);
                    }
                }
            }
        }
    }

    let mut g = Gather::default();
    let mut kept_whole: Vec<usize> = Vec::new();
    for i in 0..n {
        let (Some(contours), Some(b)) = (&read[i], &boxes[i]) else {
            kept_whole.push(i);
            continue;
        };
        let tol = 1e-6 * diag(*b).max(1e-30);
        let strings: Vec<Vec<Pt>> = per[i]
            .iter()
            .filter_map(|&j| {
                let mut pts = cuts[j].pts.clone();
                let len = pts.len();
                let d0 = unit(pts[1], pts[0])?;
                let d1 = unit(pts[len - 2], pts[len - 1])?;
                pts[0] = extend_end(contours, pts[0], d0, tol);
                pts[len - 1] = extend_end(contours, pts[len - 1], d1, tol);
                Some(pts)
            })
            .collect();
        let regions = if strings.is_empty() {
            Vec::new()
        } else {
            contours.slice_by(&strings, FillRule::EvenOdd)
        };
        let regions: Vec<Region> = regions
            .into_iter()
            .filter(|r| r.first().is_some_and(|o| signed_area(o).abs() > min_area))
            .collect();
        // A shape can be several islands before any cut (separate contours, or
        // one that crosses itself), so a cut is what adds a piece to those.
        let before = if regions.len() <= 1 {
            1
        } else {
            resolve(contours)
                .iter()
                .filter(|r| r.first().is_some_and(|o| signed_area(o).abs() > min_area))
                .count()
        };
        if regions.len() <= before.max(1) {
            kept_whole.push(i);
        } else {
            for r in regions {
                g.add(i, r, true, min_area);
            }
        }
    }
    let mut out = g.finish();
    // Uncut shapes go back in as they came, at their place by source.
    let mut merged = Vec::new();
    let mut src = Vec::new();
    let mut cut = Vec::new();
    let mut at = 0;
    let mut whole = kept_whole.into_iter().peekable();
    let total_cut = out.pieces.source.len();
    loop {
        let next_cut = (at < total_cut).then(|| out.pieces.source[at] as usize);
        let next_whole = whole.peek().copied();
        let take_cut = match (next_cut, next_whole) {
            (None, None) => break,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (Some(c), Some(w)) => c < w,
        };
        if take_cut {
            merged.push(
                out.pieces
                    .shapes
                    .contours_of(at)
                    .map(<[[f32; 2]]>::to_vec)
                    .collect::<Vec<_>>(),
            );
            src.push(next_cut.unwrap_or(0) as u32);
            cut.push(true);
            at += 1;
        } else if let Some(w) = whole.next() {
            merged.push(shapes.contours_of(w).map(<[[f32; 2]]>::to_vec).collect());
            src.push(w as u32);
            cut.push(false);
        }
    }
    out.pieces.shapes = ShapeSet::from_contours(merged);
    out.pieces.source = src;
    out.cut = cut;
    out
}

// ---------------------------------------------------------------- offset

/// Grows every shape by `d` (shrinks it for a negative `d`), with sharp
/// corners (mitred up to a miter limit of 4, bevelled past it) and holes
/// moving the other way. A shape that shrinks to nothing is dropped; one that
/// splits in two gives two pieces with the same source. A `d` of 0 returns the
/// shapes as they are, and a `d` that isn't finite returns nothing.
pub fn offset(shapes: &ShapeSet, d: f32) -> Pieces {
    let d = f64::from(d);
    let min_area = min_area(bounds_of(&[shapes]));
    let mut g = Gather::default();
    for i in 0..shapes.len() {
        let Some(contours) = read_shape(shapes, i) else {
            continue;
        };
        let regions = resolve(&contours);
        let grown: Vec<Region> = if d == 0.0 {
            regions
        } else if !d.is_finite() {
            Vec::new()
        } else {
            let style = OutlineStyle::new(d).line_join(LineJoin::Miter(MITER_ANGLE));
            let mut all = Contours::new();
            for r in &regions {
                for out in r.outline(&style) {
                    all.extend(out);
                }
            }
            if all.is_empty() {
                Vec::new()
            } else {
                all.simplify_shape(FillRule::NonZero)
            }
        };
        for r in grown {
            g.add(i, r, false, min_area);
        }
    }
    g.finish().pieces
}

// ---------------------------------------------------------------- booleans

/// Which input shape each result region comes from: the lowest-numbered one with
/// an island in it. `inputs` holds the islands with their shape's index; an
/// island is connected, so exactly one region holds it. `slack` covers the
/// rounding to the grid, which is fitted to all the input and not to one island.
fn owners(inputs: &[(usize, Region)], regions: &[Region], slack: f64) -> Vec<Option<usize>> {
    let rb: Vec<Option<[f64; 4]>> = regions
        .iter()
        .map(|r| extent(r[0].iter().copied()))
        .collect();
    let mut sources: Vec<Option<usize>> = vec![None; regions.len()];
    for (i, c) in inputs {
        let Some(ib) = extent(c.iter().flatten().copied()) else {
            continue;
        };
        let holders: Vec<usize> = (0..regions.len())
            .filter(|&k| {
                rb[k].is_some_and(|b| {
                    b[0] <= ib[0] + slack
                        && b[1] <= ib[1] + slack
                        && b[2] >= ib[2] - slack
                        && b[3] >= ib[3] - slack
                })
            })
            .collect();
        let holder = match holders.as_slice() {
            [] => None,
            [only] => Some(*only),
            many => many.iter().copied().max_by(|&a, &b| {
                let area = |k: usize| -> f64 {
                    c.overlay(&regions[k], OverlayRule::Intersect, FillRule::NonZero)
                        .iter()
                        .map(region_area)
                        .sum()
                };
                area(a).total_cmp(&area(b)).then(b.cmp(&a))
            }),
        };
        if let Some(k) = holder {
            sources[k] = Some(sources[k].map_or(*i, |s| s.min(*i)));
        }
    }
    sources
}

fn region_area(r: &Region) -> f64 {
    let mut a = 0.0;
    for (k, c) in r.iter().enumerate() {
        let s = signed_area(c).abs();
        if k == 0 {
            a += s;
        } else {
            a -= s;
        }
    }
    a
}

fn union_all(sets: &[&ShapeSet]) -> Pieces {
    let mut inputs: Vec<(usize, Region)> = Vec::new();
    let mut all = Contours::new();
    let mut base = 0;
    for set in sets {
        for i in 0..set.len() {
            let Some(c) = read_shape(set, i) else {
                continue;
            };
            for island in resolve(&c) {
                all.extend(island.iter().cloned());
                inputs.push((base + i, island));
            }
        }
        base += set.len();
    }
    let regions = if all.is_empty() {
        Vec::new()
    } else {
        all.simplify_shape(FillRule::NonZero)
    };
    let regions: Vec<Region> = regions.into_iter().filter(|r| !r.is_empty()).collect();
    let bounds = bounds_of(sets);
    let slack = 1e-7 * bounds.map_or(0.0, diag);
    let src = owners(&inputs, &regions, slack);
    let min_area = min_area(bounds);
    let mut g = Gather::default();
    for (r, s) in regions.into_iter().zip(src) {
        if let Some(s) = s {
            g.add(s, r, false, min_area);
        }
    }
    g.finish().pieces
}

/// Melts the overlapping (and edge-sharing) shapes of one set together. Each
/// result is attributed to the lowest-numbered shape that went into it.
pub fn union(shapes: &ShapeSet) -> Pieces {
    union_all(&[shapes])
}

/// Both sets melted together. `source` runs over `a`'s shapes and then `b`'s,
/// so a caller concatenates the columns in that order.
pub fn union_of(a: &ShapeSet, b: &ShapeSet) -> Pieces {
    union_all(&[a, b])
}

fn combine(a: &ShapeSet, b: &ShapeSet, rule: OverlayRule) -> Pieces {
    let clip = melt(b);
    let min_area = min_area(bounds_of(&[a, b]));
    let mut g = Gather::default();
    for i in 0..a.len() {
        let Some(contours) = read_shape(a, i) else {
            continue;
        };
        let subject = flat(&resolve(&contours));
        let regions: Vec<Region> = if clip.is_empty() {
            match rule {
                OverlayRule::Intersect => Vec::new(),
                _ => subject.simplify_shape(FillRule::NonZero),
            }
        } else {
            subject.overlay(&clip, rule, FillRule::NonZero)
        };
        for r in regions {
            g.add(i, r, false, min_area);
        }
    }
    g.finish().pieces
}

/// Each shape of `a` cut to what lies inside all of `b` (the melted union of
/// `b`'s shapes), as the shape's pieces. A shape that falls outside is dropped.
pub fn intersection(a: &ShapeSet, b: &ShapeSet) -> Pieces {
    combine(a, b, OverlayRule::Intersect)
}

/// Each shape of `a` cut to what lies outside all of `b`. A shape wholly inside
/// `b` is dropped.
pub fn difference(a: &ShapeSet, b: &ShapeSet) -> Pieces {
    combine(a, b, OverlayRule::Difference)
}

/// Shapes kept where they lie inside `by`: the same as [`intersection`].
pub fn clip_shapes(shapes: &ShapeSet, by: &ShapeSet) -> Pieces {
    intersection(shapes, by)
}

// ---------------------------------------------------------------- lines

fn finish_lines(mut items: Vec<(u32, Vec<Pt>)>) -> LinePieces {
    // Callers sort what order they want before this; keep it as given.
    let mut out = LinePieces::default();
    for (s, pts) in items.drain(..) {
        out.lines.starts.push(out.lines.xy.len() as u32);
        out.lines
            .xy
            .extend(pts.iter().map(|p| [p[0] as f32, p[1] as f32]));
        out.source.push(s);
    }
    out
}

/// Keeps the parts of each line that lie inside `shapes`, a line that leaves
/// and comes back giving several. Lines along the outline count as inside. A
/// line wholly outside is dropped. `source` is the input line's index.
///
/// Each line is clipped in a call of its own, so a very long list of lines
/// against a very detailed mask is slow.
pub fn clip_lines(lines: &LineSet, shapes: &ShapeSet) -> LinePieces {
    let mask = melt(shapes);
    let mut items = Vec::new();
    if mask.is_empty() {
        return LinePieces::default();
    }
    let rule = ClipRule {
        invert: false,
        boundary_included: true,
    };
    for j in 0..lines.len() {
        let line = lines.line(j);
        if line.len() < 2 || line.iter().any(|p| !usable(p)) {
            continue;
        }
        let path = widen(line);
        for piece in path.clip_by(&mask, FillRule::NonZero, rule) {
            if piece.len() >= 2 {
                items.push((j as u32, piece));
            }
        }
    }
    finish_lines(items)
}

/// Parallel lines filling each shape, clipped to it, with `source` the shape.
///
/// `angle` is in degrees: 0 runs right, 90 up the page (y runs down). Lines lie
/// on multiples of `spacing` measured from the origin, so neighbouring shapes
/// hatched at one angle line up. Each line runs in the direction of `angle`,
/// and lines come in order across the page (the side the angle turns towards
/// first), a line broken by a hole or notch in order along it. A `spacing` that
/// isn't positive and finite, or an `angle` that isn't finite, gives nothing;
/// so does a shape that would need more than 100,000 lines.
pub fn hatch(shapes: &ShapeSet, spacing: f32, angle: f32) -> LinePieces {
    let (spacing, angle) = (f64::from(spacing), f64::from(angle));
    if !(spacing > 0.0 && spacing.is_finite() && angle.is_finite()) {
        return LinePieces::default();
    }
    let a = angle.to_radians();
    let dir = [a.cos(), -a.sin()];
    let norm = [a.sin(), a.cos()];
    let rule = ClipRule {
        invert: false,
        boundary_included: true,
    };
    let mut items: Vec<(u32, Vec<Pt>)> = Vec::new();
    for i in 0..shapes.len() {
        let Some(contours) = read_shape(shapes, i) else {
            continue;
        };
        let Some(b) = extent(contours.iter().flatten().copied()) else {
            continue;
        };
        let corners = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]];
        let across = corners.map(|p| p[0] * norm[0] + p[1] * norm[1]);
        let lo = across.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = across.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (k0, k1) = ((lo / spacing).ceil(), (hi / spacing).floor());
        if k1 < k0 || k1 - k0 >= 100_000.0 {
            continue;
        }
        let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let along_mid = mid[0] * dir[0] + mid[1] * dir[1];
        let reach = diag(b) + 1.0;
        let mut strings: Vec<Vec<Pt>> = Vec::new();
        let mut k = k0;
        while k <= k1 {
            let c = [
                norm[0] * k * spacing + dir[0] * along_mid,
                norm[1] * k * spacing + dir[1] * along_mid,
            ];
            strings.push(vec![
                [c[0] - dir[0] * reach, c[1] - dir[1] * reach],
                [c[0] + dir[0] * reach, c[1] + dir[1] * reach],
            ]);
            k += 1.0;
        }
        let region = resolve(&contours);
        let clip = flat(&region);
        let mut pieces: Vec<(f64, f64, Vec<Pt>)> = Vec::new();
        for mut p in strings.clip_by(&clip, FillRule::NonZero, rule) {
            if p.len() < 2 {
                continue;
            }
            let (f, l) = (p[0], p[p.len() - 1]);
            if f[0] * dir[0] + f[1] * dir[1] > l[0] * dir[0] + l[1] * dir[1] {
                p.reverse();
            }
            let m = p[0];
            let which = ((m[0] * norm[0] + m[1] * norm[1]) / spacing).round();
            pieces.push((which, m[0] * dir[0] + m[1] * dir[1], p));
        }
        pieces.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)));
        items.extend(pieces.into_iter().map(|(_, _, p)| (i as u32, p)));
    }
    finish_lines(items)
}
