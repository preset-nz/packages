//! `<app> plugin build`: the manifest and the generated `AGENTS.md` of a plugin bundle.
//!
//! Everything here is a function of the descriptor, the program name and the verbs clap
//! knows, so the same build writes the same bytes. The text is a template: an app's names
//! come from its model, never from here.

use std::fmt::Write as _;

use rhizome_core::{TypeSchema, ValueSchema};
use serde::Serialize;

use super::Descriptor;

/// `plugin.json`'s fields, in the order they are written.
#[derive(Serialize)]
struct Manifest<'a> {
    #[serde(rename = "rhizome-plugin")]
    plugin: u32,
    app: &'a str,
    name: &'a str,
    version: Option<&'a str>,
    extensions: [&'a str; 1],
    contents: [&'a str; 2],
}

/// The bundle's files, as `(file name, text)`.
pub(super) const DESCRIPTOR: &str = "descriptor.json";
pub(super) const AGENTS: &str = "AGENTS.md";

pub(super) fn manifest(d: &Descriptor) -> String {
    let m = Manifest {
        plugin: 1,
        app: d.app,
        name: d.name,
        version: d.version.as_deref(),
        extensions: [d.app],
        contents: [DESCRIPTOR, AGENTS],
    };
    serde_json::to_string_pretty(&m).expect("a manifest is JSON") + "\n"
}

/// A verb and its one-line description, as clap has them.
pub(super) type VerbInfo = (String, String);

/// `AGENTS.md`: how an agent builds and reads this app's files.
pub(super) fn agents_md(
    d: &Descriptor,
    cli: &str,
    harness: &[VerbInfo],
    own: &[VerbInfo],
) -> String {
    let (name, ext) = (d.name, d.app);
    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(w, "# {name}: building and reading its files\n");
    let version = d
        .version
        .as_deref()
        .map(|v| format!("version {v}"))
        .unwrap_or_else(|| "no version recorded".into());
    let _ = writeln!(
        w,
        "{name} files end in `.{ext}`. This is {name}'s rhizome plugin ({version}). \
         `descriptor.json` beside this file is the exact list of node types and their values; \
         this file says how to use it.\n"
    );

    let _ = writeln!(w, "## Build a file\n");
    let _ = writeln!(
        w,
        "Use `{cli}`. It changes a document only by running commands, the same ones the app \
         runs, so every rule the app has applies. There is no way to write a raw edit.\n"
    );
    let _ = writeln!(w, "```sh");
    let _ = writeln!(w, "{cli} new FILE.{ext}                   # a new document");
    let _ = writeln!(
        w,
        "{cli} apply FILE.{ext} script.jsonl    # run a script of commands, all or nothing"
    );
    let _ = writeln!(w, "{cli} set FILE.{ext} /path/key=value   # set values");
    let _ = writeln!(
        w,
        "{cli} read FILE.{ext}                  # the document as JSON"
    );
    let _ = writeln!(w, "```\n");

    let _ = writeln!(w, "Every verb of `{cli}`:\n");
    verbs(w, cli, harness);
    if !own.is_empty() {
        let _ = writeln!(w, "{name}'s own verbs:\n");
        verbs(w, cli, own);
    }

    let _ = writeln!(w, "## A script\n");
    let _ = writeln!(
        w,
        "One command per line (JSON Lines). A line is a command run:\n"
    );
    let _ = writeln!(w, "```text");
    let _ = writeln!(
        w,
        "{{\"run\": {{\"id\": \"<command id>\", \"payload\": {{<the command's payload>}}}}}}"
    );
    let _ = writeln!(w, "```\n");
    let _ = writeln!(
        w,
        "- `payload` defaults to `{{}}`. Blank lines and lines starting with `#` are skipped."
    );
    let _ = writeln!(
        w,
        "- All or nothing: the first refused line stops `apply`, names the line and the reason, \
         and leaves the file exactly as it was. `--keep-going` runs every line, reports each \
         refusal and saves what worked."
    );
    let _ = writeln!(
        w,
        "- Only `run` lines exist. A raw edit (an `edit` line) is refused: edits go through commands."
    );
    let _ = writeln!(w, "- `-` as the script reads it from stdin.");
    let _ = writeln!(
        w,
        "- Exit codes: 0 done, 1 refused (the line, the command and why), 2 usage or I/O."
    );

    let _ = writeln!(w, "\n## Set values\n");
    let _ = writeln!(
        w,
        "`{cli} set FILE.{ext} <node>/<key>=<value> ...` sets values, all in one edit or none. \
         The node is a path like `/<category>/<name>`; the key is a value's key from the \
         types below (it may hold dots); everything after the first `=` is the value. Numbers, \
         `true`/`false` and text are written as they are; a choice is one of its listed \
         choices; `vec2`, `vec3`, `colour`, `floats` and `shaped` values are JSON (`[1920, 1080]`). \
         A bad path, key or value refuses the whole call and names which. The same \
         `--set` works on any verb that takes one, in memory only.\n"
    );

    let _ = writeln!(w, "## Commands\n");
    if d.commands.is_empty() {
        let _ = writeln!(w, "This app lists no commands.\n");
    } else {
        let _ = writeln!(
            w,
            "These are the ids a script's `run` takes. Payload shapes aren't described yet: \
             `{cli} commands FILE.{ext} '<payload json>'` shows which commands accept that payload now \
             (`on` or `off`), and a refused `run` says why.\n"
        );
        let width = d.commands.iter().map(|c| c.id.len()).max().unwrap_or(0);
        let _ = writeln!(w, "```text");
        for c in &d.commands {
            let _ = writeln!(w, "{:<width$}  {}", c.id, c.label);
        }
        let _ = writeln!(w, "```\n");
    }

    let _ = writeln!(w, "## What a document holds\n");
    let _ = writeln!(
        w,
        "A document is a tree of nodes addressed by path. Each node has a type; a type has \
         values, each with a kind, a range or choices, and a default. A value left unset reads \
         as its default.\n"
    );
    if !d.categories.is_empty() {
        let _ = writeln!(w, "Top-level categories:\n");
        for c in &d.categories {
            let origin = serde_json::to_value(c.origin).ok();
            let _ = writeln!(
                w,
                "- `{}` ({})",
                c.name,
                origin.as_ref().and_then(|o| o.as_str()).unwrap_or("")
            );
        }
        let _ = writeln!(w);
    }
    for t in &d.types {
        node_type(w, t);
    }

    let _ = writeln!(w, "## Read a file\n");
    let _ = writeln!(
        w,
        "`{cli} read FILE.{ext} [path]` prints the document as JSON. Without the app, `rhizome` \
         reads any file; with this plugin installed (`rhizome plugin install <this folder>`) it \
         shows the names, ranges and defaults above:\n"
    );
    let _ = writeln!(w, "```sh");
    let _ = writeln!(w, "rhizome tree FILE.{ext}               # every node");
    let _ = writeln!(
        w,
        "rhizome get FILE.{ext} /path [--json] # one node, values with defaults"
    );
    let _ = writeln!(
        w,
        "rhizome validate FILE.{ext}           # what loading changed or couldn't read"
    );
    let _ = writeln!(w, "```");
    s
}

fn verbs(w: &mut String, cli: &str, list: &[VerbInfo]) {
    let width = list.iter().map(|(n, _)| n.len()).max().unwrap_or(0);
    let _ = writeln!(w, "```text");
    for (name, about) in list {
        let _ = writeln!(w, "{cli} {name:<width$}  {about}");
    }
    let _ = writeln!(w, "```\n");
}

fn node_type(w: &mut String, t: &TypeSchema) {
    let _ = write!(w, "### `{}`", t.name);
    if let Some(label) = &t.label {
        let _ = write!(w, ": {label}");
    }
    let _ = writeln!(w, "\n");
    if let Some(summary) = &t.summary {
        let _ = writeln!(w, "{summary}\n");
    }
    for (what, list) in [
        ("Lives in", &t.categories),
        ("References", &t.refs),
        ("Slots", &t.slots),
    ] {
        if !list.is_empty() {
            let quoted: Vec<String> = list.iter().map(|x| format!("`{x}`")).collect();
            let _ = writeln!(w, "- {what}: {}", quoted.join(", "));
        }
    }
    if !t.categories.is_empty() || !t.refs.is_empty() || !t.slots.is_empty() {
        let _ = writeln!(w);
    }
    if t.values.is_empty() {
        let _ = writeln!(w, "No values.\n");
        return;
    }
    let _ = writeln!(
        w,
        "| key | kind and range | default | about |\n|---|---|---|---|"
    );
    for v in &t.values {
        value_row(w, v);
    }
    let _ = writeln!(w);
}

fn value_row(w: &mut String, v: &ValueSchema) {
    let about: Vec<String> = [v.label.clone(), v.description.clone()]
        .into_iter()
        .flatten()
        .collect();
    let _ = writeln!(
        w,
        "| `{}` | {} | `{}` | {} |",
        v.key,
        v.describe(),
        v.default,
        about.join(": ").replace('|', "\\|")
    );
}
