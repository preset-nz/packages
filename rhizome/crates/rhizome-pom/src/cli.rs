//! The per-app command line: one harness any object model gets for free (behind the `cli`
//! feature, so apps without a CLI don't build `clap`).
//!
//! ```text
//! <app> new   <file> [--force]
//! <app> run   <file> <command-id> [payload-json]
//! <app> apply <file> <script.jsonl | -> [--keep-going]
//! <app> commands <file> [payload-json] [--json]
//! <app> read  <file> [path]
//! <app> descriptor [-o <file>] [--app-version <text>]
//! <app> plugin build [-o <dir>] [--app-version <text>] [--zip]
//! <app> set   <file> <path>/<key>=<value>…
//! <app> <verb of its own> <file> [--set <path>/<key>=<value>]…
//! ```
//!
//! **Commands only** (decision 46). The harness drives the document through [`Host`], so a
//! CLI is a transport like any other: there is no way in for a raw `Op`.
//!
//! # JSONL
//!
//! A script line is exactly a workflow fixture's `run` step:
//!
//! ```text
//! {"run": {"id": "node.add", "payload": {"parent": "/campaigns", "type": "campaign", "name": "a"}}}
//! ```
//!
//! `payload` defaults to `{}`. Blank lines and lines starting with `#` are skipped (JSON
//! never starts with `#`, so a script can carry comments). Any other key than `run`
//! (`edit`, say) is refused: raw edits aren't accepted over the CLI, use commands.
//!
//! # All or nothing
//!
//! `apply` runs the script inside one gesture and saves once. The first refusal or bad line
//! cancels the gesture and exits 1 without saving, so the file stays byte for byte as it
//! was. With `--keep-going` every line runs and each refusal is reported; the gesture ends
//! and what succeeded is saved. It still exits 1 if any line was refused, so a caller
//! notices, even though the file did change.
//!
//! # `set` and the `--set` grammar
//!
//! `<node>/<key>=<value>`. The text is split at the first `=`; in what is left of it, the
//! last `/` divides the node from the value's key (a key may hold dots: `osc.pitch`), so a
//! value may hold `/` and `=` freely. A node part that starts with `/` is a rhizome path
//! (`/campaigns/west/north/map.size=[1920,1080]`). Any other node part is a name, which the
//! app's [`ObjectModel::resolve`] turns into nodes: none is refused with `no node named …;
//! use a path like /…` (the default, for a model without a resolver), more than one with the
//! matches listed. A name is the whole node part, so it may hold `/`.
//!
//! The value is read against the key's schema in the document: a float or int from decimal
//! text, a bool from `true` or `false`, text and a choice as written, and every structured
//! kind (`vec2`, `vec3`, `colour`, `floats`, `shaped`) as JSON. An unknown path or key and a
//! value that doesn't fit are refused with the node, the key and why; whether it is in range
//! is the object model's call, and its refusal is reported as it comes.
//!
//! All the assignments of one invocation run as one `values.set`: one edit, one undo step.
//! Any bad one refuses them all, before anything runs, and the file stays as it was.
//! [`parse_sets`] and [`apply_sets`] are public so a verb that takes `--set` can run the same
//! thing on an open document, in memory.
//!
//! # App verbs
//!
//! An app adds verbs next to these, and supplies the context its documents open with, through
//! [`main_with`] (or [`run_with`] in a test): a
//! `clap::Subcommand` enum `A` and a handler `FnOnce(&Pom<M>, A, &mut Io) -> Result<(), u8>`
//! (`Ok` is exit 0, `Err` the code). The first real one is `<app> render <file> --set …
//! -o out`. The verb's variant flattens [`Doc`] (the `<file>` and the repeatable `--set`),
//! and the handler's first line is `io.open(pom, &doc)?`, which opens the file and applies
//! the `--set`s with the same grammar and refusals as `set`, so they behave the same on
//! every verb. The `--set`s change the open document **in memory only**; the file is
//! written only if the verb saves. A bad `--set` exits before the handler's next line.
//! The handler reads with [`Pom::read`] and writes to `io.stdout`. Any edit it makes goes
//! through [`Host`] commands, like everything here (decision 46).
//!
//! App verbs are listed in `--help` after the harness's. One named like a harness verb
//! panics at startup, in release too.
//!
//! # The descriptor
//!
//! `descriptor` writes the plugin descriptor (`design/rhizome-tooling.md`): what a generic
//! tool needs to understand this app's files without the app. It is read off a fresh
//! document, so it can't drift from the code: `rhizome-plugin` (the descriptor's format, 1),
//! `app` ([`ObjectModel::EXTENSION`]), `name` ([`ObjectModel::NAME`]), `version`,
//! `categories`, `types` (core's [`Schema`], values in declaration order, with the labels,
//! descriptions and units the registry carries) and `commands` (id and label). Types come in
//! name order, categories and commands in declaration order, and nothing is time-stamped, so
//! the same build writes the same bytes. Written to stdout, or to `-o <file>`.
//!
//! The app's version isn't known to POM, so `version` is `null` unless the caller says it
//! with `--app-version <text>`. Commands carry no descriptions or payload schemas yet, so
//! none are written.
//!
//! # The plugin bundle
//!
//! `plugin build` writes `<app>.rhizome-plugin/` into `-o <dir>` (default: the current
//! folder), the bundle `rhizome plugin install` takes (`design/rhizome-tooling.md`):
//!
//! - `plugin.json`, the manifest: `rhizome-plugin` (1), `app` (the extension), `name`,
//!   `version` (null unless `--app-version`), `extensions` and `contents`;
//! - `descriptor.json`, byte for byte what `descriptor` writes;
//! - `AGENTS.md`, generated: how an agent builds and reads this app's files with `<app>`'s
//!   verbs (the harness's and the app's own, named and described as clap has them), the JSONL
//!   shape, the `--set` grammar, the commands and every node type with its values. It is
//!   the same for the same build.
//!
//! `--zip` also writes `<app>.rhizome-plugin.zip` beside the folder: stored entries under a
//! `<app>.rhizome-plugin/` folder, a fixed timestamp, so the same bundle zips to the same
//! bytes. Commands have no payload schemas yet, so `AGENTS.md` says so rather than
//! guessing. Only the three files are written; others already in the folder are left.
//!
//! # Output and exit codes
//!
//! Results go to stdout. Refusals and warnings go to stderr, one per line, as
//! `line 3: node.add: <the refusal>`; load issues in an opened file are `warning: <path>:
//! <message>`. Exit 0 is ok, 1 a refusal, 2 usage or I/O (including a file that won't open).
//!
//! `read` prints the [`View`](crate::View) as JSON. With a `path` the rows are narrowed to
//! that node and its descendants (the schema and the rest stay); a path with no node is a
//! refusal. `commands` prints a table, or JSON with `--json`.

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::error::ErrorKind;
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use serde_json::{Value as Json, json};

