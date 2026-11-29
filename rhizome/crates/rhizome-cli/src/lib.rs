//! `rhizome`: the generic command line for any rhizome file, with no app in sight.
//!
//! ```text
//! rhizome tree     <file>                  every node: path, type, opaque marked
//! rhizome ls       <file> [path]           the children of a node (default /)
//! rhizome get      <file> <path>           one node: type, values, refs, orders, bindings
//! rhizome diff     <a> <b>                 the changeset from a to b
//! rhizome validate <file>                  the header and the load report
//! rhizome fmt      <file> [--write|--check]  the canonical text
//! ```
//!
//! Human output by default; `--json` (on any verb) for an agent. Exit codes follow
//! `rhizome-pom`'s harness: **0** done, **1** the answer is no (a `validate` that found a
//! lossy issue, a `fmt --check` that isn't canonical, a path with no node), **2** it couldn't
//! run (usage, a file that won't read, a file that isn't a rhizome file, git failing).
//! `validate` reports a file that isn't a rhizome file as 1: that is its answer.
//!
//! # No app model
//!
//! Every file loads against an empty registry, so every node type is unknown and decision
//! 29's opaque loading keeps it all: the nodes are shown as `opaque`, their values as the raw
//! JSON the file holds. Nothing is dropped, so `fmt` of a valid file is byte-stable. Story 7's
//! descriptor and story 8's plugin lookup replace [`load::registry`] and add names and
//! ranges; the verbs do not change.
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

mod diff;
pub mod load;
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
/// program name. Returns the exit code (0, 1 or 2).
pub fn run(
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
    match verbs::dispatch(&cli, stdout) {
        Ok(code) => code,
        Err(fail) => {
            let _ = writeln!(stderr, "{}", fail.message);
            fail.code
        }
    }
}
