use tiny_skia::{
    Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform,
};

use crate::types::{Cap, Geometry, Join, LineSet, PointSet};

/// Where and how big to draw.
#[derive(Clone, Debug, PartialEq)]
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
}

impl Canvas {
    /// A canvas of `width` by `height` px at one px per page unit, black, 1 wide.
    pub fn new(width: u32, height: u32) -> Self {
        Canvas {
            width,
            height,
            scale: 1.0,
            colour: [0.0; 3],
            line_width: 1.0,
        }
    }
}

/// A "zero-length" dash segment in px, which `tiny-skia` would otherwise drop
/// along with its round cap.
const MIN_DASH_PX: f32 = 0.001;

/// Draws the lines, then the points, each set in its order, onto a transparent
/// canvas. Returns straight-alpha RGBA8, `width * height * 4` bytes.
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
    for (_, points) in &geometry.points {
        stamp_points(&mut buf, w, h, points, canvas);
    }
    to_straight(&buf)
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
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn stamp_points(buf: &mut [f32], w: usize, h: usize, set: &PointSet, canvas: &Canvas) {
    let s = canvas.scale;
    for (i, p) in set.xy.iter().enumerate() {
        let size = set
            .size
            .as_ref()
            .and_then(|c| c.get(i).copied())
            .unwrap_or(1.0);
        let opacity = set
            .opacity
            .as_ref()
            .and_then(|c| c.get(i).copied())
            .unwrap_or(1.0);
        let colour = set
            .colour
            .as_ref()
            .and_then(|c| c.get(i).copied())
            .unwrap_or(canvas.colour);
        let r = size * s * 0.5;
        let opacity = opacity.clamp(0.0, 1.0);
        if r.is_nan() || r <= 0.0 || opacity <= 0.0 || !p[0].is_finite() || !p[1].is_finite() {
            continue;
        }
        let (cx, cy) = (p[0] * s, p[1] * s);
        // Pixels whose centre lies within r + 0.5 of the point.
        let x0 = ((cx - r - 0.5).floor() as i64).max(0);
        let x1 = ((cx + r + 0.5).ceil() as i64).min(w as i64 - 1);
        let y0 = ((cy - r - 0.5).floor() as i64).max(0);
        let y1 = ((cy + r + 0.5).ceil() as i64).min(h as i64 - 1);
        let rgb = [
            colour[0].clamp(0.0, 1.0),
            colour[1].clamp(0.0, 1.0),
            colour[2].clamp(0.0, 1.0),
        ];
        for y in y0..=y1 {
            let dy = y as f32 + 0.5 - cy;
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let d = (dx * dx + dy * dy).sqrt();
                let a = (r + 0.5 - d).clamp(0.0, 1.0) * opacity;
                if a <= 0.0 {
                    continue;
                }
                let px = &mut buf[(y as usize * w + x as usize) * 4..][..4];
                let keep = 1.0 - a;
                px[0] = rgb[0] * a + px[0] * keep;
                px[1] = rgb[1] * a + px[1] * keep;
                px[2] = rgb[2] * a + px[2] * keep;
                px[3] = a + px[3] * keep;
            }
        }
    }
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
