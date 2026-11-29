//! Loading a file, with or without an app's descriptor.
//!
//! Without a descriptor every node type is unknown, so the file loads against an empty
//! registry and decision 29's opaque loading keeps everything: unknown categories and types
//! come through as opaque nodes, values as read. With one, the types it declares load as
//! real nodes (shape and range checked, no app rules) and the rest stays opaque.
//!
//! [`registry`] is the one place the registry is picked, by a [`Lookup`]: the descriptor the
//! caller gave (`--descriptor`), else the one an installed plugin carries for the file's app
//! ([`crate::plugins`]), else none. [`Loaded::descriptor`] says which was used.

use std::fmt;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

use rhizome_core::{Error, Header, Issue, Registry, Tree, header};
use serde_json::Value as Json;

use crate::descriptor::Descriptor;
use crate::plugins::Plugins;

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

/// Where a file's descriptor comes from.
#[derive(Clone, Debug, Default)]
pub struct Lookup {
    /// A descriptor the caller named. It wins, and a file of another app is refused.
    pub given: Option<Descriptor>,
    /// The plugins folder to look the file's app up in when nothing was given; `None` turns
    /// the lookup off (`--no-plugins`).
    pub plugins: Option<PathBuf>,
}

impl Lookup {
    /// No descriptor at all: every type opaque.
    pub fn none() -> Lookup {
        Lookup::default()
    }

    /// Only this descriptor.
    pub fn given(d: Descriptor) -> Lookup {
        Lookup {
            given: Some(d),
            plugins: None,
        }
    }

    /// The installed plugin for the file's app, if there is one, in this plugins folder.
    pub fn installed(dir: impl Into<PathBuf>) -> Lookup {
        Lookup {
            given: None,
            plugins: Some(dir.into()),
        }
    }
}

/// Where the descriptor a file loaded against came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `--descriptor`.
    Given,
    /// An installed plugin: its folder.
    Plugin(PathBuf),
}

/// The descriptor a file loaded against.
#[derive(Clone, Debug)]
pub struct Used {
    pub descriptor: Descriptor,
    pub from: Origin,
}

pub struct Loaded {
    pub tree: Tree,
    pub header: Header,
    /// The descriptor the file loaded against; `None` when every type is opaque.
    pub descriptor: Option<Used>,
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

/// Why a file didn't load.
#[derive(Debug)]
pub enum LoadError {
    /// Not a rhizome file, or one this build can't read (core's words).
    File(Error),
    /// The file is fine but the descriptor can't be used on it (another app's, or one that
    /// doesn't make a registry).
    Descriptor(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::File(e) => write!(f, "{e}"),
            LoadError::Descriptor(m) => write!(f, "{m}"),
        }
    }
}

impl From<Error> for LoadError {
    fn from(e: Error) -> Self {
        LoadError::File(e)
    }
}

/// The registry a file loads against, and the descriptor it was built from.
///
/// The file's app is the header's `"app"`, else its extension (`extension`, from the path
/// when there is one). A descriptor given by name for another app is refused, whatever the
/// file holds; a file that names no app either way is let through, because there is nothing
/// to contradict it. With none given, the plugin installed for the file's app supplies its
/// descriptor; a file with no app, or an app with no plugin, gets the empty registry.
pub fn registry(
    header: &Header,
    extension: Option<&str>,
    lookup: &Lookup,
) -> Result<(Arc<Registry>, Option<Used>), LoadError> {
    let app = header.app.as_deref().or(extension);
    let used = if let Some(d) = &lookup.given {
        if let Some(app) = app
            && app != d.app
        {
            return Err(LoadError::Descriptor(format!(
                "this file was written by `{app}`, but the descriptor is for `{}`",
                d.app
            )));
        }
        Some(Used {
            descriptor: d.clone(),
            from: Origin::Given,
        })
    } else if let (Some(dir), Some(app)) = (&lookup.plugins, app)
        && let Some(bundle) = Plugins::new(dir).find(app)
    {
        let descriptor = bundle.descriptor().map_err(|m| {
            LoadError::Descriptor(format!(
                "the installed plugin for `{app}` ({}) can't be used: {m}; --no-plugins reads the file without it",
                bundle.path.display()
            ))
        })?;
        Some(Used {
            descriptor,
            from: Origin::Plugin(bundle.path),
        })
    } else {
        None
    };
    let registry = match &used {
        Some(u) => u.descriptor.registry().map_err(LoadError::Descriptor)?,
        None => Registry::builder().build().expect("an empty registry"),
    };
    Ok((registry, used))
}

/// The extension of a path, for backfilling a header with no `"app"`.
pub fn extension_of(path: Option<&FsPath>) -> Option<String> {
    Some(path?.extension()?.to_str()?.to_string())
}

pub fn load(text: &str, extension: Option<&str>, lookup: &Lookup) -> Result<Loaded, LoadError> {
    let header = header(text)?;
    let (registry, descriptor) = registry(&header, extension, lookup)?;
    let (tree, report) = Tree::load(text, registry)?;
    let issues = report.issues.into_iter().map(|i| (effect(&i), i)).collect();
    Ok(Loaded {
        tree,
        header,
        descriptor,
        issues,
    })
}
