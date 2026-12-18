use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke,
    StrokeDash, Transform,
};

use std::sync::Arc;

use rayon::prelude::*;

use crate::sprite::{builtin_coverage, Mips};
use crate::types::{Cap, Geometry, Join, LineSet, ShapeSet, StrokeStyle};
use crate::{Builtin, Palette, Sprite};

/// Where and how big to draw.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Canvas {
    /// Size in pixels.
    pub width: u32,
    pub height: u32,
    /// Pixels per page unit.
    pub scale: f32,
    /// Straight RGB for a point or line with no colour of its own.
    pub colour: [f32; 3],
    /// Page units, for a line with no width of its own.
    pub line_width: f32,
    /// The layer's own sprites, in set order: point `sprite` 4 is the first.
    pub sprites: Vec<Arc<Sprite>>,
    /// Colours a point's `value` when it has no `colour`.
    pub palette: Option<Palette>,
    /// 1 draws every point. n > 1 draws points 0, n, 2n and so on of each set,
    /// with opacity lifted by `min(n, 8)` (capped at 1) to keep the haze.
    pub stride: u32,
}

impl Canvas {
    /// A canvas of `width` by `height` px at one px per page unit, black, 1 wide,
    /// with no sprites, no palette and stride 1.
    pub fn new(width: u32, height: u32) -> Self {
        Canvas {
            width,
            height,
            scale: 1.0,
            colour: [0.0; 3],
            line_width: 1.0,
            sprites: Vec::new(),
            palette: None,
            stride: 1,
        }
    }
}

/// A "zero-length" dash segment in px, which `tiny-skia` would otherwise drop
/// along with its round cap.
const MIN_DASH_PX: f32 = 0.001;

/// Draws the shapes, then the lines, then the points, each set in its order,
/// onto a transparent canvas. Returns straight-alpha RGBA8, `width * height * 4` bytes.
///
/// A column shorter than its set reads as absent at the missing rows, so a
/// malformed set draws what it can; call `validate` first to refuse one.
pub fn draw(geometry: &Geometry, canvas: &Canvas) -> Vec<u8> {
    let (w, h) = (canvas.width as usize, canvas.height as usize);
    let Some(mut pixmap) =
        Pixmap::new(canvas.width.max(1), canvas.height.max(1)).filter(|_| w > 0 && h > 0)
    else {
        return vec![0; w * h * 4];
    };
    for (_, shapes) in &geometry.shapes {
        draw_shapes(&mut pixmap, shapes, canvas);
    }
    for (_, lines) in &geometry.lines {
        stroke_lines(&mut pixmap, lines, canvas);
    }
    // f32 premultiplied from here: a haze is thousands of stamps at opacities
    // near 0.01, which u8 rounding would lose.
    let mut buf: Vec<f32> = pixmap
        .data()
        .iter()
        .map(|&b| f32::from(b) / 255.0)
        .collect();
    stamp_points(&mut buf, w, h, geometry, canvas);
    to_straight(&buf)
}

/// The `tiny-skia` stroke for a style at `width` px; `s` is px per page unit.
fn build_stroke(style: Option<&StrokeStyle>, width: f32, s: f32) -> Stroke {
    let mut stroke = Stroke {
        width,
        ..Stroke::default()
    };
    if let Some(st) = style {
        stroke.line_cap = match st.cap {
            Cap::Butt => LineCap::Butt,
            Cap::Round => LineCap::Round,
            Cap::Square => LineCap::Square,
        };
        stroke.line_join = match st.join {
            Join::Miter => LineJoin::Miter,
            Join::Round => LineJoin::Round,
            Join::Bevel => LineJoin::Bevel,
        };
        if let Some(d) = &st.dash {
            let mut d: Vec<f32> = d.iter().map(|&x| (x * s).max(0.0)).collect();
            if d.len() % 2 == 1 {
                let again = d.clone();
                d.extend(again);
            }
            for (k, x) in d.iter_mut().enumerate() {
                if k % 2 == 0 && *x == 0.0 {
                    *x = MIN_DASH_PX;
                }
            }
            stroke.dash = StrokeDash::new(d, st.offset * s);
        }
    }
    stroke
}

