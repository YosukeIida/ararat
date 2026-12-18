use super::*;
use serde_json::{Value, json};

const SPACE_FIELDS: [(&str, &str); 5] = [
    ("space_profile", "profile"),
    ("space_order", "order"),
    ("space_icon", "icon"),
    ("space_title", "title"),
    ("space_look", "look"),
];

const SETTINGS: &[&str] = &[
    "setting_new_tab_row_shown",
    "setting_space_scroll_direction",
    "setting_tooltips_shown",
    "setting_little_window_open_in",
    "setting_little_window_close_after",
    "setting_theme",
    "setting_startup",
    "setting_warn_before_quitting",
    "setting_site_defaults_camera",
    "setting_site_defaults_microphone",
    "setting_site_defaults_location",
    "setting_site_defaults_notifications",
    "setting_site_defaults_popups",
    "setting_site_defaults_automatic_downloads",
    "setting_site_defaults_sound",
    "setting_site_defaults_auto_picture_in_picture",
    "setting_privacy_third_party_cookies",
    "setting_privacy_global_privacy_control",
    "setting_privacy_history_retention",
];

fn setting<'a>(row: &'a mut Value, kind: &str) -> &'a mut Value {
    let name = &kind["setting_".len()..];
    for group in ["site_defaults", "privacy"] {
        if let Some(field) = name.strip_prefix(group).and_then(|s| s.strip_prefix('_')) {
            return &mut row[group][field];
        }
    }
    &mut row[name]
}

pub(crate) fn owner(kind: &str) -> Option<&'static str> {
    match kind {
        "item" | "item_title" | "item_place" | "item_page" | "item_layout" => Some("item"),
        "space" | "space_profile" | "space_title" | "space_icon" | "space_look" | "space_order" => {
            Some("space")
        }
        "routing_rule" | "rule_target" | "rule_conditions" | "rule_order" => Some("routing_rule"),
        k if SETTINGS.contains(&k) => Some("settings"),
        _ => None,
    }
}

type Parts<'a> = BTreeMap<&'a str, Value>;

fn parts(kind: &str, raw: &[u8]) -> Result<Parts<'static>> {
    let mut row = json::value(raw)?;
    Ok(match kind {
        "item" => {
            let mut content = row
                .as_object_mut()
                .and_then(|r| r.remove("kind"))
                .ok_or_else(|| invalid("Missing item kind"))?;
            let ty = content
                .as_object_mut()
                .and_then(|c| c.remove("type"))
                .ok_or_else(|| invalid("Missing item type"))?;
            let title = row
                .as_object_mut()
                .ok_or_else(|| invalid("Invalid item"))?
                .remove("title")
                .ok_or_else(|| invalid("Missing title"))?;
            let mut p = Parts::from([("item_place", row), ("item_title", title)]);
            match ty.as_str() {
                Some("tab") => {
                    p.insert("item_page", content);
                }
                Some("split") => {
                    p.insert("item_layout", content);
                }
                Some("folder") => {}
                _ => return Err(invalid("Invalid item type")),
            }
            p.insert("item", ty);
            p
        }
        "space" => {
            let mut p = Parts::new();
            for (name, field) in SPACE_FIELDS {
                p.insert(
                    name,
                    row.as_object_mut()
                        .and_then(|r| r.remove(field))
                        .ok_or_else(|| invalid("Incomplete space"))?,
                );
            }
            p.insert("space", row);
            p
        }
        "routing_rule" => Parts::from([
            ("routing_rule", json!(true)),
            (
                "rule_target",
                json!({"profile":row["profile"],"destination":row["destination"]}),
            ),
            ("rule_order", row["order"].take()),
            ("rule_conditions", row["conditions"].take()),
        ]),
        "settings" => SETTINGS
            .iter()
            .map(|&k| (k, setting(&mut row, k).take()))
            .collect(),
        _ => return Err(invalid("Unknown row type")),
    })
}

fn join(kind: &str, mut p: Parts) -> Result<Vec<u8>> {
    let missing = || invalid("Incomplete sync record");
    let mut take = |k: &str| p.remove(k).ok_or_else(missing);
    let row = match kind {
        "item" => {
            let ty = take("item")?;
            let mut content = match ty.as_str() {
                Some("tab") => take("item_page")?,
                Some("split") => take("item_layout")?,
                Some("folder") => json!({}),
                _ => return Err(missing()),
            };
            let mut row = take("item_place")?;
            insert(&mut content, "type", ty)?;
            insert(&mut row, "kind", content)?;
            insert(&mut row, "title", take("item_title")?)?;
            row
        }
        "space" => {
            let mut row = take("space")?;
            for (k, f) in SPACE_FIELDS {
                insert(&mut row, f, take(k)?)?;
            }
            row
        }
        "routing_rule" => {
            if take("routing_rule")? != true {
                return Err(missing());
            }
            let mut row = take("rule_target")?;
            insert(&mut row, "order", take("rule_order")?)?;
            insert(&mut row, "conditions", take("rule_conditions")?)?;
            row
        }
        "settings" => {
            let mut row = serde_json::to_value(Settings::default())?;
            for &k in SETTINGS {
                if let Some(v) = p.remove(k) {
                    *setting(&mut row, k) = v;
                }
            }
            row
        }
        _ => return Err(missing()),
    };
    if !p.is_empty() {
        return Err(invalid("Unexpected sync field"));
    }
    Ok(serde_json::to_vec(&row)?)
}