use rhizome_core::{CategorySchema, Schema, TypeSchema, Value, ValueKind, ValueSchema};
use serde::Serialize;

use crate::{Error, Host, ObjectModel, Pom, View};

mod plugin;
mod zipfile;

/// The exit codes.
const REFUSED: u8 = 1;
const USAGE: u8 = 2;

#[derive(Parser)]
#[command(about = "Build and inspect a document from the terminal: commands only")]
struct Cli {
    #[command(subcommand)]
    verb: Verb,
}

#[derive(Subcommand)]
enum Verb {
    /// Make a new document and save it
    New {
        file: String,
        /// Replace the file if it exists
        #[arg(long)]
        force: bool,
    },
    /// Open a document, run one command, save
    Run {
        file: String,
        /// The command's id, as `commands` lists it
        command: String,
        /// The command's payload as JSON (default `{}`)
        payload: Option<String>,
    },
    /// Run a JSONL script of commands in one gesture, all or nothing
    Apply {
        file: String,
        /// A JSONL file, or `-` for stdin
        script: String,
        /// Run every line, report each refusal, save what succeeded
        #[arg(long)]
        keep_going: bool,
    },
    /// List the commands and whether each can run now
    Commands {
        file: String,
        /// The payload to test them with (default `{}`)
        payload: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Set values: `<path>/<key>=<value>`, all in one edit or none
    Set {
        file: String,
        /// `/node/path/key=value`, or `Name/key=value` where the app resolves names
        #[arg(required = true)]
        assignments: Vec<String>,
    },
    /// Write the plugin descriptor: types, values, commands, for tools that don't have the app
    Descriptor {
        /// Write to this file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// The app's version, for the descriptor's `version` (null when not given)
        #[arg(long, value_name = "TEXT")]
        app_version: Option<String>,
    },
    /// Build this app's plugin bundle: descriptor, manifest and AGENTS.md
    Plugin {
        #[command(subcommand)]
        verb: PluginVerb,
    },
    /// Print the document as JSON
    Read {
        file: String,
        /// Only this node and what is under it
        path: Option<String>,
    },
}

#[derive(Subcommand)]
enum PluginVerb {
    /// Write <app>.rhizome-plugin/: plugin.json, descriptor.json, AGENTS.md
    Build {
        /// The folder to write the bundle into (default: the current folder)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// The app's version, for the manifest and the descriptor (null when not given)
        #[arg(long, value_name = "TEXT")]
        app_version: Option<String>,
        /// Also write <app>.rhizome-plugin.zip beside the folder
        #[arg(long)]
        zip: bool,
    },
}

/// The binary's entry: `main::<MyModel>("myapp")`.
pub fn main<M: ObjectModel>(app: &str) -> ExitCode
where
    M::Context: Default,
{
    main_with::<M, NoVerb>(
        app,
        || Ok(M::Context::default()),
        |_, verb, _| match verb {},
    )
}

/// The entry for an app that adds verbs of its own beside the harness's: see
/// [the module doc](self#app-verbs).
pub fn main_with<M: ObjectModel, A: Subcommand>(
    app: &str,
    context: impl FnOnce() -> Result<M::Context, String>,
    handler: impl FnOnce(&Pom<M>, A, &mut Io) -> Result<(), u8>,
) -> ExitCode {
    ExitCode::from(run_with::<M, A>(
        app,
        std::env::args_os(),
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
        context,
        handler,
    ))
}

/// The harness with its streams passed in, so a test calls it in-process. `args` starts with
/// the program name, as `std::env::args_os` does. Returns the exit code (0, 1 or 2).
pub fn run<M: ObjectModel>(
    app: &str,
    args: impl IntoIterator<Item = OsString>,
    stdin: &mut dyn BufRead,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8
where
    M::Context: Default,
{
    run_with::<M, NoVerb>(
        app,
        args,
        stdin,
        stdout,
        stderr,
        || Ok(M::Context::default()),
        |_, verb, _| match verb {},
    )
}

/// [`run`] with the app's verbs `A` and the `handler` that runs one. The handler is called
/// only for an app verb, after clap has parsed it; `Ok` is exit 0 and `Err(code)` the code.
///
/// `context` builds the [`ObjectModel::Context`] every document is opened with (decision 52),
/// for a model whose kinds depend on one: Oblique's come from its sidecar. It is called at
/// most once, and only when a verb needs a document, after the command line parsed: `--help`
/// and a usage error never call it, so an expensive context costs nothing there. `Err` is
/// the reason, printed to stderr with exit 2. A model that wants `Default` writes
/// `|| Ok(Default::default())`, or uses [`run`].
///
/// # Panics
///
/// When one of `A`'s verbs has the name of a harness verb, on every start, so the clash can
/// never ship.
pub fn run_with<M: ObjectModel, A: Subcommand>(
    app: &str,
    args: impl IntoIterator<Item = OsString>,
    stdin: &mut dyn BufRead,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    context: impl FnOnce() -> Result<M::Context, String>,
    handler: impl FnOnce(&Pom<M>, A, &mut Io) -> Result<(), u8>,
) -> u8 {
    let describe = |c: &clap::Command| {
        let about = c.get_about().map(|a| a.to_string()).unwrap_or_default();
        (
            c.get_name().to_string(),
            about.trim_end_matches('.').to_string(),
        )
    };
    let harness_verbs: Vec<plugin::VerbInfo> =
        Cli::command().get_subcommands().map(describe).collect();
    let app_verbs: Vec<plugin::VerbInfo> = A::augment_subcommands(clap::Command::new(""))
        .get_subcommands()
        .map(describe)
        .collect();
    let own: Vec<String> = Cli::command()
        .get_subcommands()
        .map(|c| c.get_name().to_string())
        .collect();
    for c in A::augment_subcommands(clap::Command::new("")).get_subcommands() {
        assert!(
            !own.iter().any(|n| n == c.get_name()),
            "app verb `{}` clashes with a harness verb; rename it",
            c.get_name()
        );
    }
    // augmenting also takes the enum's own doc comment as the program's `about`: keep ours
    let base = Cli::command().name(app.to_string());
    let about = base.get_about().cloned();
    let mut command = A::augment_subcommands(base);
    if let Some(about) = about {
        command = command.about(about);
    }
    let parsed = command
        .try_get_matches_from(args)
        .and_then(|m| {
            let app_verb = m
                .subcommand_name()
                .is_some_and(|n| !own.iter().any(|o| o == n));
            if app_verb {
                A::from_arg_matches(&m).map(Parsed::App)
            } else {
                Cli::from_arg_matches(&m).map(|c| Parsed::Harness(c.verb))
            }
        })
        .map_err(|e| e.format(&mut Cli::command()));
    let parsed = match parsed {
        Ok(p) => p,
        Err(e) => {
            let help = matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion);
            let _ = if help {
                write!(stdout, "{e}")
            } else {
                write!(stderr, "{e}")
            };
            return if help { 0 } else { USAGE };
        }
    };
    let cx = match context() {
        Ok(cx) => cx,
        Err(e) => {
            let _ = writeln!(stderr, "{e}");
            return USAGE;
        }
    };
    let pom = match Pom::<M>::files_in(Arc::new(cx)) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(stderr, "{e}");
            return USAGE;
        }
    };
    let mut io = Io {
        stdin,
        stdout,
        stderr,
    };
    match parsed {
        Parsed::Harness(verb) => {
            let verbs = Verbs {
                cli: app,
                harness: &harness_verbs,
                own: &app_verbs,
            };
            dispatch(&pom, M::NAME, &verbs, verb, &mut io)
        }
        Parsed::App(verb) => handler(&pom, verb, &mut io).map_or_else(|code| code, |()| 0),
    }
}