fn paint_of(colour: [f32; 3], opacity: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(
        Color::from_rgba(
            colour[0].clamp(0.0, 1.0),
            colour[1].clamp(0.0, 1.0),
            colour[2].clamp(0.0, 1.0),
            opacity.clamp(0.0, 1.0),
        )
        .unwrap_or(Color::BLACK),
    );
    paint.anti_alias = true;
    paint
}

/// Fill (even-odd, so a second contour is a hole), then outline, shape by shape.
///
/// `opacity` applies to the two together. A shape with an outline and an opacity
/// below 1 is drawn on a layer bounded to itself and laid on the page at that
/// opacity, so the half of the outline over the fill doesn't show darker; any
/// other shape is drawn straight onto the page.
fn draw_shapes(pixmap: &mut Pixmap, set: &ShapeSet, canvas: &Canvas) {
    let s = canvas.scale;
    for i in 0..set.len() {
        let finite = |p: &[f32; 2]| p[0].is_finite() && p[1].is_finite();
        let contours: Vec<&[[f32; 2]]> = set
            .contours_of(i)
            .filter(|c| c.len() >= 2 && c.iter().all(finite))
            .collect();
        if contours.is_empty() {
            continue;
        }
        let fill_colour = col(&set.fill, i).unwrap_or(canvas.colour);
        let fill_opacity = col(&set.fill_opacity, i).unwrap_or(1.0).clamp(0.0, 1.0);
        let opacity = col(&set.opacity, i).unwrap_or(1.0).clamp(0.0, 1.0);
        let style = set
            .stroke
            .as_ref()
            .and_then(|c| c.get(i))
            .and_then(|&k| usize::try_from(k).ok())
            .and_then(|k| set.strokes.get(k));
        let width = style.and_then(|st| st.width).unwrap_or(canvas.line_width) * s;
        let outlined = style.is_some() && width > 0.0;
        let filled = fill_opacity > 0.0 && contours.iter().any(|c| c.len() >= 3);
        if opacity <= 0.0 || !(outlined || filled) {
            continue;
        }

        let grouped = outlined && opacity < 1.0;
        // The shape's own box, in px, grown for the stroke (miter and caps).
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in contours.iter().flat_map(|c| c.iter()) {
            x0 = x0.min(p[0] * s);
            y0 = y0.min(p[1] * s);
            x1 = x1.max(p[0] * s);
            y1 = y1.max(p[1] * s);
        }
        let pad = if outlined { width * 2.0 + 2.0 } else { 2.0 };
        let bx0 = ((x0 - pad).floor().max(0.0)) as i64;
        let by0 = ((y0 - pad).floor().max(0.0)) as i64;
        let bx1 = ((x1 + pad).ceil().min(pixmap.width() as f32)) as i64;
        let by1 = ((y1 + pad).ceil().min(pixmap.height() as f32)) as i64;
        if bx0 >= bx1 || by0 >= by1 {
            continue;
        }
        // Each contour is its own path for the outline (dashes start at its
        // first corner); together they are the fill's.
        let mut paths = Vec::with_capacity(contours.len());
        let mut all = PathBuilder::new();
        for c in &contours {
            let mut pb = PathBuilder::new();
            pb.move_to(c[0][0] * s, c[0][1] * s);
            all.move_to(c[0][0] * s, c[0][1] * s);
            for v in &c[1..] {
                pb.line_to(v[0] * s, v[1] * s);
                all.line_to(v[0] * s, v[1] * s);
            }
            pb.close();
            all.close();
            paths.extend(pb.finish());
        }
        let fill_path = all.finish();

        let mut layer = None;
        let mut shift = Transform::identity();
        if grouped {
            layer = Pixmap::new((bx1 - bx0) as u32, (by1 - by0) as u32);
            if layer.is_none() {
                continue;
            }
            shift = Transform::from_translate(-bx0 as f32, -by0 as f32);
        }
        let target = layer.as_mut().unwrap_or(&mut *pixmap);
        // Ungrouped, opacity is the alpha; grouped, the layer carries it.
        let alpha = if grouped { 1.0 } else { opacity };
        if filled {
            if let Some(path) = &fill_path {
                let paint = paint_of(fill_colour, fill_opacity * alpha);
                target.fill_path(path, &paint, FillRule::EvenOdd, shift, None);
            }
        }
        if outlined {
            let colour = col(&set.stroke_colour, i).unwrap_or(canvas.colour);
            let paint = paint_of(colour, alpha);
            let stroke = build_stroke(style, width, s);
            for path in &paths {
                target.stroke_path(path, &paint, &stroke, shift, None);
            }
        }
        if let Some(layer) = layer {
            let lp = PixmapPaint {
                opacity,
                ..PixmapPaint::default()
            };
            pixmap.draw_pixmap(
                bx0 as i32,
                by0 as i32,
                layer.as_ref(),
                &lp,
                Transform::identity(),
                None,
            );
        }
    }
}

