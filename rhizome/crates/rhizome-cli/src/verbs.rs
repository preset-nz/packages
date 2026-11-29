//! The verbs: parsing, and one function each.

use std::io::Write;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use rhizome_core::{Node, Path, Role, ValueSchema, row};
use serde_json::{Value as Json, json};

use crate::descriptor::{self, Descriptor};
use crate::diff;
use crate::load::{self, Effect, LoadError, Loaded, Lookup, Origin};
use crate::plugins::{self, InstallError, Plugins};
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
    /// An app's descriptor (`<app> descriptor`): its types load as real nodes, with names,
    /// ranges and defaults. Used by tree, ls, get, validate and diff
    #[arg(long, global = true, value_name = "FILE")]
    descriptor: Option<PathBuf>,
    /// Don't look for the file's descriptor in the installed plugins (opaque unless
    /// --descriptor is given)
    #[arg(long, global = true)]
    no_plugins: bool,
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
    /// What a descriptor declares: types, values, commands
    Schema {
        /// A descriptor file, as `<app> descriptor` writes it
        descriptor: PathBuf,
    },
    /// Installed plugins: install one, list them, find where they live
    Plugin {
        #[command(subcommand)]
        verb: PluginVerb,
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

#[derive(Subcommand)]
enum PluginVerb {
    /// Install a plugin bundle (a folder, or its .zip) for its app. One version per app: the
    /// newest wins
    Install {
        /// `<app>.rhizome-plugin/` or `<app>.rhizome-plugin.zip`, as `<app> plugin build` writes
        bundle: PathBuf,
        /// Replace the installed plugin even when it is newer than this one
        #[arg(long)]
        force: bool,
    },
    /// The installed plugins: app, name, version, folder
    List,
    /// Where plugins are installed, or with an app, where that app's plugin is
    Path {
        /// An app id (a file extension); exits 1 if it has no installed plugin
        app: Option<String>,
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

/// Reads a descriptor file.
fn read_descriptor(path: &PathBuf) -> Result<Descriptor, Fail> {
    let text = std::fs::read_to_string(path)
        .or_else(|e| fail(USAGE, format!("{}: {e}", path.display())))?;
    Descriptor::parse(&text).or_else(|m| fail(USAGE, format!("{}: {m}", path.display())))
}

/// Runs the parsed command line. `plugins` is the folder plugins are installed in.
pub fn dispatch(cli: &Cli, plugins: &std::path::Path, out: &mut dyn Write) -> Done {
    let json = cli.json;
    match &cli.verb {
        Verb::Schema { descriptor } => return schema(&read_descriptor(descriptor)?, json, out),
        Verb::Plugin { verb } => return plugin(verb, &Plugins::new(plugins), json, out),
        _ => {}
    }
    let lookup = match &cli.descriptor {
        Some(path) => Lookup::given(read_descriptor(path)?),
        None if cli.no_plugins => Lookup::none(),
        None => Lookup::installed(plugins),
    };
    let d = &lookup;
    match &cli.verb {
        Verb::Tree { file } => tree(&open(&Source::parse(file), d)?, json, out),
        Verb::Ls { file, path } => ls(&open(&Source::parse(file), d)?, path.as_deref(), json, out),
        Verb::Get { file, path } => get(&open(&Source::parse(file), d)?, path, json, out),
        Verb::Diff { a, b } => diff_files(a, b, d, json, out),
        Verb::Validate { file, all } => validate(file, d, *all, json, out),
        Verb::Fmt { file, write, check } => fmt(file, *write, *check, out),
        Verb::Schema { .. } | Verb::Plugin { .. } => unreachable!("handled above"),
    }
}

fn read(source: &Source) -> Result<String, Fail> {
    source.read().or_else(|m| fail(USAGE, m))
}

fn open(source: &Source, lookup: &Lookup) -> Result<Loaded, Fail> {
    let text = read(source)?;
    let ext = load::extension_of(source.path());
    load::load(&text, ext.as_deref(), lookup)
        .or_else(|e| fail(USAGE, format!("{}: {e}", source.label())))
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
    let descriptor = l.descriptor.as_ref().map(|u| &u.descriptor);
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
    // a node of a type the descriptor declares: its values resolved (defaults filled in), which
    // are stored, and the schema they were read against
    let declared: Option<&[ValueSchema]> = descriptor
        .filter(|_| role(node) == Role::Node)
        .and_then(|d| d.types.iter().find(|t| t.name == node.type_name()))
        .map(|t| t.values.as_slice());
    if let Some(values) = declared {
        let r = row(node);
        o.insert("values".into(), json!(r.values));
        o.insert("set".into(), json!(r.set));
        o.insert("schema".into(), json!(values));
    }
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
    match declared {
        Some(specs) => known_values(out, specs, &doc["values"], &doc["set"])?,
        None => section(out, "values", &doc["values"])?,
    }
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

/// A declared node's values in declaration order: the value, a `(default)` mark where nothing
/// is stored, then what the schema says about it.
fn known_values(
    out: &mut dyn Write,
    specs: &[ValueSchema],
    values: &Json,
    set: &Json,
) -> Result<(), std::io::Error> {
    if specs.is_empty() {
        return Ok(());
    }
    writeln!(out, "  values")?;
    let stored = |k: &str| set.as_array().is_some_and(|s| s.iter().any(|x| x == k));
    for v in specs {
        let now = &values[&v.key];
        let unit = v
            .unit
            .as_deref()
            .map(|u| format!(" {u}"))
            .unwrap_or_default();
        let mark = if stored(&v.key) { "" } else { "  (default)" };
        let mut about = Vec::new();
        about.extend(v.label.clone());
        about.push(descriptor::describe(v));
        if stored(&v.key) {
            about.push(format!("default {}", v.default));
        }
        writeln!(
            out,
            "    {}  {now}{unit}{mark}  [{}]",
            v.key,
            about.join("; ")
        )?;
    }
    Ok(())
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

fn diff_files(a: &str, b: &str, lookup: &Lookup, json: bool, out: &mut dyn Write) -> Done {
    let (sa, sb) = (Source::parse(a), Source::parse(b));
    let (ra, rb) = (
        sa.resolved(&sb).or_else(|m| fail(USAGE, m))?,
        sb.resolved(&sa).or_else(|m| fail(USAGE, m))?,
    );
    let (la, lb) = (open(&ra, lookup)?, open(&rb, lookup)?);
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

fn validate(file: &str, lookup: &Lookup, all: bool, json: bool, out: &mut dyn Write) -> Done {
    let source = Source::parse(file);
    let text = read(&source)?;
    let ext = load::extension_of(source.path());
    let l = match load::load(&text, ext.as_deref(), lookup) {
        Ok(l) => l,
        // the descriptor is for another app: that is a usage error, not a verdict on the file
        Err(e @ LoadError::Descriptor(_)) => {
            return fail(USAGE, format!("{}: {e}", source.label()));
        }
        Err(e) => {
            if json {
                let doc = json!({"ok": false, "error": e.to_string()});
                writeln!(out, "{}", serde_json::to_string_pretty(&doc).expect("json"))?;
            }
            return fail(REFUSED, format!("{}: {e}", source.label()));
        }
    };
    let descriptor = l.descriptor.as_ref();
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
            "descriptor": descriptor.map(|u| &u.descriptor.app),
            "descriptor_from": descriptor.map(|u| match &u.from {
                Origin::Given => json!("--descriptor"),
                Origin::Plugin(p) => json!({"plugin": p}),
            }),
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
    match descriptor {
        Some(u) => {
            let from = match &u.from {
                Origin::Given => "--descriptor".to_string(),
                Origin::Plugin(p) => format!("installed plugin {}", p.display()),
            };
            writeln!(
                out,
                "descriptor  {} ({}), from {from}",
                u.descriptor.app, u.descriptor.name
            )?;
        }
        None => writeln!(out, "descriptor  none, every type opaque")?,
    }
    writeln!(out, "nodes   {}", l.tree.len())?;
    for (e, i) in &l.issues {
        if all || *e != Effect::Kept {
            writeln!(out, "{}  {i}", e.name())?;
        }
    }
    if kept > 0 && !all {
        writeln!(
            out,
            "kept    {kept} nodes {} (unknown types and categories), carried as read; --all lists them",
            if descriptor.is_some() {
                "the descriptor doesn't declare"
            } else {
                "with no descriptor"
            }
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
    let l = load::load(&text, None, &Lookup::none())
        .or_else(|e| fail(USAGE, format!("{}: {e}", source.label())))?;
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

/// `rhizome schema`: what a descriptor declares, to read; `--json` writes it back normalised.
fn schema(d: &Descriptor, json: bool, out: &mut dyn Write) -> Done {
    if json {
        writeln!(out, "{}", serde_json::to_string_pretty(d).expect("json"))?;
        return Ok(0);
    }
    let version = d
        .version
        .as_deref()
        .map(|v| format!(" {v}"))
        .unwrap_or_default();
    writeln!(
        out,
        "{}  {}{version}  (descriptor format {})",
        d.app, d.name, d.plugin
    )?;
    if !d.categories.is_empty() {
        writeln!(out, "categories")?;
        for c in &d.categories {
            writeln!(
                out,
                "  {}  {}",
                c.name,
                json!(c.origin).as_str().unwrap_or("")
            )?;
        }
    }
    writeln!(out, "types")?;
    for t in &d.types {
        let mut head = format!("  {}", t.name);
        if let Some(label) = &t.label {
            head.push_str(&format!("  \"{label}\""));
        }
        if let Some(summary) = &t.summary {
            head.push_str(&format!("  {summary}"));
        }
        writeln!(out, "{head}")?;
        let facts = [
            ("in", t.categories.as_slice()),
            ("refs", t.refs.as_slice()),
            ("slots", t.slots.as_slice()),
        ];
        for (name, list) in facts {
            if !list.is_empty() {
                writeln!(out, "    {name}  {}", list.join(", "))?;
            }
        }
        for v in &t.values {
            writeln!(out, "    {}", value_line(v))?;
        }
        if let Some(b) = &t.bindable {
            writeln!(out, "    bindable, carrying")?;
            for v in b {
                writeln!(out, "      {}", value_line(v))?;
            }
        }
    }
    if !d.commands.is_empty() {
        writeln!(out, "commands")?;
        let width = d.commands.iter().map(|c| c.id.len()).max().unwrap_or(0);
        for c in &d.commands {
            writeln!(out, "  {:<width$}  {}", c.id, c.label)?;
        }
    }
    Ok(0)
}

/// `key  float 0..1 Hz  default 0.5  "Label"`
fn value_line(v: &ValueSchema) -> String {
    let mut s = format!(
        "{}  {}  default {}",
        v.key,
        descriptor::describe(v),
        v.default
    );
    if let Some(label) = &v.label {
        s.push_str(&format!("  \"{label}\""));
    }
    s
}

/// `rhizome plugin install | list | path`.
fn plugin(verb: &PluginVerb, plugins: &Plugins, json: bool, out: &mut dyn Write) -> Done {
    match verb {
        PluginVerb::Install { bundle, force } => {
            let done = plugins.install(bundle, *force).or_else(|e| {
                fail(
                    match e {
                        InstallError::Older { .. } => REFUSED,
                        InstallError::Bad(_) => USAGE,
                    },
                    e.to_string(),
                )
            })?;
            let b = &done.bundle;
            let version = b.version.as_deref().unwrap_or("no version");
            if json {
                let doc = json!({
                    "app": b.app, "name": b.name, "version": b.version, "path": b.path,
                    "replaced": done.replaced.as_ref().map(|r| json!({"version": r})),
                });
                writeln!(out, "{}", serde_json::to_string_pretty(&doc).expect("json"))?;
            } else {
                let was = match &done.replaced {
                    None => String::new(),
                    Some(v) => format!(", replacing {}", v.as_deref().unwrap_or("no version")),
                };
                writeln!(
                    out,
                    "installed {} ({version}) at {}{was}",
                    b.app,
                    b.path.display()
                )?;
            }
            Ok(0)
        }
        PluginVerb::List => {
            let all = plugins.list();
            if json {
                let rows: Vec<Json> = all
                    .iter()
                    .map(|b| json!({"app": b.app, "name": b.name, "version": b.version, "path": b.path}))
                    .collect();
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&rows).expect("json")
                )?;
            } else if all.is_empty() {
                writeln!(out, "no plugins installed in {}", plugins.dir().display())?;
            } else {
                let w = |f: fn(&plugins::Bundle) -> usize| all.iter().map(f).max().unwrap_or(0);
                let (wa, wn) = (w(|b| b.app.len()), w(|b| b.name.len()));
                for b in &all {
                    writeln!(
                        out,
                        "{:<wa$}  {:<wn$}  {:<10}  {}",
                        b.app,
                        b.name,
                        b.version.as_deref().unwrap_or("-"),
                        b.path.display()
                    )?;
                }
            }
            Ok(0)
        }
        PluginVerb::Path { app } => match app {
            None => {
                writeln!(out, "{}", plugins.dir().display())?;
                Ok(0)
            }
            Some(app) => match plugins.find(app) {
                Some(b) => {
                    writeln!(out, "{}", b.path.display())?;
                    Ok(0)
                }
                None => fail(
                    REFUSED,
                    format!(
                        "no plugin installed for `{app}` in {}",
                        plugins.dir().display()
                    ),
                ),
            },
        },
    }
}
