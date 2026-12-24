//! The per-app CLI harness, in-process, on the Atlas test model and temp files.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use rhizome_core::{Changeset, IdSource, NodeType, Origin, Path, Tree};
use rhizome_pom::*;
use serde_json::{Value as Json, json};

#[allow(dead_code)]
#[path = "models/atlas.rs"]
mod atlas;
use atlas::Atlas;
#[allow(dead_code)]
#[path = "models/synth.rs"]
mod synth;
use synth::Synth;

struct Out {
    code: u8,
    out: String,
    err: String,
}

fn cli(args: &[&str], stdin: &str) -> Out {
    cli_on::<Atlas>(args, stdin)
}

fn cli_on<M: ObjectModel>(args: &[&str], stdin: &str) -> Out
where
    M::Context: Default,
{
    let mut argv = vec!["atlas"];
    argv.extend(args);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_pom::cli::run::<M>(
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

/// A new folder of its own under the system temp dir, removed with everything in it on
/// drop, also when the test fails.
struct TempDir(PathBuf);

impl std::ops::Deref for TempDir {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dir() -> TempDir {
    static N: AtomicUsize = AtomicUsize::new(0);
    loop {
        let d = std::env::temp_dir().join(format!(
            "rhizome-pom-cli-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        // `create_dir` refuses a folder that's there, so drop only removes what was made here.
        match fs::create_dir(&d) {
            Ok(()) => return TempDir(d),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => panic!("{}: {e}", d.display()),
        }
    }
}

/// A file path in a temp folder of its own; the folder goes when this does.
struct TempFile {
    path: String,
    _dir: TempDir,
}

impl std::ops::Deref for TempFile {
    type Target = str;

    fn deref(&self) -> &str {
        &self.path
    }
}

impl AsRef<std::path::Path> for TempFile {
    fn as_ref(&self) -> &std::path::Path {
        self.path.as_ref()
    }
}

impl std::fmt::Display for TempFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.path)
    }
}

fn file(name: &str) -> TempFile {
    let dir = dir();
    let path = dir.join(name).to_str().unwrap().to_string();
    TempFile { path, _dir: dir }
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

fn new_file() -> TempFile {
    let f = file("a.atlas");
    let o = cli(&["new", &f], "");
    assert_eq!(o.code, 0, "{}", o.err);
    let text = std::fs::read_to_string(&f).unwrap();
    assert_eq!(
        rhizome_core::header(&text).unwrap().app.as_deref(),
        Some("atlas"),
        "a file the CLI saves names its app"
    );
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

// ---- set ----

/// A map with a terrain, in a file.
fn with_a_map() -> TempFile {
    let f = new_file();
    let o = cli(&["apply", &f, "-"], &build());
    assert_eq!(o.code, 0, "{}", o.err);
    f
}

fn value(f: &str, path: &str, key: &str) -> Json {
    rows(f).into_iter().find(|r| r["path"] == path).unwrap()["values"][key].clone()
}

#[test]
fn set_a_float_style_value_and_a_vector_by_path() {
    let f = with_a_map();
    let o = cli(
        &[
            "set",
            &f,
            "/campaigns/west/north/hills/terrain.seed=42",
            "/campaigns/west/north/map.size=[1024, 768]",
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("set 2 value(s)"), "{}", o.out);
    assert_eq!(
        value(&f, "/campaigns/west/north/hills", "terrain.seed"),
        json!(42)
    );
    assert_eq!(
        value(&f, "/campaigns/west/north", "map.size"),
        json!([1024.0, 768.0])
    );
}

#[test]
fn a_float_with_a_dotted_key_and_a_bool() {
    // Atlas has no plain float; Synth's `osc.pitch` is one, and its key holds a dot
    let f = file("a.synth");
    assert_eq!(cli_on::<Synth>(&["new", &f], "").code, 0);
    let add = run_line(
        "node.add",
        json!({"parent": "/voices", "type": "osc", "name": "o"}),
    );
    assert_eq!(
        cli_on::<Synth>(&["apply", &f, "-"], &script(&[add])).code,
        0
    );
    let o = cli_on::<Synth>(
        &[
            "set",
            &f,
            "/voices/o/osc.pitch=-7.5",
            "/voices/o/osc.on=true",
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let o = cli_on::<Synth>(&["read", &f], "");
    let v: Json = serde_json::from_str(&o.out).unwrap();
    let row = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"] == "/voices/o")
        .unwrap();
    assert_eq!(row["values"]["osc.pitch"], json!(-7.5));
    assert_eq!(row["values"]["osc.on"], json!(true));
    // out of range (-24..=24) is the object model's refusal
    let o = cli_on::<Synth>(&["set", &f, "/voices/o/osc.pitch=99"], "");
    assert_eq!(o.code, 1);
    assert!(o.err.contains("values.set:"), "{}", o.err);
    assert_eq!(
        cli_on::<Synth>(&["set", &f, "/voices/o/osc.pitch=nan"], "").code,
        1
    );
}

#[test]
fn text_is_taken_as_written_even_with_slashes_and_equals() {
    let f = with_a_map();
    let o = cli(&["set", &f, "/themes/p/palette.fill=a/b=c"], "");
    // no such node: refused, and the grammar still found the key
    assert_eq!(o.code, 1);
    assert!(
        o.err
            .contains("/themes/p/palette.fill: no node at /themes/p"),
        "{}",
        o.err
    );
    let o = cli(
        &[
            "run",
            &f,
            "node.add",
            r#"{"parent":"/themes","type":"palette","name":"p"}"#,
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let o = cli(&["set", &f, "/themes/p/palette.fill=a/b=c"], "");
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(value(&f, "/themes/p", "palette.fill"), json!("a/b=c"));
}

#[test]
fn several_sets_are_one_edit() {
    // in memory, so the undo steps can be counted
    let pom = Pom::<Atlas>::new(|| Box::new(MemoryStore::default()), IdSource::sequential).unwrap();
    pom.new_document().unwrap();
    for l in build().lines().filter(|l| l.starts_with('{')) {
        let v: Json = serde_json::from_str(l).unwrap();
        pom.run(v["run"]["id"].as_str().unwrap(), &v["run"]["payload"], None)
            .unwrap();
    }
    let steps = |p: &Pom<Atlas>| p.read(|d| d.tree().history_len());
    let before = steps(&pom);
    let sets = rhizome_pom::cli::parse_sets(&[
        "/campaigns/west/north/map.size=[10, 20]",
        "/campaigns/west/north/hills/terrain.seed=5",
    ])
    .unwrap();
    rhizome_pom::cli::apply_sets(&pom, &sets).unwrap();
    assert_eq!(steps(&pom), before + 1, "one edit for both");
    assert_eq!(pom.status().undo.as_deref(), Some("Set Values"));
}

#[test]
fn a_bad_set_refuses_the_whole_batch_and_the_file_is_untouched() {
    let f = with_a_map();
    let before = fs::read(&f).unwrap();
    let o = cli(
        &[
            "set",
            &f,
            "/campaigns/west/north/hills/terrain.seed=5",
            "/campaigns/west/north/hills/nope=1",
            "/campaigns/west/north/hills/terrain.seed=high",
            "/campaigns/west/ghost/terrain.seed=1",
        ],
        "",
    );
    assert_eq!(o.code, 1);
    // each refusal names the node, the key and why
    assert!(o.err.contains("/campaigns/west/north/hills/nope: /campaigns/west/north/hills (terrain) has no value `nope`; it has terrain.seed"), "{}", o.err);
    assert!(
        o.err
            .contains("/campaigns/west/north/hills/terrain.seed: `high` isn't a whole number"),
        "{}",
        o.err
    );
    assert!(
        o.err
            .contains("/campaigns/west/ghost/terrain.seed: no node at /campaigns/west/ghost"),
        "{}",
        o.err
    );
    assert!(o.err.contains("unchanged"), "{}", o.err);
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn a_value_that_doesnt_fit_its_kind_is_refused() {
    let f = with_a_map();
    let before = fs::read(&f).unwrap();
    for bad in [
        "/campaigns/west/north/map.size=1920",
        "/campaigns/west/north/map.size=[1, 2, 3]",
        "/campaigns/west/north/map.size=big",
    ] {
        let o = cli(&["set", &f, bad], "");
        assert_eq!(o.code, 1, "{bad}");
        assert!(o.err.contains("map.size: `"), "{}", o.err);
        assert!(o.err.contains("JSON like [1920, 1080]"), "{}", o.err);
    }
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn the_object_models_own_refusal_leaves_the_file_unchanged() {
    // terrain.seed is 0..=999: reads as an int, so values.set refuses it
    let f = with_a_map();
    let before = fs::read(&f).unwrap();
    let o = cli(
        &[
            "set",
            &f,
            "/campaigns/west/north/map.size=[5, 5]",
            "/campaigns/west/north/hills/terrain.seed=5000",
        ],
        "",
    );
    assert_eq!(o.code, 1);
    assert!(o.err.contains("values.set:"), "{}", o.err);
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn malformed_assignments_are_usage_errors() {
    let f = with_a_map();
    let before = fs::read(&f).unwrap();
    for bad in ["/campaigns/west/north/map.size", "map.size=1", "/a/=1"] {
        assert_eq!(cli(&["set", &f, bad], "").code, 2, "{bad}");
    }
    assert_eq!(cli(&["set", &f], "").code, 2, "needs an assignment");
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn a_name_is_refused_without_a_resolver() {
    let f = with_a_map();
    let o = cli(&["set", &f, "hills/terrain.seed=5"], "");
    assert_eq!(o.code, 1);
    assert!(
        o.err.contains("no node named hills; use a path like /"),
        "{}",
        o.err
    );
}

/// A model whose people see labels: a layer's name is its `label` value, and may hold `/`.
struct Layers;

impl ObjectModel for Layers {
    const NAME: &'static str = "Layers";
    const EXTENSION: &'static str = "layers";
    type Projection = ();
    type Context = ();

    fn kinds(k: &mut Kinds, _: &()) {
        k.category("layers", Origin::Loaded);
        k.kind(
            NodeType::new("layer")
                .in_categories(&["layers"])
                .text("label", "")
                .float("layer.opacity", 0.0..=1.0, 1.0)
                .bool("layer.on", true),
        );
    }

    fn resolve(tree: &Tree, name: &str) -> Vec<Path> {
        tree.nodes()
            .iter()
            .filter(|n| n.type_name() == "layer")
            .filter(|n| n.value("label").is_some_and(|v| v.to_json() == json!(name)))
            .map(|n| n.path())
            .collect()
    }
}

fn layers_file() -> TempFile {
    let f = file("a.layers");
    assert_eq!(cli_on::<Layers>(&["new", &f], "").code, 0);
    let lines: Vec<String> = [
        ("l1", "Sky"),
        ("l2", "Growth/JPEG Corrupt"),
        ("l3", "Twin"),
        ("l4", "Twin"),
    ]
    .iter()
    .flat_map(|(id, label)| {
        [
            run_line(
                "node.add",
                json!({"parent": "/layers", "type": "layer", "name": id}),
            ),
            run_line(
                "value.set",
                json!({"at": format!("/layers/{id}"), "key": "label", "value": label}),
            ),
        ]
    })
    .collect();
    let o = cli_on::<Layers>(&["apply", &f, "-"], &script(&lines));
    assert_eq!(o.code, 0, "{}", o.err);
    f
}

#[test]
fn the_name_hook_resolves_one_match() {
    let f = layers_file();
    let o = cli_on::<Layers>(
        &[
            "set",
            &f,
            "Growth/JPEG Corrupt/layer.opacity=0.25",
            "Sky/layer.on=false",
            "/layers/l3/layer.opacity=0.5",
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let o = cli_on::<Layers>(&["read", &f], "");
    let v: Json = serde_json::from_str(&o.out).unwrap();
    let row = |p: &str| {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["path"] == p)
            .unwrap()["values"]
            .clone()
    };
    assert_eq!(row("/layers/l2")["layer.opacity"], json!(0.25));
    assert_eq!(row("/layers/l1")["layer.on"], json!(false));
    assert_eq!(row("/layers/l3")["layer.opacity"], json!(0.5));
}

#[test]
fn the_name_hook_refuses_no_match_and_ambiguous() {
    let f = layers_file();
    let before = fs::read(&f).unwrap();
    let o = cli_on::<Layers>(&["set", &f, "Moon/layer.opacity=0.5"], "");
    assert_eq!(o.code, 1);
    assert!(
        o.err.contains("no node named Moon; use a path like /"),
        "{}",
        o.err
    );
    let o = cli_on::<Layers>(
        &["set", &f, "Sky/layer.opacity=0.5", "Twin/layer.opacity=0.5"],
        "",
    );
    assert_eq!(o.code, 1);
    assert!(
        o.err
            .contains("Twin is ambiguous; it could be /layers/l3, /layers/l4"),
        "{}",
        o.err
    );
    assert_eq!(
        fs::read(&f).unwrap(),
        before,
        "Sky was fine, the batch still refused"
    );
}

// ---- app verbs ----

use rhizome_pom::cli::{Doc, Io};

/// The toy verbs an app might add.
#[derive(clap::Subcommand)]
enum Extra {
    /// Print the first map's size
    Size(#[command(flatten)] Doc),
}

fn extra(pom: &Pom<Atlas>, verb: Extra, io: &mut Io) -> Result<(), u8> {
    let Extra::Size(doc) = verb;
    io.open(pom, &doc)?;
    let size = pom.read(|d| {
        d.tree()
            .at("/campaigns/west/north")
            .and_then(|n| n.get(atlas::SIZE))
    });
    writeln!(io.stdout, "size {size:?}").unwrap();
    Ok(())
}

fn cli_extra(args: &[&str]) -> Out {
    let mut argv = vec!["atlas"];
    argv.extend(args);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_pom::cli::run_with::<Atlas, Extra>(
        "atlas",
        argv.into_iter().map(Into::into),
        &mut "".as_bytes(),
        &mut out,
        &mut err,
        || Ok(()),
        extra,
    );
    Out {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn built() -> TempFile {
    let f = new_file();
    assert_eq!(cli(&["apply", &f, "-"], &build()).code, 0);
    f
}

#[test]
fn an_app_verb_runs_on_the_opened_file() {
    let f = built();
    let o = cli_extra(&["size", &f]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(o.out, "size Some([1920.0, 1080.0])\n");
}

#[test]
fn set_reaches_an_app_verb_and_the_file_is_untouched() {
    let f = built();
    let before = fs::read(&f).unwrap();
    let o = cli_extra(&[
        "size",
        &f,
        "--set",
        "/campaigns/west/north/map.size=[800,450]",
    ]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(o.out, "size Some([800.0, 450.0])\n");
    assert_eq!(fs::read(&f).unwrap(), before, "in memory only");
    let o = cli_extra(&["size", &f]);
    assert_eq!(o.out, "size Some([1920.0, 1080.0])\n");
}

#[test]
fn a_bad_set_stops_an_app_verb_before_it_runs() {
    let f = built();
    let before = fs::read(&f).unwrap();
    let o = cli_extra(&["size", &f, "--set", "/nope/map.size=[1,1]"]);
    assert_eq!(o.code, 1);
    assert_eq!(o.out, "");
    assert!(o.err.contains("no node at /nope"), "{}", o.err);
    let o = cli_extra(&["size", &f, "--set", "no equals"]);
    assert_eq!(o.code, 2, "a malformed --set is usage");
    assert_eq!(o.out, "");
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn the_harness_verbs_still_work_beside_app_verbs() {
    let f = file("b.atlas");
    assert_eq!(cli_extra(&["new", &f]).code, 0);
    let o = cli_extra(&["set", &f, "/campaigns/x=1"]);
    assert_eq!(o.code, 1);
    assert_eq!(cli_extra(&["read", &f]).code, 0);
    assert_eq!(cli_extra(&["nonsense", &f]).code, 2);
}

#[test]
fn help_lists_app_verbs_beside_the_harness_verbs() {
    let o = cli_extra(&["--help"]);
    assert_eq!(o.code, 0);
    for verb in ["new", "apply", "read", "size"] {
        assert!(o.out.contains(verb), "{}", o.out);
    }
    assert!(o.out.contains("Print the first map's size"), "{}", o.out);
    assert!(
        o.out.contains("Build and inspect a document"),
        "the program's about is the harness's: {}",
        o.out
    );
}

#[derive(clap::Subcommand)]
enum Clash {
    /// Collides with the harness's `read`
    Read(#[command(flatten)] Doc),
}

#[test]
#[should_panic(expected = "clashes with a harness verb")]
fn an_app_verb_named_like_a_harness_verb_panics() {
    rhizome_pom::cli::run_with::<Atlas, Clash>(
        "atlas",
        ["atlas", "--help"].map(Into::into),
        &mut "".as_bytes(),
        &mut Vec::new(),
        &mut Vec::new(),
        || Ok(()),
        |_, _, _| Ok(()),
    );
}

// ---- the descriptor ----

/// Compares `text` with `tests/golden/<name>`; `RHIZOME_BLESS=1` rewrites it instead. The
/// descriptor is the contract `rhizome-cli` reads (its tests read these same files), so a
/// change in what it writes must be seen and blessed.
fn golden(name: &str, text: &str) {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("RHIZOME_BLESS").is_some() {
        fs::write(&file, text).expect("write golden");
        return;
    }
    let expected = fs::read_to_string(&file)
        .unwrap_or_else(|_| panic!("no golden {name}; run `just bless` and read it"));
    assert_eq!(expected, text, "{name} differs from its golden");
}

#[test]
fn descriptor_of_atlas_is_pinned() {
    let o = cli(&["descriptor"], "");
    assert_eq!(o.code, 0, "{}", o.err);
    golden("descriptor-atlas.json", &o.out);
}

#[test]
fn descriptor_of_synth_is_pinned() {
    let o = cli_on::<Synth>(&["descriptor"], "");
    assert_eq!(o.code, 0, "{}", o.err);
    golden("descriptor-synth.json", &o.out);
}

#[test]
fn a_descriptor_names_its_app_and_is_deterministic() {
    let a = cli(&["descriptor"], "");
    let b = cli(&["descriptor"], "");
    assert_eq!(a.out, b.out, "no timestamps, a stable order");
    let d: Json = serde_json::from_str(&a.out).unwrap();
    assert_eq!(d["rhizome-plugin"], 1);
    assert_eq!(d["app"], "atlas", "the extension, not the name");
    assert_eq!(d["name"], "Atlas");
    assert_eq!(
        d["version"],
        Json::Null,
        "POM doesn't know the app's version"
    );
    let names: Vec<&str> = d["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "types in name order");
    let ids: Vec<&str> = d["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(
        ids.contains(&"node.add") && ids.contains(&"value.set"),
        "{ids:?}"
    );
}

#[test]
fn descriptor_takes_the_app_version_and_writes_to_a_file() {
    let out = file("descriptor.json");
    let o = cli(&["descriptor", "-o", &out, "--app-version", "0.4.0"], "");
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.starts_with("wrote "), "{}", o.out);
    let d: Json = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(d["version"], "0.4.0");
    assert_eq!(d["app"], "atlas");
}

// ---- the plugin bundle ----

/// `plugin build` of Atlas with the toy app verb, into a fresh folder; returns that folder.
fn build_atlas(extra_args: &[&str]) -> (TempDir, Out) {
    let into = dir();
    let mut args = vec!["plugin", "build", "-o", into.to_str().unwrap()];
    args.extend(extra_args);
    let mut argv = vec!["atlas"];
    argv.extend(args);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_pom::cli::run_with::<Atlas, Extra>(
        "atlas",
        argv.into_iter().map(Into::into),
        &mut "".as_bytes(),
        &mut out,
        &mut err,
        || Ok(()),
        extra,
    );
    (
        into,
        Out {
            code,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
        },
    )
}

#[test]
fn plugin_build_writes_the_manifest_the_descriptor_and_agents_md() {
    let (into, o) = build_atlas(&["--app-version", "0.4.0"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let bundle = into.join("atlas.rhizome-plugin");
    let mut names: Vec<_> = fs::read_dir(&bundle)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["AGENTS.md", "descriptor.json", "plugin.json"]);
    assert!(!into.join("atlas.rhizome-plugin.zip").exists(), "no --zip");

    let manifest: Json =
        serde_json::from_str(&fs::read_to_string(bundle.join("plugin.json")).unwrap()).unwrap();
    assert_eq!(
        manifest,
        json!({
            "rhizome-plugin": 1, "app": "atlas", "name": "Atlas", "version": "0.4.0",
            "extensions": ["atlas"], "contents": ["descriptor.json", "AGENTS.md"],
        })
    );
    // the manifest's fields are written in a fixed order
    let text = fs::read_to_string(bundle.join("plugin.json")).unwrap();
    assert!(text.starts_with("{\n  \"rhizome-plugin\": 1,\n  \"app\": \"atlas\",\n  \"name\""));

    // descriptor.json is exactly what `descriptor` writes
    let d = cli(&["descriptor", "--app-version", "0.4.0"], "");
    assert_eq!(
        fs::read_to_string(bundle.join("descriptor.json")).unwrap(),
        d.out
    );
}

#[test]
fn plugin_build_is_deterministic_and_unversioned_by_default() {
    let (a, _) = build_atlas(&[]);
    let (b, _) = build_atlas(&["--zip"]);
    for f in ["plugin.json", "descriptor.json", "AGENTS.md"] {
        assert_eq!(
            fs::read(a.join("atlas.rhizome-plugin").join(f)).unwrap(),
            fs::read(b.join("atlas.rhizome-plugin").join(f)).unwrap(),
            "{f}"
        );
    }
    let m: Json = serde_json::from_str(
        &fs::read_to_string(a.join("atlas.rhizome-plugin/plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(m["version"], Json::Null);
    let (c, _) = build_atlas(&["--zip"]);
    assert_eq!(
        fs::read(b.join("atlas.rhizome-plugin.zip")).unwrap(),
        fs::read(c.join("atlas.rhizome-plugin.zip")).unwrap(),
        "the same bundle zips to the same bytes"
    );
}

#[test]
fn atlas_agents_md_is_pinned() {
    let (into, o) = build_atlas(&[]);
    assert_eq!(o.code, 0, "{}", o.err);
    let text = fs::read_to_string(into.join("atlas.rhizome-plugin/AGENTS.md")).unwrap();
    golden("AGENTS-atlas.md", &text);
}

#[test]
fn agents_md_names_nothing_the_model_did_not() {
    // the same template on another model: its words, none of Atlas's
    let into = dir();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_pom::cli::run::<Synth>(
        "synth",
        ["synth", "plugin", "build", "-o", into.to_str().unwrap()].map(Into::into),
        &mut "".as_bytes(),
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    let text = fs::read_to_string(into.join("synth.rhizome-plugin/AGENTS.md")).unwrap();
    assert!(
        text.starts_with("# Synth: building and reading its files"),
        "{text}"
    );
    assert!(text.contains(".synth"));
    assert!(!text.to_lowercase().contains("atlas"), "{text}");
}

#[test]
fn plugin_build_zip_unpacks_to_the_folder() {
    let (into, o) = build_atlas(&["--zip"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("atlas.rhizome-plugin.zip"), "{}", o.out);
    let unpacked = dir();
    rhizome_cli::plugins::unzip(
        &fs::read(into.join("atlas.rhizome-plugin.zip")).unwrap(),
        &unpacked,
    )
    .unwrap();
    for f in ["plugin.json", "descriptor.json", "AGENTS.md"] {
        assert_eq!(
            fs::read(unpacked.join("atlas.rhizome-plugin").join(f)).unwrap(),
            fs::read(into.join("atlas.rhizome-plugin").join(f)).unwrap(),
            "{f}"
        );
    }
}

fn rhizome(plugins: &std::path::Path, args: &[&str]) -> Out {
    let mut argv = vec!["rhizome"];
    argv.extend(args);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_cli::run_in(
        plugins,
        argv.into_iter().map(Into::into),
        &mut out,
        &mut err,
    );
    Out {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

#[test]
fn an_installed_atlas_plugin_gives_rhizome_the_descriptor_by_itself() {
    let (into, o) = build_atlas(&["--zip", "--app-version", "0.4.0"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let plugins = dir();
    let f = built();
    let node = "/campaigns/west/north";

    // nothing installed: opaque
    let o = rhizome(&plugins, &["get", &f, node]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("opaque"), "{}", o.out);

    // installed from the zip
    let zip = into.join("atlas.rhizome-plugin.zip");
    let o = rhizome(&plugins, &["plugin", "install", zip.to_str().unwrap()]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(plugins.join("atlas/AGENTS.md").is_file());

    let o = rhizome(&plugins, &["get", &f, node]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!o.out.contains("opaque"), "{}", o.out);
    assert!(o.out.contains("map.size"), "{}", o.out);
    assert!(
        o.out.contains("vec2"),
        "the descriptor's kinds show: {}",
        o.out
    );

    let o = rhizome(&plugins, &["validate", &f]);
    assert!(
        o.out.contains("installed plugin") && o.out.contains("atlas"),
        "{}",
        o.out
    );

    // switched off, it is opaque again
    let o = rhizome(&plugins, &["get", "--no-plugins", &f, node]);
    assert!(o.out.contains("opaque"), "{}", o.out);
    let o = rhizome(&plugins, &["validate", "--no-plugins", &f]);
    assert!(o.out.contains("descriptor  none"), "{}", o.out);
}

// ---- a context supplied by the app ----

/// A model whose node kinds come only from its context, as an app's do from a runtime
/// catalogue. With the default (empty) catalogue it has none, so every node is opaque.
pub struct Plugged;

#[derive(Default)]
pub struct Catalogue(Vec<&'static str>);

impl ObjectModel for Plugged {
    const NAME: &'static str = "Plugged";
    const EXTENSION: &'static str = "plugged";
    type Projection = ();
    type Context = Catalogue;

    fn kinds(k: &mut Kinds, cx: &Catalogue) {
        k.category("stack", Origin::Loaded);
        for name in &cx.0 {
            k.kind(NodeType::new(name).in_categories(&["stack"]).float(
                "mod.amount",
                0.0..=1.0,
                0.5,
            ));
        }
    }

    fn project(_: &Tree, _: &mut (), _: Option<&Changeset>) {}
}

fn catalogue() -> Catalogue {
    Catalogue(vec!["blur", "sharpen"])
}

/// The harness on `Plugged` with the catalogue supplied (or not), counting the calls.
fn cli_plugged(args: &[&str], stdin: &str, supply: bool, calls: &AtomicUsize) -> Out {
    let mut argv = vec!["plugged"];
    argv.extend(args);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_pom::cli::run_with::<Plugged, rhizome_pom::cli::NoVerb>(
        "plugged",
        argv.into_iter().map(Into::into),
        &mut stdin.as_bytes(),
        &mut out,
        &mut err,
        || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(if supply {
                catalogue()
            } else {
                Catalogue::default()
            })
        },
        |_, verb, _| match verb {},
    );
    Out {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn plugged(args: &[&str], stdin: &str) -> Out {
    cli_plugged(args, stdin, true, &AtomicUsize::new(0))
}

fn plugged_default(args: &[&str], stdin: &str) -> Out {
    cli_plugged(args, stdin, false, &AtomicUsize::new(0))
}

fn plugged_file() -> TempFile {
    let f = file("a.plugged");
    assert_eq!(plugged(&["new", &f], "").code, 0);
    let o = plugged(
        &["apply", &f, "-"],
        &script(&[add("/stack", "blur", "soft")]),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    f
}

fn plugged_row(f: &str, out: fn(&[&str], &str) -> Out) -> Json {
    let o = out(&["read", f], "");
    assert_eq!(o.code, 0, "{}", o.err);
    let v: Json = serde_json::from_str(&o.out).unwrap();
    v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"] == "/stack/soft")
        .expect("the blur row")
        .clone()
}

#[test]
fn a_supplied_context_types_the_nodes_it_describes() {
    let f = plugged_file();
    let row = plugged_row(&f, plugged);
    assert_eq!(row["role"], "node", "{row}");
    assert_eq!(row["type"], "blur", "{row}");
    assert_eq!(row["values"]["mod.amount"], json!(0.5), "{row}");
}

#[test]
fn the_default_context_leaves_them_opaque_and_the_file_as_it_was() {
    let f = plugged_file();
    let before = fs::read(&f).unwrap();
    let row = plugged_row(&f, plugged_default);
    assert_eq!(row["role"], "opaque", "{row}");
    // a write verb under the default can't edit an opaque node, and leaves the file alone
    let o = plugged_default(&["set", &f, "/stack/soft/mod.amount=0.9"], "");
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    assert_eq!(fs::read(&f).unwrap(), before);
    // saving through it keeps the node whole
    let o = plugged_default(&["apply", &f, "-"], "");
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(fs::read(&f).unwrap(), before);
}

#[test]
fn set_run_and_apply_round_trip_typed_nodes_under_the_supplied_context() {
    let f = plugged_file();
    let o = plugged(&["set", &f, "/stack/soft/mod.amount=0.9"], "");
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(plugged_row(&f, plugged)["values"]["mod.amount"], json!(0.9));

    let o = plugged(
        &[
            "run",
            &f,
            "value.set",
            r#"{"at":"/stack/soft","key":"mod.amount","value":0.2}"#,
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(plugged_row(&f, plugged)["values"]["mod.amount"], json!(0.2));

    let o = plugged(
        &["apply", &f, "-"],
        &script(&[
            add("/stack", "sharpen", "crisp"),
            run_line(
                "value.set",
                json!({"at": "/stack/crisp", "key": "mod.amount", "value": 0.7}),
            ),
        ]),
    );
    assert_eq!(o.code, 0, "{}", o.err);
    // the file holds typed nodes: the default context still reads them as opaque, none lost
    let o = plugged_default(&["read", &f], "");
    let v: Json = serde_json::from_str(&o.out).unwrap();
    let opaque: Vec<_> = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["role"] == "opaque")
        .map(|r| r["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(opaque, ["/stack/crisp", "/stack/soft"]);
    assert_eq!(plugged(&["read", &f, "/stack/crisp"], "").code, 0,);
    assert_eq!(plugged_row(&f, plugged)["values"]["mod.amount"], json!(0.2));
}

#[test]
fn descriptor_and_plugin_build_use_the_supplied_context() {
    let o = plugged(&["descriptor"], "");
    assert_eq!(o.code, 0, "{}", o.err);
    for kind in ["blur", "sharpen"] {
        assert!(o.out.contains(&format!("\"{kind}\"")), "{}", o.out);
    }
    let o = plugged_default(&["descriptor"], "");
    assert!(!o.out.contains("\"blur\""), "{}", o.out);

    let dir = dir();
    let o = plugged(&["plugin", "build", "-o", dir.to_str().unwrap()], "");
    assert_eq!(o.code, 0, "{}", o.err);
    let descriptor =
        fs::read_to_string(dir.join("plugged.rhizome-plugin/descriptor.json")).unwrap();
    assert!(descriptor.contains("\"sharpen\""), "{descriptor}");
}

#[test]
fn the_context_is_built_once_and_only_when_a_document_is_needed() {
    let f = plugged_file();
    let calls = AtomicUsize::new(0);
    // help and usage errors never build it
    for args in [
        vec!["--help"],
        vec!["read", "--help"],
        vec!["commands", "--help"],
        vec!["nonsense"],
        vec!["read"],
    ] {
        cli_plugged(&args, "", true, &calls);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    // a verb that opens a document builds it once
    let o = cli_plugged(&["commands", &f], "", true, &calls);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_context_that_fails_is_a_usage_error_with_its_reason() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_pom::cli::run_with::<Plugged, rhizome_pom::cli::NoVerb>(
        "plugged",
        ["plugged", "descriptor"].map(Into::into),
        &mut "".as_bytes(),
        &mut out,
        &mut err,
        || Err("the sidecar didn't start".to_string()),
        |_, verb, _| match verb {},
    );
    assert_eq!(code, 2);
    assert!(
        String::from_utf8(err)
            .unwrap()
            .contains("the sidecar didn't start")
    );
}