fn stroke_lines(pixmap: &mut Pixmap, set: &LineSet, canvas: &Canvas) {
    let s = canvas.scale;
    for i in 0..set.len() {
        let verts = set.line(i);
        if verts.len() < 2 {
            continue;
        }
        let style = set
            .stroke
            .as_ref()
            .and_then(|c| c.get(i))
            .and_then(|&k| usize::try_from(k).ok())
            .and_then(|k| set.strokes.get(k));
        let width = set
            .width
            .as_ref()
            .and_then(|c| c.get(i).copied())
            .or(style.and_then(|st| st.width))
            .unwrap_or(canvas.line_width)
            * s;
        let colour = set
            .colour
            .as_ref()
            .and_then(|c| c.get(i).copied())
            .unwrap_or(canvas.colour);
        let opacity = set
            .opacity
            .as_ref()
            .and_then(|c| c.get(i).copied())
            .unwrap_or(1.0);

        let mut pb = PathBuilder::new();
        pb.move_to(verts[0][0] * s, verts[0][1] * s);
        for v in &verts[1..] {
            pb.line_to(v[0] * s, v[1] * s);
        }
        let Some(path) = pb.finish() else { continue };

        let stroke = build_stroke(style, width, s);

        let paint = paint_of(colour, opacity);
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

/// Rows per band. A pixel's blends all happen in one band, in point order.
const BAND_ROWS: usize = 64;

/// The most a stride lifts a point's opacity by.
const STRIDE_LIFT_CAP: u32 = 8;

#[derive(Clone, Copy)]
enum Kind {
    Builtin(Builtin),
    User(usize),
}

/// One point, resolved: where, how, in what colour. Pixel range is inclusive.
struct Stamp {
    cx: f32,
    cy: f32,
    /// Half the stamp's longer side, px.
    r: f32,
    /// Half extents of a user sprite along its own axes, px.
    hw: f32,
    hh: f32,
    cos: f32,
    sin: f32,
    rgb: [f32; 3],
    /// A user sprite is multiplied by `rgb` only when the point has a colour.
    tint: bool,
    opacity: f32,
    kind: Kind,
    x0: i64,
    x1: i64,
    y0: i64,
    y1: i64,
}

fn col<T: Copy>(c: &Option<Vec<T>>, i: usize) -> Option<T> {
    c.as_ref().and_then(|c| c.get(i).copied())
}

fn resolve_stamps(geometry: &Geometry, canvas: &Canvas, w: usize, h: usize) -> Vec<Stamp> {
    let s = canvas.scale;
    let stride = canvas.stride.max(1) as usize;
    let lift = canvas.stride.clamp(1, STRIDE_LIFT_CAP) as f32;
    let mut out = Vec::new();
    for (_, set) in &geometry.points {
        for i in (0..set.xy.len()).step_by(stride) {
            let p = set.xy[i];
            let size = col(&set.size, i).unwrap_or(1.0);
            let mut opacity = col(&set.opacity, i).unwrap_or(1.0).clamp(0.0, 1.0);
            if stride > 1 {
                opacity = (opacity * lift).min(1.0);
            }
            let own = col(&set.colour, i);
            let value = col(&set.value, i);
            let (colour, tint) = match (own, value, &canvas.palette) {
                (Some(c), _, _) => (c, true),
                (None, Some(v), Some(pal)) => (pal.at(v), true),
                _ => (canvas.colour, false),
            };
            let r = size * s * 0.5;
            if r.is_nan() || r <= 0.0 || opacity <= 0.0 || !p[0].is_finite() || !p[1].is_finite() {
                continue;
            }
            let angle = col(&set.angle, i).unwrap_or(0.0);
            let angle = if angle.is_finite() { angle } else { 0.0 };
            let (sin, cos) = angle.sin_cos();
            let (cx, cy) = (p[0] * s, p[1] * s);
            let idx = col(&set.sprite, i).unwrap_or(0);
            let kind = Builtin::from_index(idx).map_or_else(
                || {
                    let k = (idx - Builtin::COUNT) as usize;
                    match canvas.sprites.get(k) {
                        Some(sp) if sp.is_drawable() => Kind::User(k),
                        _ => Kind::Builtin(Builtin::Dot),
                    }
                },
                Kind::Builtin,
            );
            let (mut hw, mut hh) = (r, r);
            // Half extent of the pixels the stamp can touch.
            let (ex, ey);
            match kind {
                Kind::User(k) => {
                    let sp = &canvas.sprites[k];
                    let long = sp.width.max(sp.height) as f32;
                    hw = r * sp.width as f32 / long;
                    hh = r * sp.height as f32 / long;
                    ex = cos.abs() * hw + sin.abs() * hh + 1.0;
                    ey = sin.abs() * hw + cos.abs() * hh + 1.0;
                }
                Kind::Builtin(Builtin::Streak) => {
                    ex = cos.abs() * r + sin.abs() * r * 0.25 + 0.5;
                    ey = sin.abs() * r + cos.abs() * r * 0.25 + 0.5;
                }
                Kind::Builtin(_) => {
                    ex = r + 0.5;
                    ey = r + 0.5;
                }
            }
            let x0 = ((cx - ex).floor() as i64).max(0);
            let x1 = ((cx + ex).ceil() as i64).min(w as i64 - 1);
            let y0 = ((cy - ey).floor() as i64).max(0);
            let y1 = ((cy + ey).ceil() as i64).min(h as i64 - 1);
            if x0 > x1 || y0 > y1 {
                continue;
            }
            out.push(Stamp {
                cx,
                cy,
                r,
                hw,
                hh,
                cos,
                sin,
                rgb: [
                    colour[0].clamp(0.0, 1.0),
                    colour[1].clamp(0.0, 1.0),
                    colour[2].clamp(0.0, 1.0),
                ],
                tint,
                opacity,
                kind,
                x0,
                x1,
                y0,
                y1,
            });
        }
    }
    out
}

/// The stamp's premultiplied source at pixel `(x, y)`, or `None` for nothing.
fn source(st: &Stamp, x: i64, y: i64, canvas: &Canvas, mips: &[Mips]) -> Option<[f32; 4]> {
    let dx = x as f32 + 0.5 - st.cx;
    let dy = y as f32 + 0.5 - st.cy;
    match st.kind {
        Kind::Builtin(b) => {
            let a = builtin_coverage(b, st.r, st.cos, st.sin, dx, dy) * st.opacity;
            if a <= 0.0 {
                return None;
            }
            Some([st.rgb[0] * a, st.rgb[1] * a, st.rgb[2] * a, a])
        }
        Kind::User(k) => {
            let m = &mips[k];
            let sp = &canvas.sprites[k];
            let long = sp.width.max(sp.height) as f32;
            // Nearest mip level to the stamp's size.
            let lvl =
                ((long / (2.0 * st.r)).max(1.0).log2().round() as usize).min(m.levels.len() - 1);
            // Into the sprite's own axes, undoing the clockwise turn.
            let u = st.cos * dx + st.sin * dy;
            let v = -st.sin * dx + st.cos * dy;
            let t = m.sample(lvl, u / (2.0 * st.hw) + 0.5, v / (2.0 * st.hh) + 0.5);
            let o = st.opacity;
            let (mr, mg, mb) = if st.tint {
                (st.rgb[0], st.rgb[1], st.rgb[2])
            } else {
                (1.0, 1.0, 1.0)
            };
            let a = t[3] * o;
            if a <= 0.0 {
                return None;
            }
            Some([t[0] * mr * o, t[1] * mg * o, t[2] * mb * o, a])
        }
    }
}

/// Blends `stamps` (in order) onto `rows`, the buffer rows `y_lo..y_hi`.
fn blend_band<'a>(
    rows: &mut [f32],
    w: usize,
    y_lo: usize,
    y_hi: usize,
    order: impl Iterator<Item = &'a Stamp>,
    canvas: &Canvas,
    mips: &[Mips],
) {
    for st in order {
        let ya = st.y0.max(y_lo as i64);
        let yb = st.y1.min(y_hi as i64 - 1);
        for y in ya..=yb {
            for x in st.x0..=st.x1 {
                let Some(src) = source(st, x, y, canvas, mips) else {
                    continue;
                };
                let px = &mut rows[((y as usize - y_lo) * w + x as usize) * 4..][..4];
                let keep = 1.0 - src[3];
                px[0] = src[0] + px[0] * keep;
                px[1] = src[1] + px[1] * keep;
                px[2] = src[2] + px[2] * keep;
                px[3] = src[3] + px[3] * keep;
            }
        }
    }
}

/// Stamps every point of every set, in order, onto `buf`. Rows go in bands on
/// rayon; each band takes its stamps in point order, so the bytes are the same
/// at any thread count.
fn stamp_points(buf: &mut [f32], w: usize, h: usize, geometry: &Geometry, canvas: &Canvas) {
    let stamps = resolve_stamps(geometry, canvas, w, h);
    if stamps.is_empty() {
        return;
    }
    let mips: Vec<Mips> = canvas.sprites.iter().map(|s| Mips::build(s)).collect();
    let bands = h.div_ceil(BAND_ROWS);
    // A stable bin: indexes ascend within each band.
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); bands];
    for (i, st) in stamps.iter().enumerate() {
        let (a, b) = (st.y0 as usize / BAND_ROWS, st.y1 as usize / BAND_ROWS);
        for bin in &mut bins[a..=b] {
            bin.push(i as u32);
        }
    }
    buf.par_chunks_mut(BAND_ROWS * w * 4)
        .zip(bins.par_iter())
        .enumerate()
        .for_each(|(b, (rows, bin))| {
            let y_lo = b * BAND_ROWS;
            let y_hi = (y_lo + BAND_ROWS).min(h);
            blend_band(
                rows,
                w,
                y_lo,
                y_hi,
                bin.iter().map(|&i| &stamps[i as usize]),
                canvas,
                &mips,
            );
        });
}

