//! The verbs: parsing, and one function each.

use std::io::Write;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use rhizome_core::{Node, Path, Role, row};
use serde_json::{Value as Json, json};

use crate::diff;
use crate::load::{self, Effect, Loaded};
use crate::source::Source;

pub const REFUSED: u8 = 1;
pub const USAGE: u8 = 2;

#[derive(Parser)]
#[command(
    name = "rhizome",
    version,
    about = "Read, diff, validate and format any rhizome file, without the app that wrote it"
)]
pub struct Cli {
    /// Machine-readable output
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    verb: Verb,
}

#[derive(Subcommand)]
enum Verb {
    /// Every node, indented: path, type, and `opaque` where the type is unknown
    Tree {
        /// A rhizome file, or git:<rev>:<path>
        file: String,
    },
    /// The children of a node
    Ls {
        file: String,
        /// The node (default /)
        path: Option<String>,
    },
    /// One node: type, values, references, orders, members, bindings
    Get { file: String, path: String },
    /// What changed from <a> to <b>. Either may be git:<rev>:<path>, or git:<rev> for the
    /// other side's path at that revision
    Diff { a: String, b: String },
    /// The header and the load report. Exits 1 if loading dropped or changed anything
    Validate {
        file: String,
        /// List the nodes kept as is too (counted by default)
        #[arg(long)]
        all: bool,
    },
    /// The canonical text: to stdout, or rewrite the file
    Fmt {
        file: String,
        /// Rewrite the file in place
        #[arg(long, conflicts_with = "check")]
        write: bool,
        /// Print nothing; exit 1 if the file is not canonical
        #[arg(long)]
        check: bool,
    },
}

pub struct Fail {
    pub code: u8,
    pub message: String,
}

fn fail<T>(code: u8, message: impl Into<String>) -> Result<T, Fail> {
    Err(Fail {
        code,
        message: message.into(),
    })
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Fail {
        Fail {
            code: USAGE,
            message: format!("write failed: {e}"),
        }
    }
}

type Done = Result<u8, Fail>;

pub fn dispatch(cli: &Cli, out: &mut dyn Write) -> Done {
    let json = cli.json;
    match &cli.verb {
        Verb::Tree { file } => tree(&open(&Source::parse(file))?, json, out),
        Verb::Ls { file, path } => ls(&open(&Source::parse(file))?, path.as_deref(), json, out),
        Verb::Get { file, path } => get(&open(&Source::parse(file))?, path, json, out),
        Verb::Diff { a, b } => diff_files(a, b, json, out),
        Verb::Validate { file, all } => validate(file, *all, json, out),
        Verb::Fmt { file, write, check } => fmt(file, *write, *check, out),
    }
}

fn read(source: &Source) -> Result<String, Fail> {
    source.read().or_else(|m| fail(USAGE, m))
}

fn open(source: &Source) -> Result<Loaded, Fail> {
    let text = read(source)?;
    load::load(&text).or_else(|e| fail(USAGE, format!("{}: {e}", source.label())))
}

fn find<'a>(loaded: &'a Loaded, path: &str) -> Result<Node<'a>, Fail> {
    let p = Path::parse(path).or_else(|e| fail(USAGE, e.to_string()))?;
    match loaded.tree.at(p) {
        Some(n) => Ok(n),
        None => fail(REFUSED, format!("no node at {path}")),
    }
}

fn role(n: Node<'_>) -> Role {
    row(n).role
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::Root => "root",
        Role::Category => "category",
        Role::Group => "group",
        Role::Node => "node",
        Role::Opaque => "opaque",
    }
}

/// One node as listed by `tree` and `ls`.
fn entry(n: Node<'_>) -> Json {
    let r = role(n);
    json!({
        "path": n.path().as_str(),
        "name": n.name(),
        "id": n.id().to_string(),
        "type": n.type_name(),
        "role": role_name(r),
        "opaque": r == Role::Opaque,
        "category": if n.is_root() { None } else { n.category().map(|c| c.name().to_string()) },
        "depth": n.path().depth(),
    })
}

fn label(e: &Json) -> String {
    let mut s = format!(
        "{}  {}",
        e["name"].as_str().unwrap_or(""),
        e["type"].as_str().unwrap_or("")
    );
    if e["opaque"] == true {
        s.push_str("  (opaque)");
    }
    s
}