enum Parsed<A> {
    Harness(Verb),
    App(A),
}

/// The app's verbs when it has none. Empty: it adds no subcommand and parses nothing.
#[derive(Subcommand)]
pub enum NoVerb {}

/// The file and `--set`s every app verb that works on a document takes. Flatten it into the
/// verb's variant and call [`Io::open`] first thing:
///
/// ```ignore
/// #[derive(clap::Subcommand)]
/// enum Extra {
///     /// Count nodes
///     Count(#[command(flatten)] Doc),
/// }
/// ```
#[derive(Args, Clone, Debug)]
pub struct Doc {
    /// The document
    pub file: PathBuf,
    /// Set a value in memory before the verb runs; the file is never changed.
    /// `/node/path/key=value`, or `Name/key=value` where the app resolves names
    #[arg(long = "set", value_name = "PATH/KEY=VALUE")]
    pub sets: Vec<String>,
}

/// The streams an app verb writes to: results to `stdout`, refusals and warnings to
/// `stderr`, one per line.
pub struct Io<'a> {
    pub stdin: &'a mut dyn BufRead,
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
}

impl Io<'_> {
    /// Opens the document `doc` names and applies its `--set`s to it **in memory only**, as
    /// `set` would (one `values.set`, all or nothing, so one undo step). The file is never
    /// written unless the verb saves. `Err` is the exit code, with the reason already on
    /// stderr: a malformed `--set` is 2, a file that won't open is 2, a refused `--set` is 1.
    pub fn open(&mut self, host: &dyn Host, doc: &Doc) -> Result<(), u8> {
        let sets = parse_sets(&doc.sets).map_err(|m| say(self, USAGE, &m))?;
        open(host, &doc.file.to_string_lossy(), self)?;
        if let Err(refusals) = apply_sets(host, &sets) {
            for r in &refusals {
                let _ = writeln!(self.stderr, "{r}");
            }
            let _ = writeln!(self.stderr, "nothing ran: a --set was refused");
            return Err(REFUSED);
        }
        Ok(())
    }
}

