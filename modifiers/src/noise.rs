//! Seeded Perlin noise in 1D, 2D and 3D: Map & Territory's, as one source.
//!
//! ```
//! use preset_modifiers::noise::Perlin;
//!
//! let noise = Perlin::new("forest");
//! let v = noise.noise_3d(0.3, 1.7, -2.4); // in -1..=1
//! let t = noise.normalized_3d(0.3, 1.7, -2.4); // the same, mapped to 0..=1
//! assert_eq!(t, (v + 1.0) / 2.0);
//! // A number seed is its decimal text.
//! assert_eq!(Perlin::from_u32(42).table(), Perlin::new("42").table());
//! ```
//!
//! # The formula
//!
//! Ken Perlin, "Improving Noise", ACM Transactions on Graphics 21(3), SIGGRAPH
//! 2002 (<https://cs.nyu.edu/~perlin/paper445.pdf>). From it: the fade
//! `6t⁵ − 15t⁴ + 10t³`, and in 3D the twelve cube-edge gradients chosen by the
//! permutation modulo 12. (Perlin's reference code pads them to sixteen; this
//! takes the paper's modulo 12, so it does not give the reference code's values.)
//!
//! Not from the paper: the permutation is shuffled from the seed (the paper's
//! is one fixed table), and the paper is 3D only, so the 2D form (eight
//! gradients: the axes and the unit diagonals) and the 1D form (gradients ±1)
//! are Map & Territory's own.
//!
//! # Seeds
//!
//! A seed is text. It is hashed over its UTF-16 units (FNV-1a, 32 bit), spread
//! to four words with splitmix32, and the sfc32 generator they start shuffles
//! the table. A whole-number seed is its decimal text: [`Perlin::from_u32`].
//!
//! # Same bits everywhere
//!
//! Only `+`, `-`, `*`, `floor` and `clamp` on `f64`, so native and wasm32 give
//! the same bits, and so does the TypeScript these were ported from. Coordinates
//! are meant to be finite and below 2⁶³ in magnitude.

/// Seeded Perlin noise; the same seed text always builds the same permutation.
#[derive(Debug, Clone)]
pub struct Perlin {
    perm: [u8; 512],
}

const GRAD2: [(f64, f64); 8] = [
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (
        std::f64::consts::FRAC_1_SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ),
    (
        -std::f64::consts::FRAC_1_SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ),
    (
        std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::FRAC_1_SQRT_2,
    ),
    (
        -std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::FRAC_1_SQRT_2,
    ),
];

const GRAD3: [(f64, f64, f64); 12] = [
    (1.0, 1.0, 0.0),
    (-1.0, 1.0, 0.0),
    (1.0, -1.0, 0.0),
    (-1.0, -1.0, 0.0),
    (1.0, 0.0, 1.0),
    (-1.0, 0.0, 1.0),
    (1.0, 0.0, -1.0),
    (-1.0, 0.0, -1.0),
    (0.0, 1.0, 1.0),
    (0.0, -1.0, 1.0),
    (0.0, 1.0, -1.0),
    (0.0, -1.0, -1.0),
];

