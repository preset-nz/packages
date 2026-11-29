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
