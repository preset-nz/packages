# geometry

Geometry for the preset.nz desktop apps: points with columns of attributes, polylines with stroke styles, and their drawing on [`tiny-skia`](https://crates.io/crates/tiny-skia). The first consumer is Oblique's generative sketchbook, where a Python script returns geometry and Rust draws it. Map & Territory can draw the same types.

Scope: the geometry types and their drawing. Computational geometry (Voronoi, scatter, spatial queries) will land here as well, later. Not in it: a wire format, caches, anything about scripts or Python. A consumer decodes into these types itself.

```toml
[dependencies]
preset-geometry = "0.1"
```

```rust
use preset_geometry::{draw, Canvas, Geometry, LineSet, PointSet};

let dots = PointSet {
    size: Some(vec![3.0, 1.5]),
    opacity: Some(vec![1.0, 0.25]),
    ..PointSet::new(vec![[20.0, 20.0], [40.0, 30.0]])
};
let trail = LineSet::from_polylines([[[20.0, 20.0], [40.0, 30.0]]]);
let geometry = Geometry {
    points: vec![("dots".into(), dots)],
    lines: vec![("trail".into(), trail)],
};
let rgba = draw(&geometry, &Canvas::new(64, 48)); // straight-alpha RGBA8, 64 * 48 * 4 bytes
```

## What it draws

Positions, sizes, widths and dash lengths are in page units; `Canvas::scale` is pixels per page unit.

- Lines first, then points; named sets in the order they were added.
- Each line is stroked with `tiny-skia`. Width: the line's `width`, else its stroke's, else `Canvas::line_width`. Colour: the line's, else `Canvas::colour`. A dash of 0 on with a round cap draws dots.
- Each point stamps an antialiased disc of diameter `size` (default 1), coverage `clamp(r + 0.5 - d, 0, 1)` at each pixel centre. Discs blend source-over in point order into an f32 premultiplied buffer, so thousands of stamps at opacity 0.01 don't round away. `angle` is carried for sprites; a disc ignores it.
- Single-threaded, and deterministic: the same input gives the same bytes. `tiny-skia` is built without its `simd` feature so there is one code path.

`PointSet::validate`, `LineSet::validate` and `Geometry::validate` check column lengths and line starts. `draw` doesn't refuse a malformed set: a short column reads as absent past its end.
