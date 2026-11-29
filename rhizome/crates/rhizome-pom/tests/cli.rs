//! The per-app CLI harness, in-process, on the Atlas test model and temp files.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use rhizome_core::IdSource;
use rhizome_pom::*;
use serde_json::{Value as Json, json};

#[allow(dead_code)]
#[path = "models/atlas.rs"]
mod atlas;
use atlas::Atlas;

struct Out {
    code: u8,
    out: String,
    err: String,
}

fn cli(args: &[&str], stdin: &str) -> Out {
    let mut argv = vec!["atlas"];
    argv.extend(args);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_pom::cli::run::<Atlas>(
        "atlas",
        argv.into_iter().map(Into::into),
        &mut stdin.as_bytes(),
        &mut out,
        &mut err,
    );
    Out {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

/// A file path in a folder of its own, under the system temp dir.
fn file(name: &str) -> String {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "rhizome-pom-cli-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_str().unwrap().to_string()
}

fn run_line(id: &str, payload: Json) -> String {
    json!({"run": {"id": id, "payload": payload}}).to_string()
}

fn add(parent: &str, ty: &str, name: &str) -> String {
    run_line(
        "node.add",
        json!({"parent": parent, "type": ty, "name": name}),
    )
}

fn script(lines: &[String]) -> String {
    lines.join("\n") + "\n"
}

fn new_file() -> String {
    let f = file("a.atlas");
    let o = cli(&["new", &f], "");
    assert_eq!(o.code, 0, "{}", o.err);
    f
}

fn rows(f: &str) -> Vec<Json> {
    let o = cli(&["read", f], "");
    assert_eq!(o.code, 0, "{}", o.err);
    let v: Json = serde_json::from_str(&o.out).unwrap();
    v["rows"].as_array().unwrap().clone()
}

fn paths(f: &str) -> Vec<String> {
    rows(f)
        .iter()
        .map(|r| r["path"].as_str().unwrap().to_string())
        .collect()
}

fn build() -> String {
    script(&[
        "# a campaign with a map and two layers".into(),
        add("/campaigns", "campaign", "west"),
        add("/campaigns/west", "map", "north"),
        add("/campaigns/west/north", "paper", "paper"),
        add("/campaigns/west/north", "terrain", "hills"),
        String::new(),
        run_line(
            "value.set",
            json!({"at": "/campaigns/west/north", "key": "map.size", "value": [1920, 1080]}),
        ),
    ])
}

#[test]
fn new_makes_a_file_and_refuses_to_replace_it() {
    let f = new_file();
    let before = fs::read(&f).unwrap();
    let o = cli(&["new", &f], "");
    assert_eq!(o.code, 2);
    assert!(o.err.contains("--force"), "{}", o.err);
    assert_eq!(fs::read(&f).unwrap(), before);
    let o = cli(&["apply", &f, "-"], &build());
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(cli(&["new", &f, "--force"], "").code, 0);
    assert!(!paths(&f).iter().any(|p| p.contains("west")));
}

#[test]
fn a_jsonl_build_reads_back() {
    let f = new_file();
    let o = cli(&["apply", &f, "-"], &build());
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("applied 5"), "{}", o.out);
    let p = paths(&f);
    for want in [
        "/campaigns/west",
        "/campaigns/west/north",
        "/campaigns/west/north/paper",
        "/campaigns/west/north/hills",
    ] {
        assert!(p.contains(&want.to_string()), "{want} in {p:?}");
    }
    let map = rows(&f)
        .into_iter()
        .find(|r| r["path"] == "/campaigns/west/north")
        .unwrap();
    assert_eq!(map["values"]["map.size"], json!([1920.0, 1080.0]));

    // read at a path narrows the rows to that subtree
    let o = cli(&["read", &f, "/campaigns/west/north"], "");
    let v: Json = serde_json::from_str(&o.out).unwrap();
    assert_eq!(v["rows"].as_array().unwrap().len(), 3);
    assert!(v["schema"].is_object());
    let o = cli(&["read", &f, "/campaigns/nowhere"], "");
    assert_eq!(o.code, 1);
    assert!(o.err.contains("no node at"));
}

#[test]
fn apply_reads_a_script_file() {
    let f = new_file();
    let s = file("build.jsonl");
    fs::write(&s, build()).unwrap();
    let o = cli(&["apply", &f, &s], "");
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(paths(&f).contains(&"/campaigns/west".to_string()));
    let o = cli(&["apply", &f, "/nowhere/script.jsonl"], "");
    assert_eq!(o.code, 2);
}

fn with_a_bad_third_line() -> String {
    script(&[
        add("/campaigns", "campaign", "east"),
        add("/campaigns/east", "map", "south"),
        // no such key on a map
        run_line(
            "value.set",
            json!({"at": "/campaigns/east/south", "key": "nope", "value": 1}),
        ),
        add("/campaigns/east/south", "terrain", "plains"),
    ])
}

#[test]
fn a_refusal_leaves_the_file_byte_for_byte() {
    let f = new_file();
    assert_eq!(cli(&["apply", &f, "-"], &build()).code, 0);
    let before = fs::read(&f).unwrap();
    let o = cli(&["apply", &f, "-"], &with_a_bad_third_line());
    assert_eq!(o.code, 1);
    assert!(o.err.contains("line 3: value.set:"), "{}", o.err);
    assert!(o.err.contains("unchanged"));
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn an_unknown_command_and_a_bad_line_refuse_too() {
    let f = new_file();
    let before = fs::read(&f).unwrap();
    let o = cli(
        &["apply", &f, "-"],
        &script(&[
            add("/campaigns", "campaign", "a"),
            run_line("no.such", json!({})),
        ]),
    );
    assert_eq!(o.code, 1);
    assert!(o.err.contains("line 2: no.such:"), "{}", o.err);
    let o = cli(&["apply", &f, "-"], "{not json\n");
    assert_eq!(o.code, 1);
    assert!(o.err.contains("line 1: not JSON"), "{}", o.err);
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn keep_going_saves_the_good_lines() {
    let f = new_file();
    let o = cli(
        &["apply", &f, "-", "--keep-going"],
        &with_a_bad_third_line(),
    );
    assert_eq!(o.code, 1, "refused lines still exit 1");
    assert!(o.err.contains("line 3: value.set:"), "{}", o.err);
    assert!(!o.err.contains("line 4"), "{}", o.err);
    assert!(o.out.contains("applied 3"));
    let p = paths(&f);
    assert!(
        p.contains(&"/campaigns/east/south/plains".to_string()),
        "{p:?}"
    );

    // all good under --keep-going exits 0
    let o = cli(
        &["apply", &f, "-", "--keep-going"],
        &add("/campaigns", "campaign", "ok"),
    );
    assert_eq!(o.code, 0, "{}", o.err);
}

#[test]
fn an_edit_line_is_refused() {
    let f = new_file();
    let before = fs::read(&f).unwrap();
    let edit = json!({"edit": {"label": "Raw", "ops": [
        {"op": "add", "parent": "/campaigns", "type": "campaign", "name": "x"}]}})
    .to_string();
    let o = cli(
        &["apply", &f, "-"],
        &script(&[add("/campaigns", "campaign", "a"), edit]),
    );
    assert_eq!(o.code, 1);
    assert!(o.err.contains("line 2:"), "{}", o.err);
    assert!(
        o.err.contains("raw edits aren't accepted over the CLI"),
        "{}",
        o.err
    );
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn run_runs_one_command() {
    let f = new_file();
    let o = cli(
        &[
            "run",
            &f,
            "node.add",
            r#"{"parent":"/campaigns","type":"campaign","name":"solo"}"#,
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(paths(&f).contains(&"/campaigns/solo".to_string()));

    let before = fs::read(&f).unwrap();
    let o = cli(&["run", &f, "node.add", "{}"], "");
    assert_eq!(o.code, 1);
    assert!(o.err.contains("node.add:"), "{}", o.err);
    assert_eq!(cli(&["run", &f, "node.add", "{oops"], "").code, 2);
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn commands_lists_what_can_run() {
    let f = new_file();
    let o = cli(&["commands", &f], "");
    assert_eq!(o.code, 0);
    assert!(o.out.contains("node.add"), "{}", o.out);
    let o = cli(
        &[
            "commands",
            &f,
            r#"{"parent":"/campaigns","type":"campaign","name":"a"}"#,
            "--json",
        ],
        "",
    );
    let v: Json = serde_json::from_str(&o.out).unwrap();
    let add = v
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "node.add")
        .unwrap();
    assert_eq!(add["enabled"], true);
    assert_eq!(add["label"], "New");
}

#[test]
fn usage_and_io_errors_exit_2() {
    assert_eq!(cli(&[], "").code, 2);
    assert_eq!(cli(&["bogus"], "").code, 2);
    let o = cli(&["read", &file("missing.atlas")], "");
    assert_eq!(o.code, 2);
    assert!(!o.err.is_empty());
    assert_eq!(cli(&["--help"], "").code, 0);
}

/// The steps of a fixture, in the fixture runner's shape.
fn steps() -> Vec<Json> {
    vec![
        json!({"run": {"id": "node.add", "payload": {"parent": "/campaigns", "type": "campaign", "name": "west"}}}),
        json!({"run": {"id": "node.add", "payload": {"parent": "/campaigns/west", "type": "map", "name": "north"}}}),
        json!({"run": {"id": "node.add", "payload": {"parent": "/campaigns/west/north", "type": "paper", "name": "paper"}}}),
        json!({"run": {"id": "node.add", "payload": {"parent": "/campaigns/west/north", "type": "terrain", "name": "hills", "preset": {"catalogue": "rocky"}}}}),
        json!({"run": {"id": "value.set", "payload": {"at": "/campaigns/west/north", "key": "map.size", "value": [1600, 900]}}}),
    ]
}

/// What a tree holds, without ids (which differ between runs): path, type and values.
fn shape(rows: &[Json]) -> Vec<(String, String, Json)> {
    rows.iter()
        .map(|r| {
            (
                r["path"].as_str().unwrap().into(),
                r["type"].as_str().unwrap().into(),
                r["values"].clone(),
            )
        })
        .collect()
}

#[test]
fn fixture_run_steps_as_jsonl_give_the_runners_tree() {
    // The fixture runner's way: a Pom on an in-memory store, each `run` step through the Host.
    let pom = Pom::<Atlas>::new(|| Box::new(MemoryStore::default()), IdSource::sequential).unwrap();
    pom.new_document().unwrap();
    for s in steps() {
        let r = &s["run"];
        pom.run(r["id"].as_str().unwrap(), &r["payload"], None)
            .unwrap();
    }
    let direct = serde_json::to_value(pom.view()).unwrap();

    // The same steps, written verbatim as JSONL lines.
    let f = new_file();
    let lines: Vec<String> = steps().iter().map(Json::to_string).collect();
    let o = cli(&["apply", &f, "-"], &script(&lines));
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(shape(direct["rows"].as_array().unwrap()), shape(&rows(&f)));
}