fn insert(row: &mut Value, k: &str, v: Value) -> Result<()> {
    if row
        .as_object_mut()
        .ok_or_else(|| invalid("Expected object"))?
        .insert(k.into(), v)
        .is_some()
    {
        return Err(invalid("Duplicate sync field"));
    }
    Ok(())
}

pub fn expand(op: &Operation, current: Option<&[u8]>) -> Result<Vec<Operation>> {
    let kind = op.key.kind.as_str();
    if kind == "last_selected" && op.verb == Verb::Delete {
        return Ok(Vec::new());
    }

    if op.key.schema != 1 || !(entity(kind) || kind == "settings") {
        return Ok(vec![op.clone()]);
    }
    let before = current
        .map(|b| parts(kind, b))
        .transpose()?
        .unwrap_or_default();
    let mut after = op
        .body
        .as_deref()
        .map(|b| parts(kind, b))
        .transpose()?
        .unwrap_or_default();
    let mut out = Vec::new();
    if kind == "settings" {
        let defaults = parts(kind, &serde_json::to_vec(&Settings::default())?)?;
        for &k in SETTINGS {
            let new = after.get(k).unwrap_or(&defaults[k]);
            if new == before.get(k).unwrap_or(&defaults[k]) {
                continue;
            }
            let reset = new == &defaults[k];
            out.push(Operation {
                key: Key::v1(k, &op.key.id),
                verb: if reset { Verb::Delete } else { Verb::Put },
                body: if reset {
                    None
                } else {
                    Some(serde_json::to_vec(new)?)
                },
            });
        }
        return Ok(out);
    }
    if op.verb == Verb::Put && before.get(kind) != after.get(kind) {
        return Err(invalid("Cannot change entity identity"));
    }
    if op.verb == Verb::Delete {
        after = before.clone();
        if kind == "item" {
            out.push(Operation {
                key: Key::v1("last_selected", &op.key.id),
                verb: Verb::Delete,
                body: None,
            });
        }
    }

    for (k, v) in after {
        if op.verb == Verb::Put && before.get(k) == Some(&v) {
            continue;
        }
        out.push(Operation {
            key: Key::v1(k, &op.key.id),
            verb: op.verb,
            body: if op.verb == Verb::Delete {
                None
            } else {
                Some(serde_json::to_vec(&v)?)
            },
        });
    }
    Ok(out)
}

pub(crate) fn rows<'a>(
    ops: impl IntoIterator<Item = &'a Operation>,
    old: &BTreeMap<&Key, &[u8]>,
    snapshot: bool,
) -> Result<Vec<Operation>> {
    let mut groups = BTreeMap::<Key, BTreeMap<&str, &Operation>>::new();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for op in ops {
        if !seen.insert(&op.key)
            || op.key.id.is_empty()
            || op.key.kind.is_empty()
            || (op.verb == Verb::Delete) != op.body.is_none()
        {
            return Err(invalid("Invalid or duplicate sync operation"));
        }
        if op.key.schema == 1 && op.key.kind == "settings" {
            return Err(invalid("Invalid settings record"));
        }
        if op.key.schema == 1
            && let Some(kind) = owner(&op.key.kind)
        {
            let group = groups.entry(Key::v1(kind, &op.key.id)).or_default();
            group.insert(&op.key.kind, op);
        } else {
            out.push(op.clone());
        }
    }
    for (key, group) in groups {
        let kind = key.kind.as_str();
        validate_key(&key)?;
        let root = group.get(kind);
        let verb = root.map_or(Verb::Put, |r| r.verb);
        let prior = old.get(&key).copied();
        let settings = kind == "settings";
        if !settings && (root.is_some() && verb == Verb::Put || root.is_none() && prior.is_none()) {
            return Err(invalid("Invalid existence operation"));
        }
        let mut p = prior
            .map(|b| parts(kind, b))
            .transpose()?
            .unwrap_or_default();
        if verb == Verb::Delete {
            if (!snapshot && (group.len() != p.len() || p.keys().any(|k| !group.contains_key(*k))))
                || group.values().any(|op| op.verb != Verb::Delete)
            {
                return Err(invalid("Incomplete deletion"));
            }
            out.push(Operation {
                key,
                verb,
                body: None,
            });
            continue;
        }
        for (k, op) in group {
            if settings {
                if !matches!(op.verb, Verb::Put | Verb::Delete) {
                    return Err(invalid("Invalid setting verb"));
                }
            } else if !snapshot && op.verb != verb {
                return Err(invalid("Mixed field verbs"));
            }

            if let Some(b) = &op.body {
                p.insert(k, json::value(b)?);
            } else {
                p.remove(k);
            }
        }
        if settings && p.is_empty() {
            out.push(Operation {
                key,
                verb: Verb::Delete,
                body: None,
            });
            continue;
        }
        let raw = join(kind, p)?;
        let body = parse(&key, &raw)?.ok_or_else(|| invalid("Unknown row"))?;
        out.push(Operation {
            key,
            verb,
            body: Some(serde_json::to_vec(&body)?),
        });
    }
    Ok(out)
}

