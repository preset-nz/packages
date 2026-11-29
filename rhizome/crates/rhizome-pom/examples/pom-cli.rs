//! Dev binary over the test models: `pom-cli <synth|atlas> <verb> …`, the harness of
//! `rhizome_pom::cli` on each. Run with `--features cli`.

use std::ffi::OsString;
use std::process::ExitCode;

#[allow(dead_code)]
#[path = "../tests/models/atlas.rs"]
mod atlas;
#[allow(dead_code)]
#[path = "../tests/models/synth.rs"]
mod synth;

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
        Some("atlas") => {
            rhizome_pom::cli::run::<atlas::Atlas>("pom-cli atlas", args, stdin, stdout, stderr)
        }
        _ => {
            eprintln!("usage: pom-cli <synth|atlas> <new|run|apply|commands|set|read> …");
            2
        }
    };
    ExitCode::from(code)
}
