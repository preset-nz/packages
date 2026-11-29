//! The generic CLI, in-process, on files made with rhizome-core's own API and a made-up
//! registry. The CLI never sees that registry: every node must come through opaque.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use rhizome_core::{IdSource, NodeType, Origin, Ref, Registry, Tree, Value};
use serde_json::{Value as Json, json};

struct Out {
    code: u8,
    out: String,
    err: String,
}

fn rhizome(args: &[&str]) -> Out {
    let mut argv = vec!["rhizome"];
    argv.extend(args);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rhizome_cli::run(argv.into_iter().map(Into::into), &mut out, &mut err);
    Out {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

/// A folder of its own under the system temp dir.
fn dir() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "rhizome-cli-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

fn s(p: &std::path::Path) -> &str {
    p.to_str().unwrap()
}

fn registry() -> std::sync::Arc<Registry> {
    Registry::builder()
        .category("things", Origin::Loaded)
        .category("tags", Origin::Loaded)
        .node(
            NodeType::new("widget")
                .in_categories(&["things"])
                .float("size", 0.0..=10.0, 1.0)
                .text("label", "")
                .reference("link")
                .slot("input")
                .bindable([]),
        )
        .node(NodeType::new("gizmo").in_categories(&["things"]))
        .build()
        .unwrap()
}

/// A small tree: two widgets, a link, a group, an order, a binding.
fn made() -> Tree {
    let mut t = Tree::with_ids(registry(), IdSource::sequential());
    t.edit("build", |tx| {
        let a = tx.add("/things", "widget", "alpha")?;
        let b = tx.add("/things", "widget", "beta")?;
        let g = tx.add("/things", "gizmo", "gear")?;
        tx.set_value(a, "size", Value::Float(2.5))?;
        tx.set_value(a, "label", Value::Text("first".into()))?;
        tx.set_ref(b, "link", Ref::here(a))?;
        tx.set_order("/things", "draw", [b, a])?;
        let grp = tx.add("/tags", "group", "chosen")?;
        tx.join(grp, [a, g])?;
        tx.bind(
            b,
            rhizome_core::On::Slot("input".into()),
            a,
            [] as [(&str, Value); 0],
        )?;
        Ok(())
    })
    .unwrap();
    t
}

fn write(d: &std::path::Path, name: &str, text: &str) -> String {
    let p = d.join(name);
    fs::write(&p, text).unwrap();
    s(&p).to_string()
}

fn made_file(d: &std::path::Path, name: &str) -> String {
    write(d, name, &made().serialise_for("synth"))
}

#[test]
fn tree_shows_every_node_opaque() {
    let d = dir();
    let f = made_file(&d, "a.synth");
    let o = rhizome(&["tree", &f]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        o.out,
        "/  root\n  tags  category\n    chosen  group\n  things  category\n    alpha  widget  (opaque)\n    beta  widget  (opaque)\n    gear  gizmo  (opaque)\n"
    );
    let o = rhizome(&["tree", &f, "--json"]);
    let rows: Vec<Json> = serde_json::from_str(&o.out).unwrap();
    let alpha = rows.iter().find(|r| r["path"] == "/things/alpha").unwrap();
    assert_eq!(alpha["type"], "widget");
    assert_eq!(alpha["opaque"], true);
    assert_eq!(alpha["category"], "things");
    assert_eq!(rows[0]["role"], "root");
}

#[test]
fn ls_lists_children() {
    let d = dir();
    let f = made_file(&d, "a.synth");
    let o = rhizome(&["ls", &f]);
    assert_eq!(o.out, "tags  category\nthings  category\n");
    let o = rhizome(&["ls", &f, "/things"]);
    assert_eq!(
        o.out,
        "alpha  widget  (opaque)\nbeta  widget  (opaque)\ngear  gizmo  (opaque)\n"
    );
    let o = rhizome(&["ls", &f, "/things", "--json"]);
    let rows: Vec<Json> = serde_json::from_str(&o.out).unwrap();
    assert_eq!(rows.len(), 3);
    let o = rhizome(&["ls", &f, "/nope"]);
    assert_eq!((o.code, o.err.as_str()), (1, "no node at /nope\n"));
    assert_eq!(rhizome(&["ls", &f, "nope"]).code, 2);
}

#[test]
fn get_shows_raw_values_refs_orders_groups_bindings() {
    let d = dir();
    let f = made_file(&d, "a.synth");
    let o = rhizome(&["get", &f, "/things/alpha", "--json"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let n: Json = serde_json::from_str(&o.out).unwrap();
    assert_eq!(n["type"], "widget");
    assert_eq!(n["opaque"], true);
    assert_eq!(n["values"], json!({"size": 2.5, "label": "first"}));
    assert_eq!(n["groups"], json!(["/tags/chosen"]));

    let n: Json =
        serde_json::from_str(&rhizome(&["get", &f, "/things/beta", "--json"]).out).unwrap();
    assert_eq!(n["refs"]["link"]["node"], "00000000000000000000000004");
    assert_eq!(n["bindings"][0]["on"], json!({"slot": "input"}));

    let n: Json = serde_json::from_str(&rhizome(&["get", &f, "/things", "--json"]).out).unwrap();
    assert_eq!(n["orders"]["draw"].as_array().unwrap().len(), 2);
    assert_eq!(n["role"], "category");

    let n: Json =
        serde_json::from_str(&rhizome(&["get", &f, "/tags/chosen", "--json"]).out).unwrap();
    assert_eq!(n["members"].as_array().unwrap().len(), 2);

    let o = rhizome(&["get", &f, "/things/alpha"]);
    assert!(o.out.contains("type      widget  (opaque"), "{}", o.out);
    assert!(o.out.contains("size  2.5"), "{}", o.out);
    assert!(o.out.contains("groups    /tags/chosen"), "{}", o.out);
    assert_eq!(rhizome(&["get", &f, "/missing"]).code, 1);
}

#[test]
fn diff_shows_the_change() {
    let d = dir();
    let a = made_file(&d, "a.synth");
    let mut t = made();
    t.edit("change", |tx| {
        tx.set_value("/things/alpha", "size", Value::Float(7.0))?;
        tx.add("/things", "gizmo", "cog")?;
        tx.remove("/things/gear")?;
        tx.rename("/things/beta", "gamma")?;
        Ok(())
    })
    .unwrap();
    let b = write(&d, "b.synth", &t.serialise_for("synth"));

    let o = rhizome(&["diff", &a, &b]);
    assert_eq!(o.code, 0, "{}", o.err);
    let lines: Vec<&str> = o.out.lines().collect();
    assert!(
        lines.contains(&"/things/alpha  size  2.5 → 7.0"),
        "{}",
        o.out
    );
    assert!(lines.contains(&"/things/cog  added gizmo"), "{}", o.out);
    assert!(lines.contains(&"/things/gear  removed"), "{}", o.out);
    assert!(
        lines.contains(&"/things/gamma  moved from /things/beta"),
        "{}",
        o.out
    );

    let o = rhizome(&["diff", &a, &b, "--json"]);
    let e: Vec<Json> = serde_json::from_str(&o.out).unwrap();
    let kinds: Vec<&str> = e.iter().map(|x| x["change"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"value") && kinds.contains(&"added") && kinds.contains(&"removed"));
    assert!(kinds.contains(&"moved") && kinds.contains(&"membership"));

    let same = rhizome(&["diff", &a, &a]);
    assert_eq!((same.code, same.out.as_str()), (0, ""));
}

fn have_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn git(d: &std::path::Path, args: &[&str]) {
    let o = Command::new("git")
        .arg("-C")
        .arg(d)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn diff_against_git() {
    if !have_git() {
        eprintln!("git not on PATH: skipped");
        return;
    }
    let d = dir();
    git(&d, &["init", "-q"]);
    fs::create_dir_all(d.join("sub")).unwrap();
    let f = write(&d, "sub/a.synth", &made().serialise_for("synth"));
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "one"]);
    let mut t = made();
    t.edit("change", |tx| {
        tx.set_value("/things/alpha", "size", Value::Float(9.0))
    })
    .unwrap();
    fs::write(&f, t.serialise_for("synth")).unwrap();
    let want = "/things/alpha  size  2.5 → 9.0\n";

    // both spellings, absolute path
    let o = rhizome(&["diff", &format!("git:HEAD:{f}"), &f]);
    assert_eq!((o.code, o.out.as_str()), (0, want), "{}", o.err);
    let o = rhizome(&["diff", &format!("git:HEAD~0:{f}"), &f]);
    assert_eq!(o.out, want);
    // the shorthand takes the other side's path, either side
    let o = rhizome(&["diff", "git:HEAD", &f]);
    assert_eq!((o.code, o.out.as_str()), (0, want), "{}", o.err);
    let o = rhizome(&["diff", &f, "git:HEAD"]);
    assert_eq!(
        (o.code, o.out.as_str()),
        (0, "/things/alpha  size  9.0 → 2.5\n"),
        "{}",
        o.err
    );
    // other verbs read git: too
    let o = rhizome(&["get", &format!("git:HEAD:{f}"), "/things/alpha", "--json"]);
    let n: Json = serde_json::from_str(&o.out).unwrap();
    assert_eq!(n["values"]["size"], 2.5);
    // refusals
    let o = rhizome(&["diff", "git:HEAD", "git:HEAD"]);
    assert_eq!(o.code, 2);
    let o = rhizome(&["diff", &format!("git:nope:{f}"), &f]);
    assert_eq!(o.code, 2);
    assert!(!o.err.is_empty());
    let o = rhizome(&["fmt", &format!("git:HEAD:{f}"), "--write"]);
    assert_eq!(o.code, 2);
}

#[test]
fn validate_reports_the_header() {
    let d = dir();
    let f = made_file(&d, "a.synth");
    let o = rhizome(&["validate", &f]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out.starts_with("format  1\napp     synth\nnodes   7\n"),
        "{}",
        o.out
    );
    assert!(o.out.contains("kept    5 nodes"), "{}", o.out);
    assert!(o.out.ends_with("ok\n"), "{}", o.out);

    let o = rhizome(&["validate", &f, "--all"]);
    assert!(
        o.out
            .contains("kept  /things/alpha: unknown type `widget`, kept as is"),
        "{}",
        o.out
    );

    let v: Json = serde_json::from_str(&rhizome(&["validate", &f, "--json"]).out).unwrap();
    assert_eq!(
        (v["ok"].clone(), v["format"].clone(), v["app"].clone()),
        (json!(true), json!(1), json!("synth"))
    );
    assert_eq!(v["lossy"], 0);

    // a file with no app
    let plain = write(&d, "p.json", &made().serialise());
    let o = rhizome(&["validate", &plain]);
    assert!(o.out.contains("app     (none)"), "{}", o.out);
}

/// A canonical file with one thing damaged.
fn damaged(d: &std::path::Path) -> String {
    let mut doc: Json = serde_json::from_str(&made().serialise_for("synth")).unwrap();
    let nodes = doc["nodes"].as_array_mut().unwrap();
    // a member that doesn't exist, on the group
    let g = nodes
        .iter_mut()
        .find(|n| n["path"] == "/tags/chosen")
        .unwrap();
    g["members"]
        .as_array_mut()
        .unwrap()
        .push(json!("0000000000000000000000ZZZZ"));
    // a record with a bad id
    nodes.push(json!({"path": "/things/bad", "id": "not-an-id", "type": "widget"}));
    write(d, "bad.synth", &serde_json::to_string_pretty(&doc).unwrap())
}

#[test]
fn validate_exits_1_when_loading_loses_something() {
    let d = dir();
    let f = damaged(&d);
    let o = rhizome(&["validate", &f]);
    assert_eq!(o.code, 1, "{}", o.out);
    assert!(
        o.out.contains("lossy  /things/bad: invalid id, dropped"),
        "{}",
        o.out
    );
    assert!(
        o.out.contains(
            "lossy  /tags/chosen: member `0000000000000000000000ZZZZ` is missing, dropped"
        ),
        "{}",
        o.out
    );
    assert!(o.out.contains("lossy   2:"), "{}", o.out);
    let v: Json = serde_json::from_str(&rhizome(&["validate", &f, "--json"]).out).unwrap();
    assert_eq!(
        (v["ok"].clone(), v["lossy"].clone()),
        (json!(false), json!(2))
    );

    // a dangling reference is a warning: nothing dropped, so exit 0
    let mut doc: Json = serde_json::from_str(&made().serialise_for("synth")).unwrap();
    let beta = doc["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["path"] == "/things/beta")
        .unwrap();
    beta["refs"]["link"] = json!({"node": "0000000000000000000000ZZZZ"});
    let w = write(&d, "w.synth", &serde_json::to_string(&doc).unwrap());
    let o = rhizome(&["validate", &w]);
    assert_eq!(o.code, 0, "{}", o.out);
    assert!(
        o.out
            .contains("warning  /things/beta: reference `link` points at a missing node"),
        "{}",
        o.out
    );

    // not a rhizome file: validate's answer is no; any other verb can't run
    let junk = write(&d, "j.txt", "hello");
    assert_eq!(rhizome(&["validate", &junk]).code, 1);
    assert_eq!(rhizome(&["tree", &junk]).code, 2);
    assert_eq!(rhizome(&["tree", s(&d.join("missing"))]).code, 2);
}

#[test]
fn fmt_round_trips_canonical_text_byte_for_byte() {
    let d = dir();
    let text = made().serialise_for("synth");
    let f = write(&d, "a.synth", &text);
    let o = rhizome(&["fmt", &f]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(o.out, text);
    assert_eq!(rhizome(&["fmt", &f, "--check"]).code, 0);
    assert_eq!(rhizome(&["fmt", &f, "--write"]).code, 0);
    assert_eq!(fs::read_to_string(&f).unwrap(), text);
}

#[test]
fn fmt_canonicalises_a_reordered_file_and_keeps_the_app() {
    let d = dir();
    let text = made().serialise_for("synth");
    let mut doc: Json = serde_json::from_str(&text).unwrap();
    doc["nodes"].as_array_mut().unwrap().reverse();
    // keys in another order, the app first, compact
    let messy = format!(
        "{{\"nodes\":{},\"app\":\"synth\",\"rhizome\":1}}",
        serde_json::to_string(&doc["nodes"]).unwrap()
    );
    let f = write(&d, "m.synth", &messy);

    let o = rhizome(&["fmt", &f, "--check"]);
    assert_eq!((o.code, o.out.as_str()), (1, ""));
    assert!(o.err.contains("not canonical"));

    let o = rhizome(&["fmt", &f]);
    assert_eq!(o.out, text);
    assert_eq!(
        fs::read_to_string(&f).unwrap(),
        messy,
        "no --write, no write"
    );

    assert_eq!(rhizome(&["fmt", &f, "--write"]).code, 0);
    let after = fs::read_to_string(&f).unwrap();
    assert_eq!(after, text);
    assert!(after.contains("\"app\": \"synth\""));
    assert!(!d.join("m.synth.rhizome-fmt").exists());
    assert_eq!(rhizome(&["fmt", &f, "--check"]).code, 0);
    assert_eq!(rhizome(&["fmt", &f, "--write", "--check"]).code, 2);
}

#[test]
fn fmt_refuses_to_rewrite_what_would_lose_data() {
    let d = dir();
    let f = damaged(&d);
    let before = fs::read_to_string(&f).unwrap();
    for args in [
        &["fmt", &f][..],
        &["fmt", &f, "--write"],
        &["fmt", &f, "--check"],
    ] {
        let o = rhizome(args);
        assert_eq!(o.code, 1, "{args:?}");
        assert_eq!(o.out, "");
        assert!(o.err.contains("won't be rewritten"), "{}", o.err);
    }
    assert_eq!(fs::read_to_string(&f).unwrap(), before);
}

#[test]
fn read_verbs_never_write() {
    let d = dir();
    let text = made().serialise_for("synth");
    let messy = text.replace("\n  ", "\n      ");
    let f = write(&d, "a.synth", &messy);
    let other = write(&d, "b.synth", &text);
    for args in [
        vec!["tree", &f],
        vec!["ls", &f],
        vec!["get", &f, "/things/alpha"],
        vec!["diff", &f, &other],
        vec!["validate", &f],
        vec!["fmt", &f],
        vec!["fmt", &f, "--check"],
    ] {
        rhizome(&args);
    }
    assert_eq!(fs::read_to_string(&f).unwrap(), messy);
}

#[test]
fn usage_errors_exit_2() {
    assert_eq!(rhizome(&[]).code, 2);
    assert_eq!(rhizome(&["nope"]).code, 2);
    assert_eq!(rhizome(&["tree"]).code, 2);
    let o = rhizome(&["--help"]);
    assert_eq!(o.code, 0);
    assert!(o.out.contains("validate"));
}

// ---- the descriptor ----

use rhizome_cli::descriptor::Descriptor;
use rhizome_core::ValueKind;

/// What `rhizome-pom`'s harness wrote for its test models, pinned there. Read from the same
/// files, so a change in the descriptor's shape fails here too.
fn golden(name: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../rhizome-pom/tests/golden")
        .join(name);
    fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

/// A descriptor for the app `synth` that matches `registry()`, with what a real one adds:
/// labels, a unit, a soft max and a choice.
const DESCRIPTOR: &str = r##"{
  "rhizome-plugin": 1,
  "app": "synth",
  "name": "Synth",
  "version": "0.4.0",
  "categories": [
    {"name": "things", "origin": "loaded"},
    {"name": "tags", "origin": "loaded"}
  ],
  "types": [
    {
      "name": "gizmo",
      "categories": ["things"]
    },
    {
      "name": "widget",
      "label": "Widget",
      "summary": "Something to turn.",
      "categories": ["things"],
      "values": [
        {"key": "size", "kind": "float", "default": 1.0, "range": [0.0, 10.0],
         "label": "Size", "unit": "cm", "description": "How big."},
        {"key": "label", "kind": "text", "default": ""},
        {"key": "mode", "kind": "choice", "default": "calm", "choices": ["calm", "wild"],
         "choice_labels": {"wild": "Wild!"}},
        {"key": "reach", "kind": "float", "default": 5.0, "range": [0.0, 10.0], "soft_max": true}
      ],
      "refs": ["link"],
      "slots": ["input"],
      "bindable": []
    }
  ],
  "commands": [
    {"id": "node.add", "label": "New", "description": "Adds a node."}
  ]
}"##;

fn descriptor_file(d: &std::path::Path) -> String {
    write(d, "synth.descriptor.json", DESCRIPTOR)
}

#[test]
fn a_registry_is_built_from_the_pinned_descriptors() {
    for (golden_name, app, types) in [
        ("descriptor-atlas.json", "atlas", 7),
        ("descriptor-synth.json", "synth", 4),
    ] {
        let d = Descriptor::parse(&golden(golden_name)).unwrap();
        assert_eq!((d.app.as_str(), d.plugin), (app, 1));
        let r = d.registry().unwrap();
        assert_eq!(r.node_types().count(), types, "{golden_name}");
        assert_eq!(r.categories().count(), d.categories.len());
        // what it builds is what the writer's registry had: its schema is the descriptor's
        let schema = r.schema();
        assert_eq!(schema.types, d.types, "{golden_name}");
        assert_eq!(schema.categories, d.categories, "{golden_name}");
        assert!(d.commands.iter().any(|c| c.id == "node.add"));
    }
    let atlas = Descriptor::parse(&golden("descriptor-atlas.json"))
        .unwrap()
        .registry()
        .unwrap();
    let seed = atlas
        .node_type("terrain")
        .unwrap()
        .spec("terrain.seed")
        .unwrap();
    assert_eq!(seed.kind, ValueKind::Int);
    assert_eq!(seed.range, Some((0.0, 999.0)));
    assert_eq!(atlas.category("campaigns"), Some(Origin::Loaded));
    assert_eq!(atlas.node_type("map").unwrap().refs(), ["palette"]);
    let synth = Descriptor::parse(&golden("descriptor-synth.json"))
        .unwrap()
        .registry()
        .unwrap();
    let depth = &synth.node_type("lfo").unwrap().binding_values().unwrap()[0];
    assert_eq!(
        (depth.key.as_str(), depth.range),
        ("depth", Some((-1.0, 1.0)))
    );
}

#[test]
fn a_descriptor_with_everything_round_trips_through_the_registry() {
    let d = Descriptor::parse(DESCRIPTOR).unwrap();
    let r = d.registry().unwrap();
    let w = r.node_type("widget").unwrap();
    assert_eq!(w.slots(), ["input"]);
    assert_eq!(w.label_text(), Some("Widget"));
    assert!(w.spec("reach").unwrap().soft_max);
    assert_eq!(w.spec("mode").unwrap().choice_labels["wild"], "Wild!");
    assert_eq!(r.schema().types, d.types);
}

#[test]
fn a_bad_descriptor_says_why() {
    for (text, why) in [
        ("[1", "not JSON"),
        ("{}", "no `rhizome-plugin`"),
        (
            r#"{"rhizome-plugin": 2, "app": "a", "name": "A"}"#,
            "format 2",
        ),
        (
            r#"{"rhizome-plugin": 1, "app": "a", "name": "A", "types": [{"name": "t", "values": [{"key": "k", "kind": "int", "default": "x"}]}]}"#,
            "default of `k`",
        ),
    ] {
        let e = Descriptor::parse(text)
            .and_then(|d| d.registry().map(|_| ()))
            .unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    // a registry the core refuses: a type in a category nobody declared
    let d = Descriptor::parse(
        r#"{"rhizome-plugin": 1, "app": "a", "name": "A", "types": [{"name": "t", "categories": ["nope"]}]}"#,
    )
    .unwrap();
    assert!(d.registry().unwrap_err().contains("not declared"));
}

#[test]
fn get_with_a_descriptor_shows_a_real_type_with_defaults_marked() {
    let d = dir();
    let f = made_file(&d, "a.synth");
    let desc = descriptor_file(&d);
    let o = rhizome(&["tree", "--descriptor", &desc, &f]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out.contains("alpha  widget\n"),
        "known, not opaque: {}",
        o.out
    );
    assert!(!o.out.contains("(opaque)"), "{}", o.out);

    let o = rhizome(&["get", "--descriptor", &desc, &f, "/things/alpha"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(!o.out.contains("opaque"), "{}", o.out);
    assert!(
        o.out
            .contains("size  2.5 cm  [Size; float 0..10 cm; default 1.0]"),
        "a stored value, with its label, range and default: {}",
        o.out
    );
    assert!(
        o.out
            .contains("mode  \"calm\"  (default)  [choice calm|wild]"),
        "an unset value shows its default, marked: {}",
        o.out
    );
    assert!(
        o.out.contains("reach  5.0  (default)  [float 0..10+]"),
        "{}",
        o.out
    );
    let at = |k: &str| {
        o.out
            .find(&format!("    {k}  "))
            .unwrap_or_else(|| panic!("{k}: {}", o.out))
    };
    assert!(
        at("size") < at("label") && at("label") < at("mode"),
        "declaration order"
    );

    let o = rhizome(&["get", "--json", "--descriptor", &desc, &f, "/things/alpha"]);
    let doc: Json = serde_json::from_str(&o.out).unwrap();
    assert_eq!(doc["opaque"], false);
    assert_eq!(doc["values"]["size"], 2.5);
    assert_eq!(doc["values"]["mode"], "calm", "defaults filled in");
    assert_eq!(doc["set"], json!(["size", "label"]));
    assert_eq!(doc["schema"][0]["key"], "size");

    // a type the descriptor doesn't declare stays opaque
    let o = rhizome(&[
        "tree",
        "--descriptor",
        &write(
            &d,
            "empty.json",
            r#"{"rhizome-plugin": 1, "app": "synth", "name": "S"}"#,
        ),
        &f,
    ]);
    assert!(o.out.contains("alpha  widget  (opaque)"), "{}", o.out);
}

#[test]
fn validate_with_a_descriptor_flags_a_value_out_of_range() {
    let d = dir();
    let desc = descriptor_file(&d);
    let good = made_file(&d, "good.synth");
    let o = rhizome(&["validate", "--descriptor", &desc, &good]);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert!(o.out.contains("descriptor  synth (Synth)"), "{}", o.out);

    let text = fs::read_to_string(&good).unwrap();
    assert!(text.contains("2.5"), "{text}");
    let bad = write(&d, "bad.synth", &text.replace("2.5", "25.0"));
    let o = rhizome(&["validate", "--descriptor", &desc, &bad]);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    assert!(
        o.out
            .contains("`size` = 25.0 is out of range, clamped to 10.0"),
        "{}",
        o.out
    );
    let o = rhizome(&["validate", "--json", "--descriptor", &desc, &bad]);
    let doc: Json = serde_json::from_str(&o.out).unwrap();
    assert_eq!(
        (doc["ok"].clone(), doc["lossy"].clone()),
        (json!(false), json!(1))
    );
    assert_eq!(doc["descriptor"], "synth");
    // without it nothing knows the range
    assert_eq!(rhizome(&["validate", &bad]).code, 0);
}

#[test]
fn a_descriptor_for_another_app_is_refused() {
    let d = dir();
    let f = made_file(&d, "a.synth"); // header says `synth`
    let atlas = write(&d, "atlas.json", &golden("descriptor-atlas.json"));
    for verb in [vec!["tree"], vec!["ls"], vec!["get"], vec!["validate"]] {
        let mut args = vec![verb[0], "--descriptor", &atlas, &f];
        if verb[0] == "get" {
            args.push("/things");
        }
        let o = rhizome(&args);
        assert_eq!(o.code, 2, "{verb:?}: {}{}", o.out, o.err);
        assert!(
            o.err.contains("written by `synth`") && o.err.contains("descriptor is for `atlas`"),
            "{}",
            o.err
        );
    }
    let o = rhizome(&["diff", "--descriptor", &atlas, &f, &f]);
    assert_eq!(o.code, 2, "{}", o.err);
    // a header with no app takes it from the extension
    let text = made().serialise();
    let anon = write(&d, "anon.atlas", &text);
    assert_eq!(rhizome(&["tree", "--descriptor", &atlas, &anon]).code, 0);
    let anon = write(&d, "anon.synth", &text);
    assert_eq!(rhizome(&["tree", "--descriptor", &atlas, &anon]).code, 2);
    // a descriptor that isn't one
    let o = rhizome(&["tree", "--descriptor", &f, &f]);
    assert_eq!(o.code, 2);
    assert!(o.err.contains("no `rhizome-plugin`"), "{}", o.err);
}

#[test]
fn diff_with_a_descriptor_loads_both_sides_against_it() {
    let d = dir();
    let desc = descriptor_file(&d);
    let a = made_file(&d, "a.synth");
    let text = fs::read_to_string(&a).unwrap();
    let b = write(&d, "b.synth", &text.replace("2.5", "3.5"));
    let o = rhizome(&["diff", "--descriptor", &desc, &a, &b]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("size"), "{}", o.out);
}

#[test]
fn schema_prints_what_a_descriptor_declares() {
    let d = dir();
    let desc = descriptor_file(&d);
    let o = rhizome(&["schema", &desc]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        o.out,
        concat!(
            "synth  Synth 0.4.0  (descriptor format 1)\n",
            "categories\n",
            "  things  loaded\n",
            "  tags  loaded\n",
            "types\n",
            "  gizmo\n",
            "    in  things\n",
            "  widget  \"Widget\"  Something to turn.\n",
            "    in  things\n",
            "    refs  link\n",
            "    slots  input\n",
            "    size  float 0..10 cm  default 1.0  \"Size\"\n",
            "    label  text  default \"\"\n",
            "    mode  choice calm|wild  default \"calm\"\n",
            "    reach  float 0..10+  default 5.0\n",
            "    bindable, carrying\n",
            "commands\n",
            "  node.add  New\n",
        ),
    );
    let o = rhizome(&["schema", "--json", &desc]);
    let echoed: Json = serde_json::from_str(&o.out).unwrap();
    let original: Json = serde_json::from_str(DESCRIPTOR).unwrap();
    assert_eq!(echoed["app"], original["app"]);
    assert_eq!(echoed["types"][1]["values"][0]["key"], "size");
    assert_eq!(
        echoed["commands"][0]["description"], "Adds a node.",
        "kept as written"
    );
    // the golden descriptors print too
    let atlas = write(&d, "atlas.json", &golden("descriptor-atlas.json"));
    let o = rhizome(&["schema", &atlas]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(
        o.out.contains("terrain.seed  int 0..999  default 0"),
        "{}",
        o.out
    );
    assert_eq!(rhizome(&["schema", &write(&d, "x", "{}")]).code, 2);
}
