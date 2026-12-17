//! Sprites, palettes and the built-in marks. Everything here is plain `f32`
//! arithmetic in a fixed order, so the bytes are the same on every machine.

use std::fmt;

/// The four marks every layer has, drawn analytically. A point's `sprite`
/// column holds the discriminant; indexes from 4 are the canvas's own sprites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Builtin {
    Dot = 0,
    Streak = 1,
    Ring = 2,
    Puff = 3,
}

impl Builtin {
    /// How many built-ins there are; a user sprite's index starts here.
    pub const COUNT: u32 = 4;

    pub fn from_index(i: u32) -> Option<Builtin> {
        match i {
            0 => Some(Builtin::Dot),
            1 => Some(Builtin::Streak),
            2 => Some(Builtin::Ring),
            3 => Some(Builtin::Puff),
            _ => None,
        }
    }
}

/// A picture to stamp: straight RGBA8, the same convention as `draw`'s output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpriteError {
    /// `rgba` isn't `width * height * 4` bytes.
    Length { expected: usize, found: usize },
}

impl fmt::Display for SpriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpriteError::Length { expected, found } => {
                write!(f, "sprite has {found} bytes, expected {expected}")
            }
        }
    }
}

impl std::error::Error for SpriteError {}

impl Sprite {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Sprite, SpriteError> {
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(SpriteError::Length {
                expected,
                found: rgba.len(),
            });
        }
        Ok(Sprite {
            width,
            height,
            rgba,
        })
    }

    pub(crate) fn is_drawable(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.rgba.len() == self.width as usize * self.height as usize * 4
    }
}

/// Colour stops by position, sorted. `value` 0 to 1 picks a colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette(Vec<(f32, [f32; 3])>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteError {
    Empty,
}

impl fmt::Display for PaletteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a palette needs at least one stop")
    }
}

impl std::error::Error for PaletteError {}