/// Says why and returns the exit code.
fn say(io: &mut Io, code: u8, message: &str) -> u8 {
    let _ = writeln!(io.stderr, "{message}");
    code
}

/// What `plugin build` needs to say about the command line itself.
struct Verbs<'a> {
    /// The program's name as the app gave it to `main`.
    cli: &'a str,
    harness: &'a [plugin::VerbInfo],
    own: &'a [plugin::VerbInfo],
}

fn dispatch(host: &dyn Host, name: &str, verbs: &Verbs, verb: Verb, io: &mut Io) -> u8 {
    match verb {
        Verb::New { file, force } => {
            let path = Path::new(&file);
            if path.exists() && !force {
                return say(
                    io,
                    USAGE,
                    &format!("{file} exists; use --force to replace it"),
                );
            }
            if let Err(e) = host.new_document().and_then(|_| host.save_as(path)) {
                return say(io, USAGE, &e.to_string());
            }
            let _ = writeln!(io.stdout, "created {file}");
            0
        }
        Verb::Run {
            file,
            command,
            payload,
        } => {
            let payload = match parse_payload(payload.as_deref()) {
                Ok(p) => p,
                Err(m) => return say(io, USAGE, &m),
            };
            if let Err(code) = open(host, &file, io) {
                return code;
            }
            if let Err(e) = host.run(&command, &payload, None) {
                return say(io, REFUSED, &format!("{command}: {e}"));
            }
            save(host, &file, io).unwrap_or_else(|code| code)
        }
        Verb::Apply {
            file,
            script,
            keep_going,
        } => apply(host, &file, &script, keep_going, io),
        Verb::Commands {
            file,
            payload,
            json,
        } => {
            let payload = match parse_payload(payload.as_deref()) {
                Ok(p) => p,
                Err(m) => return say(io, USAGE, &m),
            };
            if let Err(code) = open(host, &file, io) {
                return code;
            }
            let list = host.commands(&payload);
            if json {
                let _ = writeln!(
                    io.stdout,
                    "{}",
                    serde_json::to_string_pretty(&list).unwrap()
                );
            } else {
                let width = list.iter().map(|c| c.id.len()).max().unwrap_or(0);
                for c in list {
                    let _ = writeln!(
                        io.stdout,
                        "{:<width$}  {:<3}  {}",
                        c.id,
                        if c.enabled { "on" } else { "off" },
                        c.label
                    );
                }
            }
            0
        }
        Verb::Set { file, assignments } => {
            let sets = match parse_sets(&assignments) {
                Ok(s) => s,
                Err(m) => return say(io, USAGE, &m),
            };
            if let Err(code) = open(host, &file, io) {
                return code;
            }
            if let Err(refusals) = apply_sets(host, &sets) {
                for r in &refusals {
                    let _ = writeln!(io.stderr, "{r}");
                }
                let _ = writeln!(io.stderr, "nothing saved: {file} is unchanged");
                return REFUSED;
            }
            if let Err(code) = save(host, &file, io) {
                return code;
            }
            let _ = writeln!(io.stdout, "set {} value(s) in {file}", sets.len());
            0
        }
        Verb::Descriptor {
            output,
            app_version,
        } => {
            if let Err(e) = host.new_document() {
                return say(io, USAGE, &e.to_string());
            }
            let text = descriptor_text(&descriptor(host, name, app_version));
            match output {
                None => {
                    let _ = write!(io.stdout, "{text}");
                }
                Some(path) => {
                    if let Err(e) = std::fs::write(&path, text) {
                        return say(io, USAGE, &format!("{}: {e}", path.display()));
                    }
                    let _ = writeln!(io.stdout, "wrote {}", path.display());
                }
            }
            0
        }
        Verb::Plugin { verb } => match verb {
            PluginVerb::Build {
                output,
                app_version,
                zip,
            } => {
                if let Err(e) = host.new_document() {
                    return say(io, USAGE, &e.to_string());
                }
                let d = descriptor(host, name, app_version);
                build_plugin(&d, verbs, output.as_deref(), zip, io)
            }
        },
        Verb::Read { file, path } => {
            if let Err(code) = open(host, &file, io) {
                return code;
            }
            let mut view = serde_json::to_value(host.view()).expect("a view is JSON");
            if let Some(path) = path {
                let under = format!("{}/", path.trim_end_matches('/'));
                let rows = view["rows"].as_array_mut().expect("rows");
                rows.retain(|r| {
                    let p = r["path"].as_str().unwrap_or_default();
                    path == "/" || p == path || p.starts_with(&under)
                });
                if rows.is_empty() {
                    return say(io, REFUSED, &format!("no node at {path}"));
                }
            }
            let _ = writeln!(
                io.stdout,
                "{}",
                serde_json::to_string_pretty(&view).unwrap()
            );
            0
        }
    }
}

