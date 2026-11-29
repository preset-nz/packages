//! Synth: values and bindings on nodes, user presets of one node's sound, a compiled projection.

use rhizome_core::{Changeset, Key, NodeType, Origin, Tree, ValueSpec};
use rhizome_pom::*;

pub struct Synth;

pub const ON: Key<bool> = Key::new("osc.on");
pub const PITCH: Key<f64> = Key::new("osc.pitch");
pub const MIX: Key<f64> = Key::new("osc.mix");

#[derive(Default)]
pub struct Plan {
    pub playing: Vec<(String, f64)>,
    pub builds: usize,
}

impl ObjectModel for Synth {
    const NAME: &'static str = "Synth";
    const EXTENSION: &'static str = "synth";
    type Projection = Plan;

    type Context = ();

    fn kinds(k: &mut Kinds, _: &()) {
        k.category("voices", Origin::Loaded)
            .category("mods", Origin::Loaded);
        k.kind(NodeType::new("voice").in_categories(&["voices"]).float(
            "voice.gain",
            0.0..=1.0,
            1.0,
        ));
        k.kind(
            NodeType::new("osc")
                .in_categories(&["voices"])
                .bool(ON, false)
                .float(MIX, 0.0..=1.0, 0.0)
                .float(PITCH, -24.0..=24.0, 0.0),
        )
        .presets(
            NodeValues::new()
                .skip(|k| k.ends_with(".on"))
                .with_bindings(),
        );
        k.kind(
            NodeType::new("lfo")
                .in_categories(&["mods"])
                .float("lfo.rate", 0.01..=20.0, 1.0)
                .bindable([ValueSpec::float("depth", -1.0..=1.0, 0.5)]),
        );
    }

    fn project(tree: &Tree, into: &mut Plan, _changes: Option<&Changeset>) {
        into.builds += 1;
        into.playing = tree
            .nodes()
            .iter()
            .filter(|n| n.type_name() == "osc" && n.get(ON) == Some(true))
            .map(|n| (n.path().to_string(), n.get(PITCH).unwrap()))
            .collect();
    }
}