impl Perlin {
    /// The noise of a text seed.
    pub fn new(seed: &str) -> Self {
        let mut rng = Sfc32::seeded(seed);
        let mut p: Vec<u8> = (0..=255).collect();
        for i in (1..=255usize).rev() {
            let j = (rng.float() * (i + 1) as f64).floor() as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        perm[..256].copy_from_slice(&p);
        perm[256..].copy_from_slice(&p);
        Self { perm }
    }

    /// The noise of a whole-number seed: `new` of its decimal text, so `42` and
    /// `"42"` are one seed. It is what the TypeScript does with a number seed.
    pub fn from_u32(seed: u32) -> Self {
        Self::new(&seed.to_string())
    }

    /// The permutation table's first 256 entries.
    pub fn table(&self) -> &[u8] {
        &self.perm[..256]
    }

    /// In -1..=1.
    pub fn noise_1d(&self, x: f64) -> f64 {
        let fx = x.floor();
        let xi = (fx as i64 & 255) as usize;
        let xf = x - fx;
        let g = |i: usize| {
            if self.perm[i].is_multiple_of(2) {
                1.0
            } else {
                -1.0
            }
        };
        lerp(g(xi) * xf, g(xi + 1) * (xf - 1.0), fade(xf))
    }

    /// In -1..=1.
    pub fn noise_2d(&self, x: f64, y: f64) -> f64 {
        let (fx, fy) = (x.floor(), y.floor());
        let xi = (fx as i64 & 255) as usize;
        let yi = (fy as i64 & 255) as usize;
        let (xf, yf) = (x - fx, y - fy);
        let (u, v) = (fade(xf), fade(yf));
        let p = |i: usize| usize::from(self.perm[i]);
        let aa = p(xi) + yi;
        let ab = p(xi) + yi + 1;
        let ba = p(xi + 1) + yi;
        let bb = p(xi + 1) + yi + 1;
        let g = |i: usize| GRAD2[p(i) & 7];
        let dot = |g: (f64, f64), x: f64, y: f64| g.0 * x + g.1 * y;
        let n_aa = dot(g(aa), xf, yf);
        let n_ba = dot(g(ba), xf - 1.0, yf);
        let n_ab = dot(g(ab), xf, yf - 1.0);
        let n_bb = dot(g(bb), xf - 1.0, yf - 1.0);
        lerp(lerp(n_aa, n_ba, u), lerp(n_ab, n_bb, u), v)
    }

    /// In -1..=1.
    pub fn noise_3d(&self, x: f64, y: f64, z: f64) -> f64 {
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let xi = (fx as i64 & 255) as usize;
        let yi = (fy as i64 & 255) as usize;
        let zi = (fz as i64 & 255) as usize;
        let (xf, yf, zf) = (x - fx, y - fy, z - fz);
        let (u, v, w) = (fade(xf), fade(yf), fade(zf));
        let p = |i: usize| usize::from(self.perm[i]);
        let a = p(xi) + yi;
        let b = p(xi + 1) + yi;
        let aa = p(a) + zi;
        let ab = p(a + 1) + zi;
        let ba = p(b) + zi;
        let bb = p(b + 1) + zi;
        let dot = |i: usize, x: f64, y: f64, z: f64| {
            let g = GRAD3[p(i) % 12];
            g.0 * x + g.1 * y + g.2 * z
        };
        let n000 = dot(aa, xf, yf, zf);
        let n100 = dot(ba, xf - 1.0, yf, zf);
        let n010 = dot(ab, xf, yf - 1.0, zf);
        let n110 = dot(bb, xf - 1.0, yf - 1.0, zf);
        let n001 = dot(aa + 1, xf, yf, zf - 1.0);
        let n101 = dot(ba + 1, xf - 1.0, yf, zf - 1.0);
        let n011 = dot(ab + 1, xf, yf - 1.0, zf - 1.0);
        let n111 = dot(bb + 1, xf - 1.0, yf - 1.0, zf - 1.0);
        lerp(
            lerp(lerp(n000, n100, u), lerp(n010, n110, u), v),
            lerp(lerp(n001, n101, u), lerp(n011, n111, u), v),
            w,
        )
    }

    /// [`Self::noise_1d`] mapped to 0..=1.
    pub fn normalized_1d(&self, x: f64) -> f64 {
        normalize(self.noise_1d(x))
    }

    /// [`Self::noise_2d`] mapped to 0..=1.
    pub fn normalized_2d(&self, x: f64, y: f64) -> f64 {
        normalize(self.noise_2d(x, y))
    }

    /// [`Self::noise_3d`] mapped to 0..=1.
    pub fn normalized_3d(&self, x: f64, y: f64, z: f64) -> f64 {
        normalize(self.noise_3d(x, y, z))
    }
}

/// `fit(n, -1, 1, 0, 1)`: lerp(0, 1, clamp((n + 1) / 2))
fn normalize(n: f64) -> f64 {
    let t = ((n - -1.0) / (1.0 - -1.0)).clamp(0.0, 1.0);
    lerp(0.0, 1.0, t)
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + t * (b - a)
}

/// The 2025 `createRNG`: xfnv1a over the seed's UTF-16 units, splitmix32 to four words, sfc32.
struct Sfc32 {
    a: u32,
    b: u32,
    c: u32,
    d: u32,
}

impl Sfc32 {
    fn seeded(seed: &str) -> Self {
        let mut h: u32 = 2_166_136_261;
        for unit in seed.encode_utf16() {
            h ^= u32::from(unit);
            h = h.wrapping_mul(16_777_619);
        }
        h = h.wrapping_add(h << 13);
        h ^= h >> 7;
        h = h.wrapping_add(h << 3);
        h ^= h >> 17;
        h = h.wrapping_add(h << 5);
        let mut s = h;
        let mut split = || {
            s = s.wrapping_add(0x9e37_79b9);
            let mut t = (s ^ (s >> 16)).wrapping_mul(0x85eb_ca6b);
            t = (t ^ (t >> 13)).wrapping_mul(0xc2b2_ae35);
            t ^ (t >> 16)
        };
        Self {
            a: split(),
            b: split(),
            c: split(),
            d: split(),
        }
    }

    fn float(&mut self) -> f64 {
        let t = self.a.wrapping_add(self.b);
        self.a = self.b ^ (self.b >> 9);
        self.b = self.c.wrapping_add(self.c << 3);
        self.c = self.c.rotate_left(21);
        self.d = self.d.wrapping_add(1);
        let r = t.wrapping_add(self.d);
        self.c = self.c.wrapping_add(r);
        f64::from(r) / 4_294_967_296.0
    }
}
