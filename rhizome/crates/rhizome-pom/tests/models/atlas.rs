//! Atlas: maps with anchored, singleton layers, a palette theme, a computed aspect preset.

use rhizome_core::{Changeset, Edit, Key, NodeId, NodeType, Origin, Tree};
use rhizome_pom::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub struct Atlas;

pub const SIZE: Key<[f64; 2]> = Key::new("map.size");
pub const SEED: Key<i64> = Key::new("terrain.seed");

pub const FILL: &str = "palette.fill";
pub const LINE: &str = "palette.line";
pub const PALETTE: &str = "palette";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aspect {
    pub ratio: f64,
}

/// The map kind's presets. The state is derived: a ratio, not the stored size. The
/// setter computes the size, keeping the long edge.
pub struct AspectKind;

impl Aggregate for AspectKind {
    type State = Aspect;
    fn get(&self, node: rhizome_core::Node<'_>) -> Aspect {
        let [w, h] = node.get(SIZE).unwrap_or([1.0, 1.0]);
        Aspect { ratio: w / h }
    }
    fn set(&self, tx: &mut Edit<'_>, node: NodeId, s: &Aspect) -> rhizome_core::Result<Report> {
        let [w, h] = tx.at(node).unwrap().get(SIZE).unwrap();
        let long = w.max(h);
        tx.set(node, SIZE, [long, (long / s.ratio).round()])?;
        Ok(Report {
            applied: 1,
            skipped: vec![],
        })
    }
    fn matches(&self, now: &Aspect, p: &Aspect) -> bool {
        (now.ratio - p.ratio).abs() < 0.02
    }
}

impl ObjectModel for Atlas {
    const NAME: &'static str = "Atlas";
    const EXTENSION: &'static str = "atlas";
    type Projection = Vec<String>;

    type Context = ();

    fn kinds(k: &mut Kinds, _: &()) {
        k.category("campaigns", Origin::Loaded);
        k.category("themes", Origin::Loaded);
        // a theme is a node with values and no op; followers hold a reference to it
        k.kind(
            NodeType::new(PALETTE)
                .in_categories(&["themes"])
                .text(FILL, "#000000")
                .text(LINE, "#ffffff"),
        );
        k.kind(
            NodeType::new("campaign")
                .in_categories(&["campaigns"])
                .reference(PALETTE),
        );
        k.kind(
            NodeType::new("map")
                .in_categories(&["campaigns"])
                .vec2(SIZE, [800.0, 600.0])
                .reference(PALETTE),
        )
        .presets(AspectKind)
        .catalogue([
            ("4x3", Aspect { ratio: 4.0 / 3.0 }),
            ("16x9", Aspect { ratio: 16.0 / 9.0 }),
            ("square", Aspect { ratio: 1.0 }),
        ]);
        k.kind(NodeType::new("paper").in_categories(&["campaigns"]))
            .not_deletable()
            .not_duplicable()
            .max_per_parent(1)
            .pinned_first("draw");
        k.kind(NodeType::new("grid").in_categories(&["campaigns"]))
            .not_deletable()
            .not_duplicable()
            .max_per_parent(1)
            .pinned_last("draw");
        let seeded = |seed: i64| NodeValuesState {
            values: [("terrain.seed".to_string(), json!(seed))].into(),
            bindings: vec![],
        };
        k.kind(
            NodeType::new("terrain")
                .in_categories(&["campaigns"])
                .int(SEED, 0..=999, 0),
        )
        .presets(NodeValues::new())
        .catalogue([("rocky", seeded(7)), ("plains", seeded(42))]);
    }

    fn project(tree: &Tree, into: &mut Vec<String>, _changes: Option<&Changeset>) {
        *into = tree
            .nodes()
            .iter()
            .filter(|n| n.type_name() == "map")
            .flat_map(|m| {
                m.order("draw")
                    .into_iter()
                    .map(|l| l.path().to_string())
                    .collect::<Vec<_>>()
            })
            .collect();
    }
}

/// Atlas's domain verbs: what makes a map a map.
pub trait AtlasEdit {
    fn add_map(&mut self, campaign: NodeId, name: &str) -> rhizome_core::Result<NodeId>;
    fn add_terrain(&mut self, map: NodeId, name: &str) -> rhizome_core::Result<NodeId>;
}

impl AtlasEdit for Edit<'_> {
    fn add_map(&mut self, campaign: NodeId, name: &str) -> rhizome_core::Result<NodeId> {
        let map = self.add(campaign, "map", name)?;
        let paper = self.add(map, "paper", "paper")?;
        let grid = self.add(map, "grid", "grid")?;
        self.set_order(map, "draw", [paper, grid])?;
        Ok(map)
    }

    fn add_terrain(&mut self, map: NodeId, name: &str) -> rhizome_core::Result<NodeId> {
        let t = self.add(map, "terrain", name)?;
        let mut draw: Vec<NodeId> = self
            .at(map)
            .unwrap()
            .order("draw")
            .iter()
            .map(|n| n.id())
            .collect();
        draw.insert(draw.len() - 1, t); // under the grid
        self.set_order(map, "draw", draw)?;
        Ok(t)
    }
}
