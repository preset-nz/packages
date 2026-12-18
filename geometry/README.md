# geometry

Geometry for the preset.nz desktop apps: points with columns of attributes, polylines and closed shapes with stroke styles, and their drawing on [`tiny-skia`](https://crates.io/crates/tiny-skia). The first consumer is Oblique's generative sketchbook, where a Python script returns geometry and Rust draws it. Map & Territory can draw the same types.

Scope: the geometry types, their drawing, and cutting and combining shapes (polygon operations on [`i_overlay`](https://crates.io/crates/i_overlay)). More computational geometry (Voronoi, scatter, spatial queries) will land here later. Not in it: a wire format, caches, anything about scripts or Python. A consumer decodes into these types itself.

```toml
[dependencies]
preset-geometry = "0.2"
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

- Shapes first, then lines, then points; named sets in the order they were added.
- Each shape ([`ShapeSet`]: contours with a per-shape `fill`, `fill_opacity`, `stroke` index, `stroke_colour` and `opacity`) is filled even-odd, so a second contour is a hole, then outlined contour by contour with its stroke style, closed, dashes starting at each contour's first vertex. A stroke index of -1 draws no outline; a `fill_opacity` of 0 draws no fill. `opacity` covers fill and outline together: a shape with an outline and an opacity below 1 is composited on a layer bounded to the shape, so the half of the outline over the fill doesn't show darker. Any other shape is drawn straight onto the page, so thousands of shapes stay cheap.
- Each line is stroked with `tiny-skia`. Width: the line's `width`, else its stroke's, else `Canvas::line_width`. Colour: the line's, else `Canvas::colour`. A dash of 0 on with a round cap draws dots.
- Each point stamps a sprite, chosen by its `sprite` column. 0 to 3 are the built-ins ([`Builtin`]: `Dot`, `Streak`, `Ring`, `Puff`), drawn analytically so the bytes are the same everywhere; `Canvas::sprites` follow from 4, and an index past the end draws a dot. `size` is the diameter (a streak's length; a puff's fade-out). `angle` turns a streak or a sprite, in radians, clockwise on a y-down page.
- A user [`Sprite`] is straight RGBA8, sampled bilinearly from a box-filtered mip chain at the level nearest the stamp's size. It keeps its own colours unless the point has a `colour` or `value`, which multiply it. A built-in takes the point's colour.
- Colour: the point's `colour`, else `Canvas::palette.at(value)`, else `Canvas::colour`. A [`Palette`] is sorted stops, linear in straight RGB, clamped at the ends.
- `Canvas::stride` n > 1 draws points 0, n, 2n of each set with opacity lifted by `min(n, 8)`, for a rough preview.
- Stamps blend source-over in point order into an f32 premultiplied buffer, so thousands of stamps at opacity 0.01 don't round away. The buffer is split into 64-row bands drawn on rayon, each band taking its points in order, so the bytes are the same at any thread count. `tiny-skia` is built without its `simd` feature so there is one code path.

`PointSet::validate`, `LineSet::validate`, `ShapeSet::validate` and `Geometry::validate` check column lengths and starts (a `ShapeSet`'s `contours` and `starts` carry their end). `draw` doesn't refuse a malformed set: a short column reads as absent past its end.

## Cutting and combining

Pure functions over [`ShapeSet`] and [`LineSet`], deterministic, with no panics on degenerate or non-finite input. Shapes are filled even-odd (a second contour is a hole). Each result is geometry only, plus `source`: for each piece, the index of the input shape (or line) it came from, so the caller copies its columns across.

| Call | Does |
|---|---|
| `split(&shapes, &cuts, &target)` | Cuts shapes along polylines. `target[j]` is `Some(shape)` to cut only that shape, or `None` (or absent) to cut every shape the line crosses. A cut that stops short inside a shape is extended straight on to the outline; an end outside the shape isn't. A shape no cut crosses comes through once, unchanged. `Split::cut` says which pieces came from a shape that was cut |
| `offset(&shapes, d)` | Grows by `d`, shrinks for a negative `d`; holes move the other way. Sharp corners (miter limit 4). A shape that shrinks away is dropped; one that splits gives several pieces with one source |
| `union(&shapes)`, `union_of(&a, &b)` | Melts overlapping or edge-sharing shapes into one. The source is the lowest-numbered shape that went in; for `union_of`, `a`'s shapes then `b`'s |
| `intersection(&a, &b)`, `difference(&a, &b)`, `clip_shapes` | Each shape of `a` cut to inside, or outside, all of `b`. `clip_shapes` is `intersection` |
| `clip_lines(&lines, &shapes)` | The parts of each line inside the shapes; a line along an outline counts as inside |
| `hatch(&shapes, spacing, angle)` | Parallel lines on multiples of `spacing` from the origin, clipped to each shape; `angle` in degrees, 0 right and 90 up the page (y runs down) |

Pieces come back with the outline wound clockwise as seen on a y-down page, holes the other way, each contour starting at the vertex nearest the top left of its bounds, ordered by source and then the top left of the piece. A shape with a vertex that isn't finite (or beyond ±1e9) is dropped from a result; `split` passes it through unchanged. `i_overlay` puts the input on an integer grid fitted to it: at page size (hundreds of units) that is finer than `f32`, and areas agree with the shapely prototype to about 1e-6 of a piece, 4e-5 at the sharpest star-shaped corners.

```rust
use preset_geometry::{split, LineSet, ShapeSet};

let page = ShapeSet::from_contours([[vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]]]);
let cut = LineSet::from_polylines([[[30.0, -10.0], [30.0, 110.0]]]);
let r = split(&page, &cut, &[]);
assert_eq!(r.pieces.source, [0, 0]); // both pieces came from shape 0
```
