//! `rhizome`: the generic command line for any rhizome file, with no app in sight.
//!
//! ```text
//! rhizome tree     <file>                  every node: path, type, opaque marked
//! rhizome ls       <file> [path]           the children of a node (default /)
//! rhizome get      <file> <path>           one node: type, values, refs, orders, bindings
//! rhizome diff     <a> <b>                 the changeset from a to b
//! rhizome validate <file>                  the header and the load report
//! rhizome fmt      <file> [--write|--check]  the canonical text
//! rhizome schema   <descriptor>            what an app's descriptor declares
//! rhizome plugin install <bundle> [--force]  install a plugin bundle (folder or .zip)
//! rhizome plugin list                      the installed plugins
//! rhizome plugin path [app]                where plugins live, or one app's plugin
//! ```
//!
//! Human output by default; `--json` (on any verb) for an agent. Exit codes follow
//! `rhizome-pom`'s harness: **0** done, **1** the answer is no (a `validate` that found a
//! lossy issue, a `fmt --check` that isn't canonical, a path with no node), **2** it couldn't
//! run (usage, a file that won't read, a file that isn't a rhizome file, git failing).
//! `validate` reports a file that isn't a rhizome file as 1: that is its answer.
//!
//! # No app model, or a descriptor
//!
//! By default every file loads against an empty registry, so every node type is unknown and
//! decision 29's opaque loading keeps it all: the nodes are shown as `opaque`, their values as
//! the raw JSON the file holds. Nothing is dropped, so `fmt` of a valid file is byte-stable.
//!
//! `--descriptor <file>` (on `tree`, `ls`, `get`, `validate` and `diff`) takes the file an
//! app's `<app> descriptor` wrote. The types it declares load as real nodes, checked for shape
//! and range (a value out of range is clamped, which `validate` reports as lossy) but not
//! against the app's own rules, which are code. `get` then shows each value with its label,
//! range and default, an unset one as `(default)`. A descriptor for another app than the
//! file's header (or, with no `"app"`, its extension) names is refused, exit 2. See
//! [`descriptor`].
//!
//! # Installed plugins
//!
//! With no `--descriptor`, a file's descriptor is the one in the plugin installed for its app
//! (the header's `"app"`, else the extension): `rhizome plugin install <bundle>` puts a
//! bundle, as `<app> plugin build` writes it, in the plugins folder, and every verb that
//! reads a file finds it there. `--no-plugins` turns that off. `validate` says which
//! descriptor it used. One version per app: installing replaces the old one, and refuses to
//! replace a newer one without `--force`. The folder is [`plugins::plugins_dir`]
//! (`RHIZOME_PLUGINS_DIR` overrides it); [`plugins::Plugins`] is the lookup the viewer and
//! other tools use. `plugin path` prints the folder, or one app's plugin. See [`plugins`].
//!
//! # Files and git
//!
//! A file argument is a path, or `git:<rev>:<path>` for that file at a revision (read with
//! `git show`, the path relative to the current directory). `diff` also takes `git:<rev>`
//! alone, meaning the other argument's path at that revision. See [`source`].
//!
//! # What writes
//!
//! Only `fmt --write` writes, and only the file it read, only when its text changes, and
//! never when loading dropped or changed anything (the file would lose data; run `validate`).

pub mod descriptor;
mod diff;
pub mod load;
pub mod plugins;
pub mod source;
mod verbs;

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};

use verbs::Cli;

/// The binary's entry.
pub fn main() -> ExitCode {
    ExitCode::from(run(
        std::env::args_os(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ))
}

/// The CLI with its streams passed in, so a test calls it in-process. `args` starts with the
/// program name. Returns the exit code (0, 1 or 2). Plugins are looked up in
/// [`plugins::plugins_dir`].
pub fn run(
    args: impl IntoIterator<Item = OsString>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    run_in(&plugins::plugins_dir(), args, stdout, stderr)
}

/// [`run`] with the folder plugins are installed in named, so a test never touches the real
/// one.
pub fn run_in(
    plugins: &std::path::Path,
    args: impl IntoIterator<Item = OsString>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let help = matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion);
            let e = e.format(&mut Cli::command());
            let _ = if help {
                write!(stdout, "{e}")
            } else {
                write!(stderr, "{e}")
            };
            return if help { 0 } else { verbs::USAGE };
        }
    };
    match verbs::dispatch(&cli, plugins, stdout) {
        Ok(code) => code,
        Err(fail) => {
            let _ = writeln!(stderr, "{}", fail.message);
            fail.code
        }
    }
}