fn tree(l: &Loaded, json: bool, out: &mut dyn Write) -> Done {
    let mut entries = Vec::new();
    let mut stack = vec![l.tree.root()];
    while let Some(n) = stack.pop() {
        entries.push(entry(n));
        let kids: Vec<_> = n.children().collect();
        stack.extend(kids.into_iter().rev());
    }
    if json {
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&entries).expect("json")
        )?;
    } else {
        for e in &entries {
            let depth = e["depth"].as_u64().unwrap_or(0) as usize;
            let line = if depth == 0 {
                format!("/  {}", e["type"].as_str().unwrap_or(""))
            } else {
                label(e)
            };
            writeln!(out, "{}{line}", "  ".repeat(depth))?;
        }
    }
    Ok(0)
}

fn ls(l: &Loaded, path: Option<&str>, json: bool, out: &mut dyn Write) -> Done {
    let node = find(l, path.unwrap_or("/"))?;
    let entries: Vec<Json> = node.children().map(entry).collect();
    if json {
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&entries).expect("json")
        )?;
    } else {
        for e in &entries {
            writeln!(out, "{}", label(e))?;
        }
    }
    Ok(0)
}

fn get(l: &Loaded, path: &str, json: bool, out: &mut dyn Write) -> Done {
    let node = find(l, path)?;
    let record = l
        .records()
        .into_iter()
        .find(|r| r["id"] == node.id().to_string())
        .expect("a loaded node has a record");
    let part = |k: &str| record.get(k).cloned();
    let groups: Vec<String> = node.groups().iter().map(|g| g.path().to_string()).collect();
    let children: Vec<String> = node.children().map(|c| c.name().to_string()).collect();
    let mut doc = entry(node);
    let o = doc.as_object_mut().expect("object");
    o.remove("depth");
    o.insert("values".into(), part("values").unwrap_or(json!({})));
    o.insert("refs".into(), part("refs").unwrap_or(json!({})));
    o.insert("orders".into(), part("orders").unwrap_or(json!({})));
    o.insert("members".into(), part("members").unwrap_or(json!([])));
    o.insert("bindings".into(), part("bindings").unwrap_or(json!([])));
    o.insert("groups".into(), json!(groups));
    o.insert("children".into(), json!(children));
    if json {
        writeln!(out, "{}", serde_json::to_string_pretty(&doc).expect("json"))?;
        return Ok(0);
    }
    writeln!(out, "{}", doc["path"].as_str().unwrap_or(""))?;
    let opaque = if doc["opaque"] == true {
        "  (opaque: no descriptor, values as read)"
    } else {
        ""
    };
    writeln!(
        out,
        "  type      {}{opaque}",
        doc["type"].as_str().unwrap_or("")
    )?;
    writeln!(out, "  id        {}", doc["id"].as_str().unwrap_or(""))?;
    if let Some(c) = doc["category"].as_str() {
        writeln!(out, "  category  {c}")?;
    }
    section(out, "values", &doc["values"])?;
    section(out, "refs", &doc["refs"])?;
    section(out, "orders", &doc["orders"])?;
    if let Some(m) = doc["members"].as_array().filter(|m| !m.is_empty()) {
        writeln!(out, "  members")?;
        for id in m {
            writeln!(out, "    {}", id.as_str().unwrap_or(""))?;
        }
    }
    if let Some(b) = doc["bindings"].as_array().filter(|b| !b.is_empty()) {
        writeln!(out, "  bindings")?;
        for b in b {
            writeln!(out, "    {b}")?;
        }
    }
    if !groups.is_empty() {
        writeln!(out, "  groups    {}", groups.join(", "))?;
    }
    if !children.is_empty() {
        writeln!(out, "  children  {}", children.join(", "))?;
    }
    Ok(0)
}

fn section(out: &mut dyn Write, name: &str, v: &Json) -> Result<(), std::io::Error> {
    if let Some(m) = v.as_object().filter(|m| !m.is_empty()) {
        writeln!(out, "  {name}")?;
        for (k, v) in m {
            writeln!(out, "    {k}  {v}")?;
        }
    }
    Ok(())
}