/// The same blends on one thread over the whole buffer: the reference the
/// banded path must equal.
#[cfg(test)]
fn stamp_points_serial(buf: &mut [f32], w: usize, h: usize, geometry: &Geometry, canvas: &Canvas) {
    let stamps = resolve_stamps(geometry, canvas, w, h);
    let mips: Vec<Mips> = canvas.sprites.iter().map(|s| Mips::build(s)).collect();
    blend_band(buf, w, 0, h, stamps.iter(), canvas, &mips);
}

fn to_straight(buf: &[f32]) -> Vec<u8> {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut out = Vec::with_capacity(buf.len());
    let (chunks, _) = buf.as_chunks::<4>();
    for px in chunks {
        let a = px[3];
        if a <= 0.0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            out.extend_from_slice(&[q(px[0] / a), q(px[1] / a), q(px[2] / a), q(a)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PointSet, Sprite};

    #[test]
    fn banded_path_equals_the_serial_reference() {
        let (w, h) = (200usize, 300usize);
        let mut s = 7u32;
        let mut r = move || {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 8) as f32 / (1u32 << 24) as f32
        };
        let n = 5000;
        let set = PointSet {
            size: Some((0..n).map(|_| 3.0 + r() * 40.0).collect()),
            angle: Some((0..n).map(|_| r() * 6.0).collect()),
            opacity: Some((0..n).map(|_| 0.1 + r() * 0.5).collect()),
            sprite: Some((0..n).map(|_| (r() * 5.0) as u32).collect()),
            ..PointSet::new((0..n).map(|_| [r() * 200.0, r() * 300.0]).collect())
        };
        let g = Geometry {
            shapes: vec![],
            points: vec![("p".into(), set)],
            lines: vec![],
        };
        let mut c = Canvas::new(w as u32, h as u32);
        c.sprites = vec![Arc::new(
            Sprite::new(
                2,
                2,
                vec![255, 0, 0, 255, 0, 255, 0, 90, 0, 0, 255, 255, 9, 9, 9, 255],
            )
            .unwrap(),
        )];
        let mut a = vec![0.0f32; w * h * 4];
        let mut b = vec![0.0f32; w * h * 4];
        stamp_points(&mut a, w, h, &g, &c);
        stamp_points_serial(&mut b, w, h, &g, &c);
        assert_eq!(a, b);
    }
}
