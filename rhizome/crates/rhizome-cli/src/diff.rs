//! The changeset between two files, read off their canonical records.
//!
//! Core's `Tree::diff` can't be used here: it skips the raw values of opaque nodes (and
//! asserts they never differ), and without a descriptor every node is opaque. So this
//! compares the canonical records, which carry exactly what core keeps, by node id. The
//! entries have core's `ChangeKind` names and shapes (`added`, `removed`, `moved`, `value`,
//! `ref`, `bound`, `reordered`, `membership`) plus `retyped`, with values as raw JSON.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

type Records<'a> = BTreeMap<&'a str, &'a Json>;

fn by_id(records: &[Json]) -> Records<'_> {
    records
        .iter()
        .filter_map(|r| Some((r.get("id")?.as_str()?, r)))
        .collect()
}

fn text<'a>(r: &'a Json, key: &str) -> &'a str {
    r.get(key).and_then(Json::as_str).unwrap_or("")
}

fn object(r: &Json, key: &str) -> Map<String, Json> {
    r.get(key)
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default()
}

fn strings(v: &Json) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// A reference without its `path`, which only mirrors where the target sits today: a moved
/// target is the target's change, not the reference's.
fn plain_ref(r: &Json) -> Json {
    let mut r = r.clone();
    if r.get("node").is_some()
        && let Some(o) = r.as_object_mut()
    {
        o.remove("path");
    }
    r
}

fn bindings(r: &Json) -> BTreeMap<String, Json> {
    r.get("bindings")
        .and_then(Json::as_array)
        .map(|a| {
            a.iter()
                .map(|b| {
                    let key = format!(
                        "{}|{}",
                        b.get("on").unwrap_or(&Json::Null),
                        text(b, "source")
                    );
                    (key, b.clone())
                })
                .collect()
        })
        .unwrap_or_default()
}

fn rank(change: &str) -> u8 {
    match change {
        "removed" => 0,
        "added" => 1,
        "moved" | "retyped" => 2,
        "value" => 3,
        "ref" => 4,
        "bound" => 5,
        "reordered" => 6,
        _ => 7,
    }
}

/// The entries from `a` to `b`, in path order. Each is `{path, id, change, …}`.
pub fn diff(a: &[Json], b: &[Json]) -> Vec<Json> {
    let (ra, rb) = (by_id(a), by_id(b));
    let mut out: Vec<Json> = Vec::new();
    let mut push = |path: &str, id: &str, change: &str, extra: Json| {
        let mut m = Map::new();
        m.insert("path".into(), json!(path));
        m.insert("id".into(), json!(id));
        m.insert("change".into(), json!(change));
        if let Json::Object(e) = extra {
            m.extend(e);
        }
        out.push(Json::Object(m));
    };

    for (id, r) in &ra {
        if !rb.contains_key(id) {
            push(
                text(r, "path"),
                id,
                "removed",
                json!({"type": text(r, "type")}),
            );
        }
    }
    for (id, nb) in &rb {
        let path = text(nb, "path");
        let Some(na) = ra.get(id) else {
            push(path, id, "added", json!({"type": text(nb, "type")}));
            continue;
        };
        if text(na, "path") != path {
            push(path, id, "moved", json!({"from": text(na, "path")}));
        }
        if text(na, "type") != text(nb, "type") {
            push(
                path,
                id,
                "retyped",
                json!({"from": text(na, "type"), "to": text(nb, "type")}),
            );
        }
        let (va, vb) = (object(na, "values"), object(nb, "values"));
        let keys: BTreeSet<&String> = va.keys().chain(vb.keys()).collect();
        for k in keys {
            if va.get(k) != vb.get(k) {
                push(
                    path,
                    id,
                    "value",
                    json!({"key": k, "from": va.get(k), "to": vb.get(k)}),
                );
            }
        }
        let (fa, fb) = (object(na, "refs"), object(nb, "refs"));
        let keys: BTreeSet<&String> = fa.keys().chain(fb.keys()).collect();
        for k in keys {
            let (x, y) = (fa.get(k).map(plain_ref), fb.get(k).map(plain_ref));
            if x != y {
                push(path, id, "ref", json!({"key": k, "from": x, "to": y}));
            }
        }
        let (ba, bb) = (bindings(na), bindings(nb));
        let keys: BTreeSet<&String> = ba.keys().chain(bb.keys()).collect();
        for k in keys {
            if ba.get(k) != bb.get(k) {
                let one = ba.get(k).or_else(|| bb.get(k)).expect("one side has it");
                let values =
                    |b: Option<&Json>| b.map(|b| b.get("values").cloned().unwrap_or(json!({})));
                push(
                    path,
                    id,
                    "bound",
                    json!({
                        "on": one.get("on"),
                        "source": text(one, "source"),
                        "from": values(ba.get(k)),
                        "to": values(bb.get(k)),
                    }),
                );
            }
        }
        let (oa, ob) = (object(na, "orders"), object(nb, "orders"));
        let keys: BTreeSet<&String> = oa.keys().chain(ob.keys()).collect();
        for k in keys {
            let empty = json!([]);
            let (x, y) = (oa.get(k).unwrap_or(&empty), ob.get(k).unwrap_or(&empty));
            if x != y {
                push(
                    path,
                    id,
                    "reordered",
                    json!({"order": k, "from": x, "to": y}),
                );
            }
        }
        let ma: BTreeSet<String> = strings(na.get("members").unwrap_or(&Json::Null))
            .into_iter()
            .collect();
        let mb: BTreeSet<String> = strings(nb.get("members").unwrap_or(&Json::Null))
            .into_iter()
            .collect();
        if ma != mb {
            let added: Vec<_> = mb.difference(&ma).collect();
            let removed: Vec<_> = ma.difference(&mb).collect();
            push(
                path,
                id,
                "membership",
                json!({"added": added, "removed": removed}),
            );
        }
    }
    let path_of = |e: &Json| text(e, "path").to_string();
    out.sort_by(|x, y| {
        let (px, py) = (
            rhizome_core::Path::parse(&path_of(x)),
            rhizome_core::Path::parse(&path_of(y)),
        );
        match (px, py) {
            (Ok(px), Ok(py)) => px.cmp(&py),
            _ => path_of(x).cmp(&path_of(y)),
        }
        .then(rank(text(x, "change")).cmp(&rank(text(y, "change"))))
    });
    out
}

