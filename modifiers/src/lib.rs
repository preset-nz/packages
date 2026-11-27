//! Shared Rust modifiers for the preset.nz desktop apps: the maths of an effect
//! over a buffer, run natively (Oblique, through PyO3) and as wasm32 (Map &
//! Territory's render worker) with the same bytes out.
//!
//! The first module is [`hatch`].

pub mod hatch;