/// The plugin descriptor's fields, in the order they are written.
#[derive(Serialize)]
struct Descriptor<'a> {
    #[serde(rename = "rhizome-plugin")]
    plugin: u32,
    app: &'a str,
    name: &'a str,
    version: Option<String>,
    categories: Vec<CategorySchema>,
    types: Vec<TypeSchema>,
    commands: Vec<DescribedCommand>,
}

#[derive(Serialize)]
struct DescribedCommand {
    id: String,
    label: String,
}

/// The descriptor of the document `host` has open.
fn descriptor<'a>(host: &'a dyn Host, name: &'a str, version: Option<String>) -> Descriptor<'a> {
    let Schema { categories, types } = host.view().schema;
    let commands = host
        .commands(&json!({}))
        .into_iter()
        .map(|c| DescribedCommand {
            id: c.id,
            label: c.label,
        })
        .collect();
    Descriptor {
        plugin: 1,
        app: host.extension(),
        name,
        version,
        categories,
        types,
        commands,
    }
}

/// The descriptor as written: pretty JSON, one final newline.
fn descriptor_text(d: &Descriptor) -> String {
    serde_json::to_string_pretty(d).expect("a descriptor is JSON") + "\n"
}

/// Writes `<dir>/<app>.rhizome-plugin/` (and with `zip` its `.zip`), saying what it wrote.
fn build_plugin(
    d: &Descriptor,
    verbs: &Verbs,
    output: Option<&Path>,
    zip: bool,
    io: &mut Io,
) -> u8 {
    let parent = output.unwrap_or(Path::new("."));
    let folder = parent.join(format!("{}.rhizome-plugin", d.app));
    let files = [
        ("plugin.json", plugin::manifest(d)),
        (plugin::DESCRIPTOR, descriptor_text(d)),
        (
            plugin::AGENTS,
            plugin::agents_md(d, verbs.cli, verbs.harness, verbs.own),
        ),
    ];
    if let Err(e) = std::fs::create_dir_all(&folder) {
        return say(io, USAGE, &format!("{}: {e}", folder.display()));
    }
    for (file, text) in &files {
        if let Err(e) = std::fs::write(folder.join(file), text) {
            return say(io, USAGE, &format!("{}: {e}", folder.join(file).display()));
        }
    }
    let _ = writeln!(io.stdout, "wrote {}", folder.display());
    if zip {
        let target = parent.join(format!("{}.rhizome-plugin.zip", d.app));
        let prefix = format!("{}.rhizome-plugin", d.app);
        let bytes = zipfile::zip_folder(&folder, &prefix).and_then(|b| std::fs::write(&target, b));
        if let Err(e) = bytes {
            return say(io, USAGE, &format!("{}: {e}", target.display()));
        }
        let _ = writeln!(io.stdout, "wrote {}", target.display());
    }
    0
}