pub(super) fn reapply_settings(
    edit: &Edit,
    current: Option<&[u8]>,
) -> std::result::Result<Option<Vec<u8>>, ApplyError> {
    let defaults = serde_json::to_vec(&Settings::default())?;
    let values = |raw: Option<&[u8]>| parts("settings", raw.unwrap_or(&defaults));
    let before = values(edit.before.as_deref())?;
    let mut merged = values(current)?;
    for (key, value) in values(edit.after.as_deref())? {
        if before[key] != value {
            merged.insert(key, value);
        }
    }
    let settings: Settings = serde_json::from_slice(&join("settings", merged)?)
        .map_err(|e| edit.conflict(current, e.into()))?;
    Ok((settings != Settings::default())
        .then(|| serde_json::to_vec(&settings))
        .transpose()?)
}

#[test]
fn field_groups_match_typed_rows_on_mutated_json() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../tests/fixtures/sync-v1/records.json")).unwrap();
    for case in cases {
        let kind = case["kind"].as_str().unwrap();
        let id = case["id"].as_str().unwrap();
        let key = Key::v1(kind, id);
        let raw = case["json"].as_str().unwrap();
        let verb = if entity(kind) { Verb::Create } else { Verb::Put };
        let op = Operation { key: key.clone(), body: Some(raw.as_bytes().to_vec()), verb };
        let ops = expand(&op, None).unwrap();
        let accepts = |ops: &[Operation]| -> Result<()> {
            for row in rows(ops, &BTreeMap::new(), false)? {
                if let Some(body) = row.body {
                    parse(&row.key, &body)?;
                }
            }
            Ok(())
        };
        accepts(&ops).unwrap();
        for (i, part) in ops.iter().enumerate() {
            let body = part.body.as_ref().unwrap();
            if let Value::Object(object) = serde_json::from_slice(body).unwrap() {
                let reversed = object.iter().rev()
                    .map(|(k, v)| format!("{k:?}:{v}"))
                    .collect::<Vec<_>>().join(",");
                let mut reordered = ops.clone();
                reordered[i].body = Some(format!("{{{reversed}}}").into_bytes());
                accepts(&reordered).unwrap();
                for (field, value) in object {
                    let mut bad = ops.clone();
                    let duplicate = format!("{{{field:?}:{value},{reversed}}}");
                    bad[i].body = Some(duplicate.into_bytes());
                    assert!(accepts(&bad).is_err(), "{:?} {field}", part.key);
                    if value.is_null() {
                        let mut missing: Value = serde_json::from_slice(body).unwrap();
                        missing.as_object_mut().unwrap().remove(&field);
                        bad[i].body = Some(serde_json::to_vec(&missing).unwrap());
                        assert!(accepts(&bad).is_err(), "{:?} {field}", part.key);
                    }
                }
            }
            let mut mutations = vec![
                [body.as_slice(), b" null"].concat(),
                br#""\ud800""#.to_vec(),
                vec![b'"', 255, b'"'],
                br#"{"x":[{"a":0,"\u0061":1}]}"#.to_vec(),
            ];
            if body.starts_with(b"{") {
                mutations.push([br#"{"unknown":null,"#.as_slice(), &body[1..]].concat());
            }
            for bad in mutations {
                let mut changed = ops.clone();
                changed[i].body = Some(bad);
                assert!(accepts(&changed).is_err(), "{:?}", part.key);
            }
            if part.key.kind == "item_place" {
                for n in ["1.0", "1e0", "18446744073709551616", "-1", "null", "1e999", "1"] {
                    let replace = |s: &str| s.replace("\"millis\":1000", &format!("\"millis\":{n}"));
                    let typed = replace(raw);
                    assert_ne!(typed, raw);
                    let mut changed = ops.clone();
                    changed[i].body = Some(replace(std::str::from_utf8(body).unwrap()).into_bytes());
                    assert_eq!(accepts(&changed).is_ok(), parse(&key, typed.as_bytes()).is_ok(), "{n}");
                }
            }
        }
    }
}
