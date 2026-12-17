use super::*;
use serde_json::{Value, json};

fn combinations(kind: &str, id: &str, values: Vec<Value>) -> usize {
    let key = Key::v1(kind, id);
    let mut rows = vec![None];
    for value in values {
        let raw = serde_json::to_vec(&value).unwrap();
        parse(&key, &raw).unwrap();
        rows.push(Some(raw));
    }
    let start = std::time::Instant::now();
    let mut failures = 0;
    let mut unreachable = 0;
    for (i, before) in rows.iter().enumerate() {
        for (j, after) in rows.iter().enumerate() {
            let edit = Edit::between(key.clone(), before.clone(), after.clone()).unwrap();
            for (k, shared) in rows.iter().enumerate() {
                let result = edit.reapply(shared.as_deref()).and_then(|body| {
                    if let Some(raw) = body {
                        parse(&key, &raw)?;
                    }
                    Ok(())
                });
                if let Err(error) = result {
                    if kind == "space" && error.0 == "Invalid schema-1 space" {
                        let op = Operation {
                            key: key.clone(),
                            verb: Verb::Put,
                            body: after.clone(),
                        };
                        assert_eq!(
                            expand(&op, before.as_deref()).unwrap_err().0,
                            "Cannot change entity identity"
                        );
                        unreachable += 1;
                        continue;
                    }
                    if failures < 3 {
                        eprintln!("{kind} {i}/{j}/{k}: {error:?}");
                    }
                    failures += 1;
                }
            }
        }
    }
    eprintln!(
        "{kind}: {} triples, {unreachable} unreachable space identity changes, {failures} failures in {:?}",
        rows.len().pow(3),
        start.elapsed()
    );
    if kind == "space" {
        assert_eq!(
            unreachable, 192,
            "ordinary edits cannot change the pinned or today root"
        );
    }
    failures
}

#[test]
#[ignore = "exhaustive record matrix"]
fn valid_rows_reapply_except_unreachable_space_identity_changes() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../tests/fixtures/sync-v1/records.json")).unwrap();
    let rows = |kind: &str| {
        cases
            .iter()
            .filter(|c| c["kind"] == kind)
            .map(|c| serde_json::from_str::<Value>(c["json"].as_str().unwrap()).unwrap())
            .collect::<Vec<_>>()
    };
    let mut items = Vec::new();
    for base in rows("item") {
        for parent in [None, Some("space:today"), Some("folder-id")] {
            for source in [None, Some("space:today"), Some("other:today")] {
                for at in [None, Some(1), Some(2)] {
                    if at.is_none() && (parent.is_none() || source.is_some()) {
                        continue;
                    }
                    let mut item = base.clone();
                    item["membership"]["parent"] = json!(parent);
                    item["source_today"] = json!(source);
                    item["archived_at"] = json!(at);
                    item["state"] = json!(if at.is_some() { "archived" } else { "live" });
                    items.push(item);
                }
            }
        }
    }
    let mut failed = combinations("item", "row", items);
    let mut spaces = Vec::new();
    for pinned in ["a", "b", "c"] {
        for today in ["a", "b", "c"] {
            if pinned == today {
                continue;
            }
            for decorated in [false, true] {
                let mut space = rows("space").remove(0);
                space["pinned"] = json!(pinned);
                space["today"] = json!(today);
                if decorated {
                    space["icon"] = json!("star");
                    space["title"] = json!("Work");
                    space["look"] = json!({"colors":[{"red":0.3,"green":0.2,"blue":0.4,"x":0.5,"y":0.2}],
                        "opacity":0.8,"grain":0.0,"glass":true,"appearance":"Auto"});
                }
                spaces.push(space);
            }
        }
    }
    failed += combinations("space", "space", spaces);
    let targets = vec![
        json!({"type":"most_recent"}),
        json!({"type":"space","id":"work"}),
        json!({"type":"space","id":"home"}),
        rows("routing_default").remove(0),
    ];
    let mut rules = Vec::new();
    for target in &targets {
        for style in ["Contains", "Equals"] {
            let mut rule = rows("routing_rule").remove(0);
            rule["destination"] = target.clone();
            rule["conditions"][0]["style"] = json!(style);
            rules.push(rule);
        }
    }
    failed += combinations("routing_rule", "route", rules);
    failed += combinations("routing_default", "workspace", targets);
    let mut bindings = rows("key_binding");
    bindings.push(json!({"key":"f","command":false,"control":true,"option":false,"shift":true}));
    failed += combinations("key_binding", "new_tab", bindings);
    let base = rows("settings").remove(0);
    let example = cases.iter().find(|c| c["kind"] == "settings").unwrap();
    let changed: Value = serde_json::from_str(example["changed"].as_str().unwrap()).unwrap();
    let mut settings = vec![base.clone(), changed.clone()];
    for (field, value) in changed.as_object().unwrap() {
        if matches!(field.as_str(), "site_defaults" | "privacy") {
            for (name, preference) in value.as_object().unwrap() {
                let mut row = base.clone();
                row[field][name] = preference.clone();
                settings.push(row);
            }
        } else {
            let mut row = base.clone();
            row[field] = value.clone();
            settings.push(row);
        }
    }
    failed += combinations("settings", "workspace", settings);
    failed += combinations(
        "last_selected",
        "row",
        vec![json!(0), json!(1), json!(u64::MAX)],
    );
    assert_eq!(failed, 0);
}
