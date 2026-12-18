# Changelog
## 0.3.0 (2026-12-18)

### Breaking Changes

- `Geometry` has a new public field `shapes`. Add `shapes: vec![]` to struct literals, or end them with `..Default::default()`.

### Features

- shapes — closed paths with holes, filled and outlined
- cut, offset, combine, clip and hatch shapes

## 0.2.0 (2026-12-17)

### Breaking Changes

- Canvas is #[non_exhaustive]; build it with Canvas::new and set sprites, palette and stride on the value.

### Features

- draw sprites, palette values and a stride