fn diff_files(a: &str, b: &str, json: bool, out: &mut dyn Write) -> Done {
    let (sa, sb) = (Source::parse(a), Source::parse(b));
    let (ra, rb) = (
        sa.resolved(&sb).or_else(|m| fail(USAGE, m))?,
        sb.resolved(&sa).or_else(|m| fail(USAGE, m))?,
    );
    let (la, lb) = (open(&ra)?, open(&rb)?);
    let (ca, cb) = (la.records(), lb.records());
    let entries = diff::diff(&ca, &cb);
    if json {
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&entries).expect("json")
        )?;
    } else {
        for line in diff::lines(&entries, &ca, &cb) {
            writeln!(out, "{line}")?;
        }
    }
    Ok(0)
}

fn validate(file: &str, all: bool, json: bool, out: &mut dyn Write) -> Done {
    let source = Source::parse(file);
    let text = read(&source)?;
    let l = match load::load(&text) {
        Ok(l) => l,
        Err(e) => {
            if json {
                let doc = json!({"ok": false, "error": e.to_string()});
                writeln!(out, "{}", serde_json::to_string_pretty(&doc).expect("json"))?;
            }
            return fail(REFUSED, format!("{}: {e}", source.label()));
        }
    };
    let count = |e: Effect| l.issues.iter().filter(|(x, _)| *x == e).count();
    let (kept, warnings, lossy) = (
        count(Effect::Kept),
        count(Effect::Warning),
        count(Effect::Lossy),
    );
    let code = u8::from(l.lossy());
    if json {
        let issues: Vec<Json> = l
            .issues
            .iter()
            .map(|(e, i)| json!({"effect": e.name(), "path": i.path, "message": i.message}))
            .collect();
        let doc = json!({
            "ok": !l.lossy(),
            "format": l.header.version,
            "app": l.header.app,
            "nodes": l.tree.len(),
            "kept": kept,
            "warnings": warnings,
            "lossy": lossy,
            "issues": issues,
        });
        writeln!(out, "{}", serde_json::to_string_pretty(&doc).expect("json"))?;
        return Ok(code);
    }
    writeln!(out, "format  {}", l.header.version)?;
    writeln!(
        out,
        "app     {}",
        l.header.app.as_deref().unwrap_or("(none)")
    )?;
    writeln!(out, "nodes   {}", l.tree.len())?;
    for (e, i) in &l.issues {
        if all || *e != Effect::Kept {
            writeln!(out, "{}  {i}", e.name())?;
        }
    }
    if kept > 0 && !all {
        writeln!(
            out,
            "kept    {kept} nodes with no descriptor (unknown types and categories), carried as read; --all lists them"
        )?;
    }
    if lossy > 0 {
        writeln!(
            out,
            "lossy   {lossy}: loading dropped or changed these; saving would lose them"
        )?;
    } else {
        writeln!(out, "ok")?;
    }
    Ok(code)
}

fn fmt(file: &str, write: bool, check: bool, out: &mut dyn Write) -> Done {
    let source = Source::parse(file);
    let text = read(&source)?;
    let l = load::load(&text).or_else(|e| fail(USAGE, format!("{}: {e}", source.label())))?;
    if l.lossy() {
        let first = l
            .issues
            .iter()
            .find(|(e, _)| *e == Effect::Lossy)
            .expect("lossy");
        return fail(
            REFUSED,
            format!(
                "{}: loading drops or changes content ({}), so it won't be rewritten; see `rhizome validate`",
                source.label(),
                first.1
            ),
        );
    }
    let canonical = l.canonical();
    if check {
        return if canonical == text {
            Ok(0)
        } else {
            fail(REFUSED, format!("{}: not canonical", source.label()))
        };
    }
    if !write {
        write!(out, "{canonical}")?;
        return Ok(0);
    }
    let Source::File(path) = &source else {
        return fail(USAGE, "--write needs a file on disk, not a git revision");
    };
    if canonical != text {
        write_atomically(path, &canonical).or_else(|m| fail(USAGE, m))?;
    }
    Ok(0)
}

/// A temp file beside the target, then a rename, so a failed write never leaves half a file.
fn write_atomically(path: &PathBuf, text: &str) -> Result<(), String> {
    let mut tmp = path.clone().into_os_string();
    tmp.push(".rhizome-fmt");
    let tmp = PathBuf::from(tmp);
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    std::fs::write(&tmp, text).map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}