fn parse_payload(text: Option<&str>) -> Result<Json, String> {
    match text {
        None => Ok(json!({})),
        Some(t) => serde_json::from_str(t).map_err(|e| format!("payload isn't JSON: {e}")),
    }
}

/// Opens `file`, printing what the load couldn't take as written as warnings. A file that
/// won't open is exit 2.
fn open(host: &dyn Host, file: &str, io: &mut Io) -> Result<(), u8> {
    match host.open(Path::new(file)) {
        Ok((issues, _)) => {
            for i in issues {
                let _ = writeln!(io.stderr, "warning: {}: {}", i.path, i.message);
            }
            Ok(())
        }
        Err(e) => Err(say(io, USAGE, &e.to_string())),
    }
}

fn save(host: &dyn Host, file: &str, io: &mut Io) -> Result<u8, u8> {
    host.save_as(Path::new(file))
        .map_err(|e| say(io, USAGE, &e.to_string()))?;
    Ok(0)
}

/// What a script line asks for.
enum Step {
    Run { id: String, payload: Json },
    Skip,
}

/// Reads one line. `Err` is the refusal's text.
fn parse_line(line: &str) -> Result<Step, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(Step::Skip);
    }
    let v: Json = serde_json::from_str(line).map_err(|e| format!("not JSON: {e}"))?;
    let Some(obj) = v.as_object() else {
        return Err("a line is an object: {\"run\": {\"id\": …, \"payload\": …}}".into());
    };
    if obj.contains_key("edit") {
        return Err(
            "raw edits aren't accepted over the CLI; use commands (decision 46: every edit goes through the object model)"
                .into(),
        );
    }
    if let Some(other) = obj.keys().find(|k| *k != "run") {
        return Err(format!(
            "`{other}` isn't a step; the only step is `run`, and edits go through commands"
        ));
    }
    let Some(run) = obj.get("run").and_then(Json::as_object) else {
        return Err("a line is {\"run\": {\"id\": …, \"payload\": …}}".into());
    };
    if let Some(other) = run.keys().find(|k| *k != "id" && *k != "payload") {
        return Err(format!(
            "`run` has no `{other}`; it takes `id` and `payload`"
        ));
    }
    let Some(id) = run.get("id").and_then(Json::as_str) else {
        return Err("`run` needs a string `id`".into());
    };
    Ok(Step::Run {
        id: id.to_string(),
        payload: run.get("payload").cloned().unwrap_or_else(|| json!({})),
    })
}

