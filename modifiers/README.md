# modifiers

Shared Rust modifiers for the preset.nz desktop apps: the maths of an effect over a buffer, run natively and as wasm32 with the same bytes out. Oblique calls it through PyO3 and Map & Territory runs it in its render worker.

Two modules:

- `hatch`: redraw a tone field as lines, dashes, crosses or stipple whose density follows the darkness.
- `noise`: seeded Perlin noise in 1D, 2D and 3D, Map & Territory's. A seed is text, and a whole-number seed is its decimal text. Raw values are in -1..1, with 0..1 forms. It needs neither feature.

```toml
[dependencies]
preset-modifiers = "0.1"                                          # rayon on
preset-modifiers = { version = "0.1", default-features = false }  # one thread, for wasm32
```

```rust
use preset_modifiers::hatch::{coverage_precision, hatch, Coverage, Frame, Hatch, Pattern, Precision};

let spec = Hatch {
    pattern: Pattern::Crosses, layers: 2, spacing: 8.0, angle: 45.0,
    weight: 1.0, pen: 1.0, cross_size: 1.0, cross_aspect: 1.0, jitter: 0.0, seed: 1,
}
.resolve();
let (w, h) = (64, 48);
let tone = vec![0.5f32; w * h];
let mut marks = vec![0u32; w * h];
// Crosses with two or more layers compute in f64; everything else in f32.
assert_eq!(coverage_precision(&spec), Precision::F64);
let mut cov = vec![0f64; w * h];
hatch(&tone, w, h, &spec, &Frame::IDENTITY, Coverage::F64(&mut cov), Some(&mut marks));
```

```rust
use preset_modifiers::noise::Perlin;

let v = Perlin::new("forest").noise_2d(0.3, 1.7);
assert!((-1.0..=1.0).contains(&v));
```

## Hatch notes

- **Frame.** `paper = origin + pixel / scale`. The lattice lives in the global raster, so a crop hatched with `Frame::shifted` equals the same pixels of the full render, bit for bit. Lines and dashes read each pixel's own tone; stipple and crosses read it at cell centres, so give a crop `Spec::tone_margin(scale)` pixels of tone past every pixel you need. A centre outside the raster reads the nearest edge pixel.
- **Mark ids.** `hatch` can write, per pixel, the id of the mark that inks it most (0 where none). Ids hash the seed and what identifies a mark: layer and line for lines, plus the dash for dashes, layer and cell for crosses and stipple. Asking for them never changes coverage.
- **Same bytes everywhere.** The identity frame is byte-identical to Oblique's kernel (`fixtures/`, from `scripts/gen_fixtures.py`), and the wasm32 build matches it (`just check-wasm`). No fast-math, no FMA contraction, and no libm call that differs between targets: `hypot` is the crate's own and the layer cap is a table.
- **Precision.** Crosses with two or more layers compute in f64, as the NumPy reference does; ask `coverage_precision` which buffer to pass.