impl Palette {
    /// Stops of (position, straight RGB), sorted by position here (stable, so
    /// equal positions keep their order). An empty list is an error.
    pub fn new(mut stops: Vec<(f32, [f32; 3])>) -> Result<Palette, PaletteError> {
        if stops.is_empty() {
            return Err(PaletteError::Empty);
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(Palette(stops))
    }

    pub fn stops(&self) -> &[(f32, [f32; 3])] {
        &self.0
    }

    /// The colour at `t`: linear in straight RGB between stops, the end stop's
    /// colour past either end. A NaN reads as 0.
    pub fn at(&self, t: f32) -> [f32; 3] {
        let s = &self.0;
        let t = if t.is_nan() { 0.0 } else { t };
        if t <= s[0].0 {
            return s[0].1;
        }
        let last = s[s.len() - 1];
        if t >= last.0 {
            return last.1;
        }
        // First stop strictly after t; the one before it is at or below t.
        let hi = s.partition_point(|&(p, _)| p <= t);
        let (p0, c0) = s[hi - 1];
        let (p1, c1) = s[hi];
        let k = (t - p0) / (p1 - p0);
        [
            c0[0] + (c1[0] - c0[0]) * k,
            c0[1] + (c1[1] - c0[1]) * k,
            c0[2] + (c1[2] - c0[2]) * k,
        ]
    }
}

/// Coverage 0 to 1 of a built-in at a pixel centre offset `(dx, dy)` from the
/// point, for a mark of diameter `2 * r` px turned by `(cos, sin)`.
pub(crate) fn builtin_coverage(kind: Builtin, r: f32, cos: f32, sin: f32, dx: f32, dy: f32) -> f32 {
    match kind {
        Builtin::Dot => {
            let d = (dx * dx + dy * dy).sqrt();
            (r + 0.5 - d).clamp(0.0, 1.0)
        }
        Builtin::Ring => {
            let d = (dx * dx + dy * dy).sqrt();
            let outer = (r + 0.5 - d).clamp(0.0, 1.0);
            let inner = (0.8 * r + 0.5 - d).clamp(0.0, 1.0);
            outer * (1.0 - inner)
        }
        Builtin::Streak => {
            // An ellipse 4:1 whose long axis is `size` long, along the angle.
            let u = cos * dx + sin * dy;
            let v = -sin * dx + cos * dy;
            let (a, b) = (r, r * 0.25);
            let e = ((u / a) * (u / a) + (v / b) * (v / b)).sqrt();
            ((1.0 - e) * b + 0.5).clamp(0.0, 1.0)
        }
        Builtin::Puff => {
            let d = (dx * dx + dy * dy).sqrt();
            if d >= r {
                return 0.0;
            }
            // A gaussian that is exactly 0 at the edge and 1 at the centre.
            let k = 256.0f32.ln();
            let q = d / r;
            let g = (-k * q * q).exp();
            let edge = (-k).exp();
            ((g - edge) / (1.0 - edge)).clamp(0.0, 1.0)
        }
    }
}

/// One level of a mip chain: premultiplied f32 RGBA.
pub(crate) struct Level {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
}

/// A sprite's box-filtered mip chain, level 0 first. Empty for an undrawable
/// sprite.
pub(crate) struct Mips {
    pub levels: Vec<Level>,
}

impl Mips {
    pub fn build(s: &Sprite) -> Mips {
        if !s.is_drawable() {
            return Mips { levels: Vec::new() };
        }
        let (w, h) = (s.width as usize, s.height as usize);
        let mut data = Vec::with_capacity(w * h * 4);
        for px in s.rgba.as_chunks::<4>().0 {
            let a = f32::from(px[3]) / 255.0;
            data.push(f32::from(px[0]) / 255.0 * a);
            data.push(f32::from(px[1]) / 255.0 * a);
            data.push(f32::from(px[2]) / 255.0 * a);
            data.push(a);
        }
        let mut levels = vec![Level { w, h, data }];
        loop {
            let prev = levels.last().unwrap();
            if prev.w == 1 && prev.h == 1 {
                break;
            }
            let (nw, nh) = (prev.w.div_ceil(2), prev.h.div_ceil(2));
            let mut out = vec![0.0f32; nw * nh * 4];
            for y in 0..nh {
                for x in 0..nw {
                    let mut acc = [0.0f32; 4];
                    let mut n = 0.0f32;
                    for sy in 0..2 {
                        for sx in 0..2 {
                            let (px, py) = (x * 2 + sx, y * 2 + sy);
                            if px < prev.w && py < prev.h {
                                let p = &prev.data[(py * prev.w + px) * 4..][..4];
                                for c in 0..4 {
                                    acc[c] += p[c];
                                }
                                n += 1.0;
                            }
                        }
                    }
                    for c in 0..4 {
                        out[(y * nw + x) * 4 + c] = acc[c] / n;
                    }
                }
            }
            levels.push(Level {
                w: nw,
                h: nh,
                data: out,
            });
        }
        Mips { levels }
    }

    /// Premultiplied RGBA at `(u, v)` in 0 to 1 across the sprite, bilinear on
    /// level `lvl`; outside the sprite is transparent.
    pub fn sample(&self, lvl: usize, u: f32, v: f32) -> [f32; 4] {
        let l = &self.levels[lvl];
        let fx = u * l.w as f32 - 0.5;
        let fy = v * l.h as f32 - 0.5;
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let fetch = |x: i64, y: i64| -> [f32; 4] {
            if x < 0 || y < 0 || x >= l.w as i64 || y >= l.h as i64 {
                return [0.0; 4];
            }
            let p = &l.data[(y as usize * l.w + x as usize) * 4..][..4];
            [p[0], p[1], p[2], p[3]]
        };
        let (a, b) = (fetch(x0, y0), fetch(x0 + 1, y0));
        let (c, d) = (fetch(x0, y0 + 1), fetch(x0 + 1, y0 + 1));
        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let top = a[i] + (b[i] - a[i]) * tx;
            let bot = c[i] + (d[i] - c[i]) * tx;
            out[i] = top + (bot - top) * ty;
        }
        out
    }
}
