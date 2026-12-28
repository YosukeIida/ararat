use super::*;
use crate::storage::INITIAL_MEET_RULE_ID;
use serde_json::json;

#[derive(Default, Serialize)]
pub(super) struct KeptProfile {
    pub label: String,
    pub spaces: usize,
    pub tabs: usize,
    pub folders: usize,
    pub splits: usize,
    pub rules: usize,
    pub from_archive: usize,
    pub recreated: usize,
}

fn short(text: &str) -> String {
    if text.chars().count() > 80 {
        format!("{}…", text.chars().take(79).collect::<String>())
    } else {
        text.to_owned()
    }
}

fn conditions(value: &Value, display: fn(&str) -> String) -> String {
    value.as_array().into_iter().flatten()
        .map(|c| format!("{} {}", c["style"].as_str().unwrap_or("Contains"), display(c["text"].as_str().unwrap_or(""))))
        .collect::<Vec<_>>().join(", ")
}

fn list(names: &[String]) -> String {
    let first = names.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > 4 {
        format!("{first} and {} more", names.len() - 4)
    } else {
        first
    }
}

fn words(text: &str) -> String {
    let mut result = String::new();
    for ch in text.chars() {
        if ch == '_' {
            result.push(' ');
        } else if ch.is_uppercase() && !result.is_empty() {
            result.push(' ');
            result.extend(ch.to_lowercase());
        } else if result.is_empty() {
            result.extend(ch.to_uppercase());
        } else {
            result.push(ch);
        }
    }
    result
}

fn command(id: &str) -> String {
    crate::key_bindings::commands()
        .into_iter()
        .find(|c| c.id == id)
        .map(|c| c.title)
        .unwrap_or("Shortcut".into())
}

fn chord(value: &Value) -> String {
    let Some(key) = value["key"].as_str() else {
        return "Disabled".into();
    };
    let mut label = String::new();
    for (modifier, glyph) in [
        ("control", "⌃"),
        ("option", "⌥"),
        ("shift", "⇧"),
        ("command", "⌘"),
    ] {
        if value[modifier] == true {
            label.push_str(glyph);
        }
    }
    label.push_str(&match key {
        " " => "Space".into(),
        "\t" => "Tab".into(),
        "\r" => "Return".into(),
        "\u{1b}" => "Escape".into(),
        "\u{7f}" => "Delete".into(),
        _ => key.to_uppercase(),
    });
    label
}

pub(in crate::sync) struct Catalog {
    rows: BTreeMap<Key, Value>,
    owner: BTreeMap<String, String>,
}

impl Catalog {
    pub(in crate::sync) fn new(records: &Projection) -> Result<Self> {
        let owner = owners(&spaces(records)?, &items(records)?);
        let mut rows = BTreeMap::new();
        for (key, raw) in records {
            if key.schema == 1 && records::known(&key.kind) {
                rows.insert(key.clone(), serde_json::from_slice(raw)?);
            }
        }
        Ok(Self { rows, owner })
    }

    fn get(&self, kind: &str, id: &str) -> &Value {
        self.rows.get(&Key::v1(kind, id)).unwrap_or(&Value::Null)
    }

    fn label(&self, key: &Key) -> String {
        let row = self.get(&key.kind, &key.id);
        let text = match key.kind.as_str() {
            "profile_name" => {
                let name = row["name"].as_str().unwrap_or("Profile");
                if row["user_renamed"] != true
                    && (name.starts_with("Profile ") || name.starts_with("Sync-"))
                {
                    "Profile"
                } else {
                    name
                }
            }
            "space" => row["title"].as_str().unwrap_or("Space"),
            "item" => row["title"]
                .as_str()
                .or(row["kind"]["saved_title"].as_str())
                .or(row["kind"]["url"].as_str())
                .unwrap_or(match row["kind"]["type"].as_str() {
                    Some("folder") => "Folder",
                    Some("split") => "Split view",
                    _ => "Tab",
                }),
            "routing_rule"
                if key.id == INITIAL_MEET_RULE_ID
                    && row["conditions"][0]["text"] == "meet.google.com" =>
            {
                "Google Meet"
            }
            "routing_rule" => row["conditions"][0]["text"].as_str().unwrap_or("Link rule"),
            "routing_default" => "Default link destination",
            "key_binding" => return command(&key.id),
            "archive_after" => {
                return format!(
                    "Archive Today tabs in {}",
                    self.label(&Key::v1("profile_name", &key.id))
                );
            }
            "settings" => "Settings",
            _ => "Workspace change",
        };
        short(text)
    }