/// One readable line per entry, with ids shown as the paths they have in `b` (or `a`).
pub fn lines(entries: &[Json], a: &[Json], b: &[Json]) -> Vec<String> {
    let mut names: BTreeMap<&str, &str> = BTreeMap::new();
    for r in a.iter().chain(b) {
        names.insert(text(r, "id"), text(r, "path"));
    }
    let name = |id: &str| {
        names
            .get(id)
            .map_or_else(|| format!("#{id}"), |p| p.to_string())
    };
    let short = |id: &str| {
        names.get(id).map_or_else(
            || format!("#{id}"),
            |p| p.rsplit('/').next().unwrap_or(p).to_string(),
        )
    };
    let opt = |v: Option<&Json>| match v {
        None | Some(Json::Null) => "unset".to_string(),
        Some(v) => v.to_string(),
    };
    let list = |v: Option<&Json>| {
        let ids = v.map(strings).unwrap_or_default();
        format!(
            "[{}]",
            ids.iter().map(|i| short(i)).collect::<Vec<_>>().join(", ")
        )
    };
    entries
        .iter()
        .map(|e| {
            let p = text(e, "path");
            match text(e, "change") {
                "added" => format!("{p}  added {}", text(e, "type")),
                "removed" => format!("{p}  removed"),
                "moved" => format!("{p}  moved from {}", text(e, "from")),
                "retyped" => format!("{p}  type {} → {}", text(e, "from"), text(e, "to")),
                "value" | "ref" => format!(
                    "{p}  {}  {} → {}",
                    text(e, "key"),
                    opt(e.get("from")),
                    opt(e.get("to"))
                ),
                "bound" => {
                    let side = |v: Option<&Json>| match v {
                        None | Some(Json::Null) => "unbound".to_string(),
                        Some(m) if m.as_object().is_some_and(Map::is_empty) => "bound".into(),
                        Some(m) => format!("bound {m}"),
                    };
                    format!(
                        "{p}  {} ← {}  {} → {}",
                        e.get("on").map(|o| o.to_string()).unwrap_or_default(),
                        name(text(e, "source")),
                        side(e.get("from")),
                        side(e.get("to"))
                    )
                }
                "reordered" => format!(
                    "{p}  order {}  {} → {}",
                    text(e, "order"),
                    list(e.get("from")),
                    list(e.get("to"))
                ),
                _ => {
                    let mut parts: Vec<String> = e
                        .get("added")
                        .map(strings)
                        .unwrap_or_default()
                        .iter()
                        .map(|i| format!("+{}", name(i)))
                        .collect();
                    parts.extend(
                        e.get("removed")
                            .map(strings)
                            .unwrap_or_default()
                            .iter()
                            .map(|i| format!("-{}", name(i))),
                    );
                    format!("{p}  members  {}", parts.join(" "))
                }
            }
        })
        .collect()
}
