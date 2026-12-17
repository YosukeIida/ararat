mod sync_support;
mod sync_world;
use ararat_core::{
    model::{ItemKind, Op, Record, SplitSide, Theme, Workspace},
    routing::{Destination, SpaceTarget},
    sync::{records::Projection, wire::Key},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use sync_world::*;

struct Rng(u64);
impl Rng {
    fn n(&mut self, k: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % k
    }
}
fn put(w: &mut Workspace, ops: Vec<Op>) -> Vec<Op> {
    for op in &ops {
        w.apply(op);
    }
    ops
}

fn parts(rows: &Projection) -> BTreeMap<(String, String, String), Value> {
    let mut out = BTreeMap::new();
    let mut rows = rows.clone();
    rows.entry(Key::v1("settings", "workspace"))
        .or_insert_with(|| serde_json::to_vec(&ararat_core::model::Settings::default()).unwrap());
    for (key, raw) in &rows {
        let mut v: Value = serde_json::from_slice(raw).unwrap();
        let mut add = |f: &str, v: Value| {
            out.insert((key.kind.clone(), key.id.clone(), f.into()), v);
        };
        match key.kind.as_str() {
            "item" => {
                add("title", v["title"].take());
                add("kind", v["kind"].take());
                v["membership"]["hlc"].take();
                v.as_object_mut().unwrap().remove("title");
                v.as_object_mut().unwrap().remove("kind");
                add("place", v);
            }
            "space" => {
                for (f, x) in v.as_object().unwrap() {
                    add(f, x.clone());
                }
            }
            "routing_rule" => {
                add(
                    "target",
                    serde_json::json!([v["profile"], v["destination"]]),
                );
                add("order", v["order"].clone());
                add("conditions", v["conditions"].clone());
            }
            "settings" => {
                for (f, x) in v.as_object().unwrap() {
                    if matches!(f.as_str(), "site_defaults" | "privacy") {
                        for (g, y) in x.as_object().unwrap() {
                            add(&format!("{f}.{g}"), y.clone());
                        }
                    } else {
                        add(f, x.clone());
                    }
                }
            }
            "last_selected" => {}
            _ => add("", v),
        }
    }
    out
}

fn edit(w: &mut Workspace, r: &mut Rng, tag: &str, ids: &Ids) -> Option<Vec<Op>> {
    let tab = &ids.tabs[r.n(ids.tabs.len())];
    let space = ["home", "trip", "third"][r.n(3)];
    let rule = ["r1", "r2"][r.n(2)];
    Some(match r.n(20) {
        0 | 1 => w.rename_tab(tab, tag).ok()?,
        2 | 3 => w.set_tab_url(tab, &format!("https://{tag}.test")).ok()?,
        4 | 5 => { let to = ["home:pinned", "trip:pinned", "folder", "home:today"][r.n(4)]; w.move_item(tab, to, 0, to == "folder").ok()? }
        6 => w.rename_folder("folder", tag).ok()?,
        7 => w.move_item("folder", ["home:pinned", "trip:pinned"][r.n(2)], 0, false).ok()?,
        8 => { let f = w.split_factors(&ids.split)?; w.set_split_factors(&ids.split, f.into_iter().map(|(i, _)| (i, (1 + r.n(9999)) as f64 / 9973.0)).collect()).ok()? }
        9 => { let mut i = w.items.get(&ids.split)?.clone(); i.title = Some(tag.into()); put(w, vec![Op::Put(Record::Item(i))]) }
        10 => w.rename_space(space, tag).ok()?,
        11 => w.set_space_icon(space, Some(format!("i{}", r.n(999)))).ok()?,
        12 => { let look = serde_json::from_value(serde_json::json!({"colors":[{"red":r.n(1000) as f64/999.0,"green":0.1,"blue":0.2,"x":0.5,"y":0.5}],"opacity":0.7,"grain":0.1,"glass":true,"appearance":"Auto"})).unwrap(); w.set_space_look(space, Some(look)).ok()? }
        13 => w.move_space(space, r.n(3)).ok()?,
        14 => { let mut x = w.routing_rules.get(rule)?.rule.clone(); x.conditions[0].text = format!("{tag}.test"); w.edit_rule(x).ok()? }
        15 => { let mut x = w.routing_rules.get(rule)?.rule.clone(); x.destination = Destination::Space(if r.n(2) == 0 { SpaceTarget::MostRecent } else { SpaceTarget::Space(space.into()) }); w.edit_rule(x).ok()? }
        16 => w.move_rule(rule, r.n(2)).ok()?,
        17 => w.set_theme([Theme::Dark, Theme::Light, Theme::System][r.n(3)]),
        18 => { let s = !w.settings.tooltips_shown; w.set_tooltips_shown(s) }
        _ => { let s = !w.settings.warn_before_quitting; w.set_warn_before_quitting(s) }
    }).filter(|o| !o.is_empty())
}
struct Ids {
    tabs: Vec<String>,
    split: String,
}

#[derive(Default, Debug)]
struct Tally {
    rounds: u64,
    checked: u64,
    rows_by_several: u64,
    same_field: u64,
    restores: u64,
    old_edits: u64,
    by: BTreeMap<String, u64>,
}

fn run(macs: usize, seed: u64, losses: bool, deletions: bool, t: &mut Tally) -> Result<(), String> {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut w = World::new(macs);
    for s in ["trip", "third"] {
        w.macs[0].edit(|x| x.create_space("w", s, s).unwrap());
    }
    w.macs[0].edit(|x| x.show_space("w", "home").unwrap());
    let a = w.macs[0].open_tab("https://a.test");
    let b = w.macs[0].open_tab("https://b.test");
    let p = w.macs[0].open_tab("https://p.test");
    let q = w.macs[0].open_tab("https://q.test");
    w.macs[0].edit(|x| x.make_split(&p, &q, SplitSide::Right).unwrap().0);
    let split = w.macs[0]
        .workspace
        .items
        .values()
        .find(|i| matches!(i.kind, ItemKind::Split { .. }))
        .unwrap()
        .id
        .clone();
    w.macs[0].edit(|x| {
        x.create_folder("folder", "F", "home:pinned", 0, &[])
            .unwrap()
    });
    for id in ["r1", "r2"] {
        w.macs[0].edit(|x| {
            let z = rule(x, id.into(), &Destination::Space(SpaceTarget::MostRecent));
            x.add_rule(z).unwrap()
        });
    }
    w.converge().map_err(|e| format!("{e:?}"))?;
    let ids = Ids {
        tabs: vec![a, b],
        split,
    };
    for round in 0..8 {
        t.rounds += 1;
        let base = parts(&w.macs[0].shared());
        let mut authors = BTreeMap::<(String, String, String), BTreeSet<usize>>::new();
        let mut wanted = BTreeMap::<(String, String, String), Vec<Value>>::new();
        let doomed = (deletions && r.n(2) == 0).then(|| r.n(3));
        let killer = r.n(macs);
        let mut trace = vec![];
        for m in 0..macs {
            for k in 0..1 + r.n(4) {
                w.clock += [1, 1000, 90_000][r.n(3)];
                w.set_clocks();
                let before = parts(&w.macs[m].local());
                let mut next = w.macs[m].workspace.clone();
                let Some(ops) = edit(&mut next, &mut r, &format!("s{seed}r{round}m{m}k{k}"), &ids)
                else {
                    continue;
                };
                w.macs[m].workspace = next;
                w.macs[m].store().write_confirmed(ops).map_err(|e| e.0)?;
                let after = parts(&w.macs[m].local());
                for (key, v) in &after {
                    if before.get(key) != Some(v) {
                        trace.push(format!("mac {m} {key:?} = {v}"));
                        authors.entry(key.clone()).or_default().insert(m);
                        let slot = wanted.entry(key.clone()).or_default();
                        slot.push(v.clone());
                    }
                }
                for key in before.keys().filter(|k| !after.contains_key(*k)) {
                    authors.entry(key.clone()).or_default().insert(m);
                    wanted.entry(key.clone()).or_default();
                }
                if r.n(3) == 0 {
                    w.sync_with(m, Delivery::LostRequest)
                        .map_err(|e| format!("round {round} {e:?}\n{trace:#?}"))?;
                }
            }
            if r.n(3) > 0 {
                w.sync_with(m, Delivery::LostRequest)
                    .map_err(|e| format!("round {round} {e:?}\n{trace:#?}"))?;
            }
        }
        let target = match doomed {
            Some(0) => Some(("item", ids.tabs[0].clone())),
            Some(1) => Some(("routing_rule", "r1".into())),
            Some(2) => Some(("space", "third".to_owned())),
            _ => None,
        };
        let mut restored = BTreeMap::new();
        if let Some((kind, id)) = &target {
            while w.sync(killer).map_err(|e| format!("{e:?}"))? {}
            let keep: Vec<Op> = w.macs[killer]
                .workspace
                .to_ops()
                .into_iter()
                .filter(|o| match o {
                    Op::Put(Record::Item(i)) => {
                        *kind == "item" && i.id == *id
                            || *kind == "space" && i.id.starts_with("third:")
                    }
                    Op::Put(Record::Space(s)) => *kind == "space" && s.id == *id,
                    Op::Put(Record::RoutingRule { rule, .. }) => {
                        *kind == "routing_rule" && rule.id == *id
                    }
                    Op::Put(Record::LastSelected { item, .. }) => *kind == "item" && item == id,
                    _ => false,
                })
                .collect();
            trace.push(format!("mac {killer} deletes and restores {target:?}"));
            for turn in 0..1 + r.n(2) {
                let x = &w.macs[killer].workspace;
                if !(x.items.contains_key(id)
                    || x.routing_rules.contains_key(id)
                    || x.spaces.iter().any(|s| s.id == *id))
                {
                    return Err(format!(
                        "round {round} turn {turn}: {target:?} is missing before the deletion, keep {}\n{trace:#?}",
                        keep.len()
                    ));
                }
                w.macs[killer].edit(|x| match *kind {
                    "item" => {
                        let mut o = x.archive_item(id).unwrap();
                        o.extend(x.delete_archive_item(id).unwrap());
                        o
                    }
                    "space" => x.delete_space(id).unwrap(),
                    _ => x.delete_rule(id).unwrap(),
                });
                if r.n(2) == 0 {
                    trace.push("sent the deletion".into());
                    while w.sync(killer).map_err(|e| format!("{e:?}"))? {}
                }
                if r.n(3) == 0 {
                    trace.push("checkpoint".into());
                    w.receive(killer).map_err(|e| format!("{e:?}"))?;
                    let st = w.macs[killer].store().sync_state().unwrap();
                    w.checkpoint(killer, &st).map_err(|e| format!("{e:?}"))?;
                }
                w.macs[killer].edit(|x| put(x, keep.clone()));
            }
            t.restores += 1;
            restored = parts(&w.macs[killer].local())
                .into_iter()
                .filter(|((k, i, _), _)| k == kind && i == id)
                .collect();
            while w.sync(killer).map_err(|e| format!("{e:?}"))? {}
        }
        let first = r.n(macs);
        while w
            .sync(first)
            .map_err(|e| format!("round {round} {e:?}\n{trace:#?}"))?
        {}
        if r.n(3) == 0 {
            let st = w.macs[first].store().sync_state().unwrap();
            w.checkpoint(first, &st).map_err(|e| format!("{e:?}"))?;
        }
        if losses && r.n(3) == 0 {
            let m = r.n(macs);
            w.reopen_without_pins(m);
        }
        w.converge()
            .map_err(|e| format!("round {round} {e:?}\n{trace:#?}"))?;
        let shared = parts(&w.macs[0].shared());
        let mut several = BTreeMap::<(String, String), BTreeSet<usize>>::new();
        for ((k, i, _), a) in &authors {
            several.entry((k.clone(), i.clone())).or_default().extend(a);
        }
        for (key, a) in &authors {
            let gone = target
                .as_ref()
                .is_some_and(|(k, i)| *k == key.0 && *i == key.1);
            let now = shared.get(key);
            if gone {
                t.old_edits += a.iter().any(|m| *m != killer) as u64;
                if now.is_none() {
                    return Err(format!(
                        "round {round}: the restored row is gone {key:?}\n{trace:#?}"
                    ));
                }
                if now != restored.get(key) {
                    return Err(format!(
                        "round {round}: an edit of the old generation came back {key:?}: {now:?} instead of {:?}\n{trace:#?}",
                        restored.get(key)
                    ));
                }
                continue;
            }
            if key.2 == "place" && target.as_ref().is_some_and(|(k, _)| *k == "space") {
                continue;
            }
            if several[&(key.0.clone(), key.1.clone())].len() > 1 {
                t.rows_by_several += 1;
                *t.by.entry(format!("{}.{}", key.0, key.2)).or_default() += 1;
            }
            if a.len() == 1 {
                t.checked += 1;
                let default_gone = key.0 == "settings" && now.is_none();
                if now != wanted[key].last() && !default_gone {
                    return Err(format!(
                        "round {round}: lost {key:?}: {now:?} instead of {:?}\n{trace:#?}",
                        wanted[key].last()
                    ));
                }
            } else {
                t.same_field += 1;
                let default_gone = key.0 == "settings" && now.is_none();
                if !default_gone && !now.is_some_and(|v| wanted[key].contains(v)) {
                    return Err(format!(
                        "round {round}: mixed {key:?}: {now:?} not in {:?}\n{trace:#?}",
                        wanted[key]
                    ));
                }
            }
        }
        for (key, v) in &base {
            if !authors.contains_key(key)
                && shared.get(key) != Some(v)
                && target.is_none()
                && key.0 != "settings"
            {
                return Err(format!(
                    "round {round}: changed without an edit {key:?}: {:?} from {v}\n{trace:#?}",
                    shared.get(key)
                ));
            }
        }
    }

    Ok(())
}

#[test]
#[ignore]
fn rounds() {
    let seeds: u64 = std::env::var("SEEDS").map_or(100, |v| v.parse().unwrap());
    let next = std::sync::atomic::AtomicU64::new(1);
    let mut fails = BTreeMap::new();
    for (macs, losses, deletions) in [
        (2, false, false),
        (3, false, false),
        (2, true, false),
        (3, true, false),
        (2, false, true),
        (3, false, true),
        (3, true, true),
    ] {
        next.store(1, std::sync::atomic::Ordering::SeqCst);
        let total = std::sync::Mutex::new((Tally::default(), vec![]));
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    loop {
                        let seed = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        if seed > seeds {
                            break;
                        }
                        let mut t = Tally::default();
                        let res = run(macs, seed, losses, deletions, &mut t);
                        let mut g = total.lock().unwrap();
                        g.0.rounds += t.rounds;
                        g.0.checked += t.checked;
                        g.0.rows_by_several += t.rows_by_several;
                        g.0.same_field += t.same_field;
                        g.0.restores += t.restores;
                        g.0.old_edits += t.old_edits;
                        for (k, v) in t.by {
                            *g.0.by.entry(k).or_default() += v;
                        }
                        if let Err(e) = res {
                            g.1.push((seed, e));
                        }
                    }
                });
            }
        });
        let (t, f) = total.into_inner().unwrap();
        eprintln!(
            "{macs} Macs, lost pins {losses}, deletions {deletions}: {} of {seeds} failed; {t:?}",
            f.len()
        );
        for (seed, e) in f.iter().take(2) {
            eprintln!(
                "  seed {seed}: {}",
                e.chars().take(3000).collect::<String>()
            );
        }
        if !f.is_empty() {
            fails.insert((macs, losses, deletions), f.len());
        }
    }
    assert!(fails.is_empty(), "{fails:?}");
}
