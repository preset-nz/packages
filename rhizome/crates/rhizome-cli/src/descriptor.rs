//! The plugin descriptor, and the registry it builds.
//!
//! An app's `<app> descriptor` writes the descriptor (`design/rhizome-tooling.md`): its
//! categories, node types with their values in declaration order, refs, slots, bindables and
//! commands, as JSON. This module reads one and builds a [`Registry`] from it with no `check`
//! closures and no tree rules (those are code), so a file loaded against it is checked for
//! shape and range, not against the app's own rules. That is enough to read and validate;
//! it is also why nothing here edits.
//!
//! The types and values are `rhizome-core`'s own [`CategorySchema`] and [`TypeSchema`], the
//! plain-data form of a registry that `Registry::schema()` writes and a mirror reads, so the
//! descriptor and the core cannot describe a value two ways. `rhizome-pom` writes the file
//! and pins its shape in `crates/rhizome-pom/tests/golden/descriptor-*.json`; this crate's
//! tests read those same files, so a drift fails the build.

use std::collections::BTreeMap;
use std::sync::Arc;

use rhizome_core::{
    CategorySchema, NodeType, Registry, TypeSchema, Value, ValueKind, ValueSchema, ValueSpec,
};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// The descriptor format this build reads (`"rhizome-plugin"`).
pub const FORMAT: u64 = 1;

/// A descriptor, as written by an app's `descriptor` verb.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Descriptor {
    #[serde(rename = "rhizome-plugin")]
    pub plugin: u64,
    /// The app's id: its file extension. A file's header names the same.
    pub app: String,
    /// What people call the app.
    pub name: String,
    /// The app's version; null when the app didn't say.
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub categories: Vec<CategorySchema>,
    #[serde(default)]
    pub types: Vec<TypeSchema>,
    #[serde(default)]
    pub commands: Vec<CommandDescription>,
}

/// A command the app's CLI accepts. Anything the app says beyond id and label (a description,
/// a payload schema) is kept in `more` and written back by `schema --json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandDescription {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub more: BTreeMap<String, Json>,
}

impl Descriptor {
    /// Reads a descriptor's text. `Err` is a plain message.
    pub fn parse(text: &str) -> Result<Descriptor, String> {
        let doc: Json = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        match doc.get("rhizome-plugin").and_then(Json::as_u64) {
            None => return Err("not a descriptor: no `rhizome-plugin` field".into()),
            Some(FORMAT) => {}
            Some(n) => {
                return Err(format!(
                    "descriptor format {n}; this build reads format {FORMAT}"
                ));
            }
        }
        let d: Descriptor = serde_json::from_value(doc).map_err(|e| e.to_string())?;
        if d.app.is_empty() {
            return Err("the descriptor's `app` is empty".into());
        }
        Ok(d)
    }

    /// The registry the descriptor declares: categories, types, value schemas, refs, slots
    /// and bindables, without `check`s or rules.
    pub fn registry(&self) -> Result<Arc<Registry>, String> {
        let mut b = Registry::builder();
        for c in &self.categories {
            b.category(&c.name, c.origin);
        }
        for t in &self.types {
            b.node(node_type(t)?);
        }
        b.build()
            .map_err(|e| format!("the descriptor doesn't make a registry: {e}"))
    }
}

fn node_type(t: &TypeSchema) -> Result<NodeType, String> {
    let mut n = NodeType::new(&t.name);
    if let Some(label) = &t.label {
        n = n.label(label);
    }
    if let Some(summary) = &t.summary {
        n = n.summary(summary);
    }
    if let Some(group) = &t.group {
        n = n.group(group);
    }
    if let Some(category) = &t.category {
        n = n.category(category);
    }
    if !t.categories.is_empty() {
        let names: Vec<&str> = t.categories.iter().map(String::as_str).collect();
        n = n.in_categories(&names);
    }
    for v in &t.values {
        n = n.value(spec(&t.name, v)?);
    }
    for r in &t.refs {
        n = n.reference(r.as_str());
    }
    for s in &t.slots {
        n = n.slot(s);
    }
    if let Some(bindable) = &t.bindable {
        let specs: Result<Vec<ValueSpec>, String> =
            bindable.iter().map(|v| spec(&t.name, v)).collect();
        n = n.bindable(specs?);
    }
    Ok(n)
}

/// One value's spec. `ValueSpec`'s constructors are per kind and take a typed default, so
/// this starts from `text` and sets every public field: the kind, the default read as that
/// kind, and the rest as the descriptor says.
fn spec(type_name: &str, v: &ValueSchema) -> Result<ValueSpec, String> {
    let default = Value::from_json(v.kind, &v.default).ok_or_else(|| {
        format!(
            "`{type_name}`: the default of `{}` ({}) isn't a {}",
            v.key,
            v.default,
            kind_name(v.kind)
        )
    })?;
    let mut s = ValueSpec::text(v.key.as_str(), "");
    s.kind = v.kind;
    s.default = default;
    s.range = v.range;
    s.choices = v.choices.clone();
    s.len = v.len;
    s.shape = v.shape.clone();
    s.soft_max = v.soft_max;
    s.label = v.label.clone();
    s.description = v.description.clone();
    s.unit = v.unit.clone();
    s.names = v.names.clone();
    s.choice_labels = v.choice_labels.clone();
    Ok(s)
}

pub fn kind_name(k: ValueKind) -> &'static str {
    match k {
        ValueKind::Bool => "bool",
        ValueKind::Int => "int",
        ValueKind::Float => "float",
        ValueKind::Text => "text",
        ValueKind::Choice => "choice",
        ValueKind::Vec2 => "vec2",
        ValueKind::Vec3 => "vec3",
        ValueKind::Colour => "colour",
        ValueKind::Floats => "floats",
        ValueKind::Shaped => "shaped",
    }
}

/// `0..1`, `0..20+` for a soft max, or nothing.
pub fn range_text(v: &ValueSchema) -> Option<String> {
    let (min, max) = v.range?;
    let plus = if v.soft_max { "+" } else { "" };
    Some(format!("{}..{}{plus}", num(min), num(max)))
}

fn num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

/// What a value is, in a few words: `float 0..1 Hz`, `choice a|b|c`, `vec2`.
pub fn describe(v: &ValueSchema) -> String {
    let mut parts = vec![kind_name(v.kind).to_string()];
    if let Some(r) = range_text(v) {
        parts.push(r);
    }
    if !v.choices.is_empty() {
        parts.push(v.choices.join("|"));
    }
    if let Some(n) = v.len {
        parts.push(format!("x{n}"));
    }
    if let Some(u) = &v.unit {
        parts.push(u.clone());
    }
    parts.join(" ")
}
