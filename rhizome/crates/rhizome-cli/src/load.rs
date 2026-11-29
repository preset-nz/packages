//! Loading a file with no app model.
//!
//! Every node type is unknown without a descriptor, so the file loads against an empty
//! registry and decision 29's opaque loading keeps everything: unknown categories and types
//! come through as opaque nodes, values as read. This is the one place the registry is
//! made, so a descriptor-built registry (story 7) or an app plugin (story 8) replaces
//! [`registry`] and nothing else.

use std::sync::Arc;

use rhizome_core::{Header, Issue, Registry, Tree, header};
use serde_json::Value as Json;

/// What loading a file did to its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Carried as read: an unknown type or category, kept as is. Expected without a descriptor.
    Kept,
    /// Nothing was dropped or changed, but something is off: a reference to a missing node.
    Warning,
    /// A record, key or value was dropped, clamped or made up. Writing the file back would
    /// change it.
    Lossy,
}

impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Effect::Kept => "kept",
            Effect::Warning => "warning",
            Effect::Lossy => "lossy",
        }
    }
}

/// Core words its issues; this reads the effect off the wording. The pinned phrases are in
/// `file.rs`; `tests/cli.rs` fails if they drift.
pub fn effect(issue: &Issue) -> Effect {
    if issue.message.ends_with("kept as is") {
        Effect::Kept
    } else if issue.message.ends_with("points at a missing node") {
        Effect::Warning
    } else {
        Effect::Lossy
    }
}

pub struct Loaded {
    pub tree: Tree,
    pub header: Header,
    pub issues: Vec<(Effect, Issue)>,
}

impl Loaded {
    /// Whether loading dropped or changed anything.
    pub fn lossy(&self) -> bool {
        self.issues.iter().any(|(e, _)| *e == Effect::Lossy)
    }

    /// The canonical text, with the header's `"app"` kept.
    pub fn canonical(&self) -> String {
        match &self.header.app {
            Some(app) => self.tree.serialise_for(app),
            None => self.tree.serialise(),
        }
    }

    /// The canonical records, as JSON, in path order.
    pub fn records(&self) -> Vec<Json> {
        let doc: Json = serde_json::from_str(&self.canonical()).expect("canonical text is JSON");
        match doc.get("nodes") {
            Some(Json::Array(nodes)) => nodes.clone(),
            _ => Vec::new(),
        }
    }
}

/// The registry every verb loads against: no categories, no types.
pub fn registry() -> Arc<Registry> {
    Registry::builder().build().expect("an empty registry")
}

pub fn load(text: &str) -> rhizome_core::Result<Loaded> {
    let header = header(text)?;
    let (tree, report) = Tree::load(text, registry())?;
    let issues = report.issues.into_iter().map(|i| (effect(&i), i)).collect();
    Ok(Loaded {
        tree,
        header,
        issues,
    })
}