fn apply(host: &dyn Host, file: &str, script: &str, keep_going: bool, io: &mut Io) -> u8 {
    let mut text = String::new();
    let read = if script == "-" {
        io.stdin.read_to_string(&mut text)
    } else {
        std::fs::read_to_string(script).map(|t| {
            text = t;
            0
        })
    };
    if let Err(e) = read {
        return say(io, USAGE, &format!("couldn't read {script}: {e}"));
    }
    if let Err(code) = open(host, file, io) {
        return code;
    }
    let token = match host.begin("Apply script") {
        Ok((t, _)) => t,
        Err(e) => return say(io, USAGE, &e.to_string()),
    };
    let (mut ran, mut refused) = (0usize, 0usize);
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let outcome = match parse_line(line) {
            Ok(Step::Skip) => continue,
            Ok(Step::Run { id, payload }) => host
                .run(&id, &payload, None)
                .map(|_| ())
                .map_err(|e: Error| format!("{id}: {e}")),
            Err(m) => Err(m),
        };
        match outcome {
            Ok(()) => ran += 1,
            Err(m) => {
                refused += 1;
                let _ = writeln!(io.stderr, "line {n}: {m}");
                if !keep_going {
                    // the file was never written: it is exactly as it was
                    let _ = host.cancel(token);
                    let _ = writeln!(io.stderr, "nothing saved: {file} is unchanged");
                    return REFUSED;
                }
            }
        }
    }
    if let Err(e) = host.end(token) {
        return say(io, USAGE, &e.to_string());
    }
    if ran > 0
        && let Err(code) = save(host, file, io)
    {
        return code;
    }
    let _ = writeln!(io.stdout, "applied {ran} command(s) to {file}");
    if refused > 0 {
        let _ = writeln!(io.stderr, "{refused} line(s) refused");
        return REFUSED;
    }
    0
}

/// One `--set`, read from its text and not yet looked up: the node part as typed (a path or
/// a name), the value's key and the value's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set {
    pub node: String,
    pub key: String,
    pub value: String,
}

impl std::str::FromStr for Set {
    type Err = String;

    /// `<node>/<key>=<value>`; see the module doc.
    fn from_str(text: &str) -> Result<Set, String> {
        let bad = |why: &str| format!("{text}: {why}; write <path>/<key>=<value>");
        let (left, value) = text.split_once('=').ok_or_else(|| bad("no `=`"))?;
        let (node, key) = left
            .rsplit_once('/')
            .ok_or_else(|| bad("no `/` before the key"))?;
        if key.is_empty() {
            return Err(bad("no key after the last `/`"));
        }
        // `/key=1` is the root's value
        let node = if node.is_empty() { "/" } else { node };
        Ok(Set {
            node: node.to_string(),
            key: key.to_string(),
            value: value.to_string(),
        })
    }
}

/// Reads every assignment, or says which one is malformed (a usage error, not a refusal).
pub fn parse_sets<S: AsRef<str>>(args: &[S]) -> Result<Vec<Set>, String> {
    args.iter().map(|a| a.as_ref().parse()).collect()
}