    fn addition(&self, key: &Key) -> String {
        let kind = match key.kind.as_str() {
            "item" => match self.get("item", &key.id)["kind"]["type"].as_str() {
                Some("folder") => "folder",
                Some("split") => "split view",
                _ => "tab",
            },
            "routing_rule" => "link rule",
            "space" => "space",
            _ => return self.label(key),
        };
        format!("{kind} {}", self.label(key))
    }

    fn options(&self) -> Value {
        let mut profiles = vec![];

        for key in self.rows.keys() {
            if key.kind == "profile_name" && self.get("profile_deletion", &key.id).is_null() {
                let names: Vec<_> = self
                    .rows
                    .iter()
                    .filter(|(k, v)| k.kind == "space" && v["profile"] == key.id)
                    .map(|(k, _)| self.label(k))
                    .collect();
                let mut label = self.label(key);
                if !names.is_empty() {
                    label.push_str(" (");
                    label.push_str(&list(&names));
                    label.push(')');
                }
                profiles.push(json!({"id":key.id,"label":label}));
            }
        }
        json!({"profiles":profiles})
    }

    fn affected(&self, space: &str) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|(key, row)| {
                if key.kind == "item"
                    && row["kind"]["type"] == "tab"
                    && self.owner.get(&key.id).is_some_and(|id| id == space)
                {
                    let mut label = self.label(key);
                    if row["state"] == "archived" {
                        label.push_str(" (archived)");
                    }
                    return Some(label);
                }
                if key.kind == "routing_rule" && row["destination"]["id"] == space {
                    return Some(format!("{} links", self.label(key)));
                }
                None
            })
            .collect()
    }

    fn oversized(&self, key: &Key) -> Value {
        let row = self.get(&key.kind, &key.id);
        let parent = row["membership"]["parent"].as_str().unwrap_or("");
        let split = self.get("item", parent)["kind"]["type"] == "split";
        let (allowed, advice) = match key.kind.as_str() {
            "item" if split || row["kind"]["type"] == "split" => {
                (false, "Undo the split and try again.")
            }
            "item" if row["kind"]["type"] == "tab" => {
                (true, "Shorten the tab name or address and try again.")
            }
            "item" => (false, "Shorten the folder name and try again."),
            "space" => (
                false,
                "Shorten the space name or undo a large move and try again.",
            ),
            "profile_name" => (false, "Shorten the profile name and try again."),
            "routing_rule" | "routing_default" => (true, "Shorten the link rule and try again."),
            "settings" | "archive_after" => (true, "Simplify these settings and try again."),
            _ => (false, "Reduce the size of this change and try again."),
        };
        json!({"key":key,"name":self.label(key),"allowed":allowed,"advice":advice})
    }

    fn value(&self, field: &str, v: &Value) -> String {
        if field == "source_today" {
            return self
                .owner
                .get(v.as_str().unwrap_or(""))
                .map(|id| self.label(&Key::v1("space", id)))
                .unwrap_or("Archive".into());
        }
        if field == "profile" {
            return self.label(&Key::v1("profile_name", v.as_str().unwrap_or("")));
        }
        if let Some(id) = v["Space"].as_str().or(v["id"].as_str()) {
            return self.label(&Key::v1("space", id));
        }
        if let Some(profile) = v["profile"].as_str() {
            return format!(
                "Little Window · {}",
                self.label(&Key::v1("profile_name", profile))
            );
        }
        if v["type"] == "most_recent" {
            return "Most recent space".into();
        }
        if field == "membership" {
            let parent = v["parent"].as_str().unwrap_or("");
            let position = self
                .rows
                .iter()
                .filter(|(k, row)| {
                    k.kind == "item"
                        && row["membership"]["parent"] == parent
                        && row["membership"]["order"].as_str() < v["order"].as_str()
                })
                .count()
                + 1;
            if self.get("item", parent).is_object() {
                return format!(
                    "{} · position {position}",
                    self.label(&Key::v1("item", parent))
                );
            }
            if let Some(id) = self.owner.get(parent) {
                let space = self.get("space", id);
                let section = if space["today"] == parent {
                    "Today"
                } else if space["pinned"] == parent {
                    "Pinned"
                } else {
                    "Favorites"
                };
                return format!(
                    "{} · {section} · position {position}",
                    self.label(&Key::v1("space", id))
                );
            }
            return "Archive".into();
        }
        if field == "kind" && v["type"] == "split" {
            let widths = v["width_factors"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|pair| format!("{:.2}", pair[1].as_f64().unwrap_or_default()))
                .collect::<Vec<_>>()
                .join(" / ");
            return format!("{} {widths}", v["orientation"].as_str().unwrap_or("Split"));
        }
        if field == "conditions" {
            return conditions(v, short);
        }
        if field == "look" {
            let colors = v["colors"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|color| {
                    let channel = |name: &str| {
                        (color[name].as_f64().unwrap_or_default() * 255.).round() as u8
                    };
                    format!(
                        "#{:02X}{:02X}{:02X}",
                        channel("red"),
                        channel("green"),
                        channel("blue")
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            return format!(
                "{} · {colors}",
                v["appearance"].as_str().unwrap_or("Space colors")
            );
        }
        match v {
            Value::String(s) if matches!(field, "name" | "title" | "icon" | "kind.url") => short(s),
            Value::String(s) => match s.as_str() {
                "Hours12" => "12 hours".into(),
                "Hours24" => "24 hours".into(),
                "Days7" => "7 days".into(),
                "Days30" => "30 days".into(),
                _ => words(s),
            },
            Value::Bool(b) => {
                if *b {
                    "On".into()
                } else {
                    "Off".into()
                }
            }
            Value::Object(fields) => fields
                .iter()
                .map(|(k, v)| format!("{} · {}", words(k), self.value(k, v)))
                .collect::<Vec<_>>()
                .join(", "),
            _ => "Use default".into(),
        }
    }
}

impl Preview {
    pub fn review(&self) -> Result<Value> {
        let local = Catalog::new(&self.source.iter().cloned().collect())?;
        let shared = Catalog::new(&self.remote.iter().cloned().collect())?;
        let mut summary = Vec::new();
        if self.rejoin.remove_or_archive > 0 {
            summary.push(format!("Remove or archive on this Mac · {}", self.rejoin.remove_or_archive));
        }
        for (id, profile) in &self.kept_profiles {
            if self.rejoin.verified.iter().any(|tab| {
                let row = local.get("item", tab);
                row["kind"]["type"] == "tab" && row["profile"] == *id
                    && shared.get("item", tab)["profile"] == *id && self.mapping.id(tab) == *tab
            }) {
                summary.push(format!(
                    "If you also share “{}” from another Mac, tabs the two Macs have in common may move to the other Mac’s new profile. Settings → Profiles lists the spaces in each profile. Your sign-ins stay in the original profile on this Mac.",
                    profile.label
                ));
            }
        }
        let mut questions = vec![];
        let mut blockers = vec![];
        let mut missing = vec![];
        for c in &self.conflicts {
            let key = &c.key;
            let field = c.field.as_str();
            match field {
                "directory" => {
                    missing.push(key.id.clone());
                    continue;
                }
                "schema" => {
                    blockers.push("Some changes need a newer version of Ararat. Update Ararat on both Macs and try again.".to_owned());
                    continue;
                }
                "retired_profile" => {
                    let name = self.retired_profile_labels.get(&key.id)
                        .map(String::as_str)
                        .or_else(|| local.get("profile_name", &key.id)["name"].as_str())
                        .unwrap_or("Profile");
                    let survivor = local.rows.iter().any(|(other, row)| {
                        other.kind == "space"
                            && row["profile"] != key.id
                            && row["profile"].as_str().is_some_and(|id| {
                                local.get("profile_deletion", id).is_null()
                                    && shared
                                        .get("profile_deletion", &self.mapping.profile(id))
                                        .is_null()
                            })
                    });
                    if !survivor {
                        blockers.push(format!("“{name}” was deleted from sync. To keep it on this Mac, choose Review Later. To join, first create a space in another profile, then open this review again."));
                        continue;
                    }
                    let mut message = format!(
                        "{name} was deleted from sync. Choose Review Later to keep your local data."
                    );
                    if local.get("profile_deletion", &key.id).is_null() {
                        message.push_str(&format!("\n\nOnly if you also want to delete {name} on this Mac: this permanently removes its passwords, history, cookies, extensions, settings and link rules. In Settings → Spaces, use Delete Space for each of its spaces. In Settings → Profiles, choose Delete Profile for {name}. Restore its tabs from Archive to the profile you want, then choose Review Workspace Merge in Sync."));
                    }
                    blockers.push(message);
                    continue;
                }
                _ => (),
            }
            let name = local.label(key);
            let mut detail = String::new();
            let mut left = local.value(field, &c.local);
            let mut right = shared.value(field, &c.remote);
            if field == "membership" && left == right {
                left = format!("This Mac · {left}");
                right = format!("Other Macs · {right}");
            }
            if field == "profile" {
                if let Some(id) = c.local.as_str()
                    && shared.get("profile_name", id).is_object()
                {
                    left = shared.value(field, &c.local);
                }
            }
            if field == "order" {
                let position = |side: &Catalog, order: &Value| {
                    let rank = side
                        .rows
                        .iter()
                        .filter(|(k, row)| {
                            k.kind == key.kind && row["order"].as_str() < order.as_str()
                        })
                        .count()
                        + 1;
                    format!("Position {rank}")
                };
                left = position(&local, &c.local);
                right = position(&shared, &c.remote);
            }
            let title = match (key.kind.as_str(), field) {
                ("key_binding", "") => {
                    left = chord(&c.local);
                    right = chord(&c.remote);
                    format!("Shortcut for {name}")
                }
                ("key_binding", _) => {
                    left = command(c.local.as_str().unwrap_or(""));
                    right = command(c.remote.as_str().unwrap_or(""));
                    format!(
                        "Which command should use {}?",
                        chord(local.get("key_binding", &key.id))
                    )
                }
                ("routing_rule", "route") => {
                    let route = |side: &Catalog, v: &Value| {
                        let profile = &v["profile"];
                        let names = if shared
                            .get("profile_name", profile.as_str().unwrap_or(""))
                            .is_object()
                        {
                            &shared
                        } else {
                            side
                        };
                        format!(
                            "{} · {}",
                            names.value("profile", profile),
                            side.value("destination", &v["destination"])
                        )
                    };
                    left = route(&local, &c.local);
                    right = route(&shared, &c.remote);
                    detail = "This choice applies to all Macs.".into();
                    format!("Where should {name} links open?")
                }
                ("routing_rule", "profile") => {
                    detail = "This choice applies to all Macs.".into();
                    format!("Which profile should open {name} links?")
                }
                ("space", "profile") => {
                    let a = local.affected(&key.id);
                    let b = shared.affected(&key.id);
                    detail = format!(
                        "Choosing this Mac moves {}. Choosing the other Macs moves {}.",
                        if b.is_empty() {
                            "the shared space".into()
                        } else {
                            b.join(", ")
                        },
                        if a.is_empty() {
                            "the local space".into()
                        } else {
                            a.join(", ")
                        }
                    );
                    format!("Which profile should open {name}?")
                }
                ("settings", _) => words(field.rsplit('.').next().unwrap()),
                ("archive_after", _) => name.clone(),
                ("item", "kind.url") => name.clone(),
                ("item", "kind") => "Split layout".into(),
                ("item", "membership") => format!("Where should {name} go?"),
                ("profile_name", "name") => {
                    left = local.label(key);
                    right = shared.label(&Key::v1("profile_name", &self.mapping.profile(&key.id)));
                    "Profile name".into()
                }
                ("space", "title") => "What should this space be called?".into(),
                ("item", "title") => match local.get("item", &key.id)["kind"]["type"].as_str() {
                    Some("tab") => "What should this tab be called?".into(),
                    _ => format!("Name for {name}"),
                },

                (_, "") => name.clone(),
                _ => format!("{name} · {}", words(field)),
            };
            let result = match (key.kind.as_str(), field) {
                ("space", "title") => "Space name".into(),
                ("item", "title") if local.get("item", &key.id)["kind"]["type"] == "tab" => {
                    "Tab name".into()
                }
                ("routing_rule", "profile") => format!("Profile for {name} links"),
                ("space", "profile") => format!("Profile for {name}"),
                ("item", "membership") => format!("Location of {name}"),
                ("key_binding", field) if field.starts_with("shortcut.") => {
                    format!("Shortcut {}", chord(local.get("key_binding", &key.id)))
                }
                _ => title.clone(),
            };
            questions.push(json!({"key":key,"field":field,"title":title,"result":result,"detail":detail,"local":left,"shared":right}));
        }
        let additions: BTreeSet<_> = self.added.iter().collect();
        let mut outgoing = vec![];
        let mut incoming = vec![];
        let mut kept = vec![];
        let mut saved_local = vec![];
        let mut mapped = BTreeSet::new();
        for (key, row) in &local.rows {
            let mut target = key.clone();
            target.id = match key.kind.as_str() {
                "profile_name" | "archive_after" => self.mapping.profile(&key.id),
                "item" | "space" => self.mapping.id(&key.id),
                _ => key.id.clone(),
            };
            mapped.insert(target.clone());
            if self.saved_local.contains(key)
                && matches!(key.kind.as_str(), "item" | "space" | "routing_rule" | "routing_default" | "settings" | "archive_after")
                && row["kind"]["type"] != "split"
                && !row["profile"].as_str().is_some_and(|id| self.original_exclusions.contains(&Key::v1("profile_name", id)))
                && !local.owner.get(&key.id).is_some_and(|id| self.original_exclusions.contains(&Key::v1("space", id)))
                && !row["membership"]["parent"].as_str().and_then(|id| {
                    let parent = local.get("item", id);
                    if parent["kind"]["type"] == "split" { parent["membership"]["parent"].as_str() } else { Some(id) }
                }).is_some_and(|id| self.original_exclusions.contains(&Key::v1("item", id)))
            {
                saved_local.push(json!({"key":key, "name":local.addition(key)}));
            }
            if self.original_exclusions.contains(key) {
                if !matches!(key.kind.as_str(), "last_selected" | "profile_deletion") {
                    kept.push(local.label(key));
                }
                continue;
            }
            if key.kind == "item"
                && target != *key
                && shared.get("item", &key.id).is_object()
                && row["state"] != shared.get("item", &key.id)["state"]
            {
                summary.push(format!(
                    "Keep a second copy of {} because one copy is archived.",
                    local.label(key)
                ));
            }
            if matches!(key.kind.as_str(), "space" | "item" | "routing_rule")
                && additions.contains(&target)
            {
                outgoing.push(local.addition(key));
            }
        }
        for key in shared.rows.keys().filter(|k| {
            matches!(k.kind.as_str(), "item" | "space" | "routing_rule") && !mapped.contains(*k) && !self.rejoin.removed.contains(*k)
        }) {
            incoming.push(shared.addition(key));
        }
        if !incoming.is_empty() {
            summary.push(format!("Add to this Mac · {}", list(&incoming)));
        }
        if !kept.is_empty() {
            summary.push(format!("Keep on This Mac · {}", list(&kept)));
        }
        if !outgoing.is_empty() {
            summary.push(format!("Share with other Macs · {}", list(&outgoing)));
        }
        if !self.matched_spaces.is_empty() {
            summary.push(format!(
                "Matched spaces · {}",
                list(
                    &self
                        .matched_spaces
                        .iter()
                        .map(|(from, id)| {
                            if self.choices.values.iter().any(|v| {
                                v.key == Key::v1("space", from)
                                    && v.field == "title"
                                    && v.choice == Choice::Local
                            }) {
                                local.label(&Key::v1("space", from))
                            } else {
                                shared.label(&Key::v1("space", id))
                            }
                        })
                        .collect::<Vec<_>>()
                )
            ));
        }
        if self.meet_removed && !local.get("routing_rule", INITIAL_MEET_RULE_ID).is_null() {
            summary.push("The Google Meet link rule was deleted on another Mac and will be removed from this Mac too.".into());
        } else if !shared.rows.is_empty()
            && local.get("routing_rule", INITIAL_MEET_RULE_ID).is_null()
                != shared.get("routing_rule", INITIAL_MEET_RULE_ID).is_null()
        {
            summary.push(
                "The Google Meet link rule will return on the Mac where it was missing.".into(),
            );
        }
        let defaults = serde_json::to_value(Settings::default())?;
        let a = local.get("settings", "workspace");
        let b = shared.get("settings", "workspace");
        let mut setting = |field: &str, default: &Value, a: &Value, b: &Value| {
            let l = a.get(field).unwrap_or(default);
            let r = b.get(field).unwrap_or(default);
            if l != r && (l == default || r == default) && !self.original_exclusions.contains(&Key::v1("settings", "workspace")) {
                let value = if l == default {
                    shared.value(field, r)
                } else {
                    local.value(field, l)
                };
                summary.push(format!(
                    "Changed on one Mac, used on all: {} · {value}",
                    words(field)
                ));
            }
        };
        for (field, default) in defaults.as_object().unwrap() {
            if matches!(field.as_str(), "privacy" | "site_defaults")
                && let Some(fields) = default.as_object()
            {
                for (name, value) in fields {
                    setting(name, value, &a[field], &b[field]);
                }
            } else {
                setting(field, default, a, b);
            }
        }
        for (from, to, local_source) in [(&local, &shared, true), (&shared, &local, false)] {
            for (key, v) in &from.rows {
                if local_source && self.original_exclusions.contains(key) { continue; }
                if key.kind == "key_binding" && !crate::key_bindings::known_command(&key.id) { continue; }
                if !matches!(
                    key.kind.as_str(),
                    "key_binding" | "routing_default" | "archive_after"
                ) {
                    continue;
                }
                let id = if key.kind == "archive_after" && local_source {
                    self.mapping.profile(&key.id)
                } else {
                    key.id.clone()
                };
                if to.rows.contains_key(&Key::v1(&key.kind, &id))
                    || self.conflicts.iter().any(|c| {
                        c.key == *key || (c.key.kind == "key_binding" && c.remote == key.id)
                    })
                {
                    continue;
                }
                if key.kind == "archive_after"
                    && self.mapping.profiles.iter().any(|(l, r)| {
                        r == &key.id && local.rows.contains_key(&Key::v1("archive_after", l))
                    })
                {
                    continue;
                }
                let mut prefix = "Changed on one Mac, used on all: ";
                let value = if key.kind == "key_binding" {
                    let selected = self
                        .batches
                        .iter()
                        .flatten()
                        .find(|op| op.key == *key)
                        .and_then(|op| op.body.as_deref())
                        .map(serde_json::from_slice::<Value>)
                        .transpose()?;
                    if selected.as_ref().is_some_and(|value| value != v) {
                        prefix = "";
                    }
                    chord(selected.as_ref().unwrap_or(v))
                } else {
                    from.value("", v)
                };
                summary.push(format!("{prefix}{} · {value}", from.label(key)));
            }
        }
        let mut large: BTreeSet<_> = self.too_large.iter().map(|key| match key.kind.as_str() {
            "last_selected" => Key::v1("item", &key.id),
            "profile_deletion" => Key::v1("profile_name", &key.id),
            _ => key.clone(),
        }).collect();
        if !large.is_empty() {
            for (from, to) in &self.mapping.ids {
                if large.remove(&Key::v1("item", to)) {
                    large.insert(Key::v1("item", from));
                }
            }
        }
        let oversized: Vec<_> = large
            .iter()
            .map(|key| {
                if key.kind == "space" && self.rebound.contains(key) {
                    json!({"key":key,"name":shared.label(key),"allowed":false,
                        "advice":"This profile change is too large to send. Choose the shared profile to continue."})
                } else {
                    let row = local.get(&key.kind, &key.id);
                    if key.kind == "item" && row["kind"]["type"] == "folder"
                        && row["profile"].as_str().is_some_and(|id| self.choices.kept.contains_key(id))
                    {
                        json!({"key":key,"name":local.label(key),"allowed":true,
                            "advice":"Move some tabs out of this folder and try again, choose Keep on This Mac to exclude the folder and its contents, or choose Review Later."})
                    } else {
                        local.oversized(key)
                    }
                }
            })
            .collect();
        let sidebar = self.saved_local.iter().filter(|key| matches!(key.kind.as_str(), "space" | "item"));
        Ok(
            json!({"local_rows":local.local_rows(sidebar, &self.original_exclusions, &large), "saved_local":saved_local,"kept_profiles":self.kept_profiles,"choices":self.choices,"mapping_options":{"local":local.options(),"shared":shared.options()},"profiles":self.mapping.profiles,"missing":missing,"questions":questions,"summary":summary,"oversized":oversized,"blockers":blockers}),
        )
    }
}

impl Catalog {
    pub(in crate::sync) fn deleted_profile(&self, key: &Key) -> bool {
        matches!(key.kind.as_str(), "space" | "routing_rule")
            && self.get(&key.kind, &key.id)["profile"].as_str()
                .is_some_and(|id| self.rows.contains_key(&Key::v1("profile_deletion", id)))
    }

    pub(in crate::sync) fn local_rows<'a>(&self, saved: impl IntoIterator<Item = &'a Key>, kept: &BTreeSet<Key>, large: &BTreeSet<Key>) -> Vec<Value> {
        let mut rows = Vec::new();
        for key in saved {
            let row = self.get(&key.kind, &key.id);
            if row.is_null() && key.kind != "settings" { continue; }
            let kind = match key.kind.as_str() {
                "space" => "Space",
                "routing_rule" => "Link rule",
                "routing_default" => "Default link destination",
                "settings" => "Settings",
                "item" => match row["kind"]["type"].as_str() {
                    Some("split") => continue,
                    Some("folder") => "Folder",
                    _ => "Tab",
                },
                _ => continue,
            };
            let space = match key.kind.as_str() {
                "space" => Some(&key.id),
                "item" => self.owner.get(&key.id),
                _ => None,
            };
            let name = match key.kind.as_str() {
                "routing_rule" => format!("{} → {}", conditions(&row["conditions"], str::to_owned), self.value("destination", &row["destination"])),
                "routing_default" => self.value("destination", row),
                "settings" if row.is_null() => "All synced settings (defaults)".into(),
                "settings" => "All synced settings".into(),
                _ => row["title"].as_str().or(row["kind"]["saved_title"].as_str()).unwrap_or(kind).to_owned(),
            };
            rows.push(json!({
                "reason": self.deleted_profile(key).then_some("Its profile was deleted. This item will stay on this Mac."),
                "key": key, "kind": kind, "name": name, "url": row["kind"]["url"],
                "space": space, "group": space.map(|id| &self.get("space", id)["title"]),
                "kept": kept.contains(key), "oversized": large.contains(key).then(|| self.oversized(key)),
            }));
        }
        rows
    }
}
