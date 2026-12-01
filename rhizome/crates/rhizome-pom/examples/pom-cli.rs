//! Dev binary over the test models: `pom-cli <synth|atlas> <verb> …`, the harness of
//! `rhizome_pom::cli` on each. Run with `--features cli`.

use std::ffi::OsString;
use std::process::ExitCode;

use rhizome_pom::cli::{Doc, Io};
use rhizome_pom::{Pom, cli};

#[allow(dead_code)]
#[path = "../tests/models/atlas.rs"]
mod atlas;
#[allow(dead_code)]
#[path = "../tests/models/synth.rs"]
mod synth;

/// A toy app verb on Atlas, to show the shape: it reads the open document, `--set`s included.
#[derive(clap::Subcommand)]
enum Extra {
    /// Count the nodes and print each map's size
    Count(#[command(flatten)] Doc),
}

fn extra(pom: &Pom<atlas::Atlas>, verb: Extra, io: &mut Io) -> Result<(), u8> {
    let Extra::Count(doc) = verb;
    io.open(pom, &doc)?;
    let (nodes, sizes) = pom.read(|d| {
        let sizes: Vec<_> = d
            .tree()
            .nodes()
            .into_iter()
            .filter_map(|n| n.get(atlas::SIZE).map(|s| (n.path().to_string(), s)))
            .collect();
        (d.tree().len(), sizes)
    });
    let _ = writeln!(io.stdout, "{nodes} nodes");
    for (path, [w, h]) in sizes {
        let _ = writeln!(io.stdout, "{path} size {w}x{h}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args: Vec<OsString> = std::env::args_os().collect();
    let model = (args.len() > 1).then(|| args.remove(1));
    let model = model.as_deref().and_then(|m| m.to_str());
    let (stdin, stdout, stderr) = (
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    let code = match model {
        Some("synth") => {
            rhizome_pom::cli::run::<synth::Synth>("pom-cli synth", args, stdin, stdout, stderr)
        }
        Some("atlas") => cli::run_with::<atlas::Atlas, Extra>(
            "pom-cli atlas",
            args,
            stdin,
            stdout,
            stderr,
            || Ok(()),
            extra,
        ),
        _ => {
            eprintln!("usage: pom-cli <synth|atlas> <new|run|apply|commands|set|read|count> …");
            2
        }
    };
    ExitCode::from(code)
}
