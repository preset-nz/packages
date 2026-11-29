//! The per-app command line: one harness any object model gets for free (behind the `cli`
//! feature, so apps without a CLI don't build `clap`).
//!
//! ```text
//! <app> new   <file> [--force]
//! <app> run   <file> <command-id> [payload-json]
//! <app> apply <file> <script.jsonl | -> [--keep-going]
//! <app> commands <file> [payload-json] [--json]
//! <app> read  <file> [path]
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
use std::path::Path;
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};
use serde_json::{Value as Json, json};

use crate::{Error, Host, ObjectModel, Pom};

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
    /// Print the document as JSON
    Read {
        file: String,
        /// Only this node and what is under it
        path: Option<String>,
    },
}

/// The binary's entry: `main::<MyModel>("myapp")`.
pub fn main<M: ObjectModel>(app: &str) -> ExitCode
where
    M::Context: Default,
{
    ExitCode::from(run::<M>(
        app,
        std::env::args_os(),
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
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
    let cli = match Cli::command()
        .name(app.to_string())
        .try_get_matches_from(args)
        .and_then(|m| {
            <Cli as clap::FromArgMatches>::from_arg_matches(&m)
                .map_err(|e| e.format(&mut Cli::command()))
        }) {
        Ok(cli) => cli,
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
    let pom = match Pom::<M>::files() {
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
    dispatch(&pom, cli.verb, &mut io)
}

struct Io<'a> {
    stdin: &'a mut dyn BufRead,
    stdout: &'a mut dyn Write,
    stderr: &'a mut dyn Write,
}

/// Says why and returns the exit code.
fn say(io: &mut Io, code: u8, message: &str) -> u8 {
    let _ = writeln!(io.stderr, "{message}");
    code
}

fn dispatch(host: &dyn Host, verb: Verb, io: &mut Io) -> u8 {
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