/// The value as JSON, read against its kind. `Err` is why not.
fn read_value(spec: &ValueSchema, text: &str) -> Result<Json, String> {
    let json = match spec.kind {
        ValueKind::Bool => match text {
            "true" => Json::Bool(true),
            "false" => Json::Bool(false),
            _ => return Err(format!("`{text}` isn't a bool; write true or false")),
        },
        ValueKind::Int => text
            .trim()
            .parse::<i64>()
            .map(Json::from)
            .map_err(|_| format!("`{text}` isn't a whole number"))?,
        ValueKind::Float => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .and_then(serde_json::Number::from_f64)
            .map(Json::Number)
            .ok_or_else(|| format!("`{text}` isn't a number"))?,
        ValueKind::Text => Json::String(text.to_string()),
        ValueKind::Choice => {
            if !spec.choices.is_empty() && !spec.choices.iter().any(|c| c == text) {
                return Err(format!("`{text}` isn't one of {}", spec.choices.join(", ")));
            }
            Json::String(text.to_string())
        }
        ValueKind::Vec2 | ValueKind::Vec3 | ValueKind::Colour | ValueKind::Floats => {
            let shape = match spec.kind {
                ValueKind::Vec2 => "JSON like [1920, 1080]".to_string(),
                ValueKind::Vec3 => "JSON like [1, 2, 3]".to_string(),
                ValueKind::Colour => "JSON like [r, g, b, a], each 0 to 1".to_string(),
                _ => "a JSON list of numbers".to_string(),
            };
            let j: Json =
                serde_json::from_str(text).map_err(|_| format!("`{text}` isn't {shape}"))?;
            if Value::from_json(spec.kind, &j).is_none() {
                return Err(format!("`{text}` isn't {shape}"));
            }
            j
        }
        ValueKind::Shaped => {
            serde_json::from_str(text).map_err(|e| format!("`{text}` isn't JSON: {e}"))?
        }
    };
    Ok(json)
}

/// The node a set means: a path, or a name through the app's resolver.
fn locate(host: &dyn Host, view: &View, node: &str) -> Result<String, String> {
    if node.starts_with('/') {
        let known = node == "/" || view.rows.iter().any(|r| r.path.as_str() == node);
        return if known {
            Ok(node.to_string())
        } else {
            Err(format!("no node at {node}"))
        };
    }
    match host.resolve(node).as_slice() {
        [] => Err(format!("no node named {node}; use a path like /…")),
        [one] => Ok(one.clone()),
        many => Err(format!(
            "{node} is ambiguous; it could be {}",
            many.join(", ")
        )),
    }
}

/// The schema's values of the node at `path`, with its type's name.
fn values_of<'a>(
    schema: &'a Schema,
    view: &'a View,
    path: &str,
) -> Option<(&'a str, &'a [ValueSchema])> {
    let row = view.rows.iter().find(|r| r.path.as_str() == path)?;
    let ty = schema.types.iter().find(|t| t.name == row.type_name)?;
    Some((&ty.name, &ty.values))
}

/// Runs the sets as one `values.set` on the open document: one edit, all or nothing. Every
/// set is looked up and read first; if any is bad nothing runs and `Err` lists each
/// refusal, one line each, as `<node>/<key>: why`. A refusal from `values.set` itself (a
/// value out of range, say) comes back the same way and leaves the document unchanged. An
/// empty list does nothing.
pub fn apply_sets(host: &dyn Host, sets: &[Set]) -> Result<(), Vec<String>> {
    if sets.is_empty() {
        return Ok(());
    }
    let view = host.view();
    let mut changes = Vec::new();
    let mut refusals = Vec::new();
    for set in sets {
        let fail = |why: String| format!("{}/{}: {why}", set.node.trim_end_matches('/'), set.key);
        let outcome = locate(host, &view, &set.node).and_then(|at| {
            let (ty, values) =
                values_of(&view.schema, &view, &at).ok_or_else(|| format!("{at} has no values"))?;
            let spec = values.iter().find(|v| v.key == set.key).ok_or_else(|| {
                let keys: Vec<&str> = values.iter().map(|v| v.key.as_str()).collect();
                format!(
                    "{at} ({ty}) has no value `{}`; it has {}",
                    set.key,
                    keys.join(", ")
                )
            })?;
            let value = read_value(spec, &set.value)?;
            Ok(json!({"at": at, "key": set.key, "value": value}))
        });
        match outcome {
            Ok(change) => changes.push(change),
            Err(why) => refusals.push(fail(why)),
        }
    }
    if !refusals.is_empty() {
        return Err(refusals);
    }
    host.run("values.set", &json!({"changes": changes}), None)
        .map(|_| ())
        .map_err(|e| vec![format!("values.set: {e}")])
}
