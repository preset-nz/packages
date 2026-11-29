//! Dev binary over the test models. Story 2 turns this into the harness's driver.

#[allow(dead_code)]
#[path = "../tests/models/atlas.rs"]
mod atlas;
#[allow(dead_code)]
#[path = "../tests/models/synth.rs"]
mod synth;

use rhizome_pom::{ObjectModel, Pom};

fn describe<M: ObjectModel>() -> rhizome_pom::Result<()>
where
    M::Context: Default,
{
    Pom::<M>::files()?;
    println!("{} .{}", M::NAME, M::EXTENSION);
    Ok(())
}

fn main() -> rhizome_pom::Result<()> {
    describe::<synth::Synth>()?;
    describe::<atlas::Atlas>()
}
