use super::*;
use ararat_core::model::{ItemKind, Lifecycle};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! fixture {
    ($name:literal) => {
        ($name, include_str!(concat!("../../../ararat-core/tests/fixtures/legacy-tree/", $name, ".sql")))
    };
}
type Fixture = (&'static str, &'static str);
const ORPHAN: Fixture = fixture!("0.0.9-plain-orphan");
const CYCLE: Fixture = fixture!("0.0.9-plain-cycle");
const PUBLISHING: Fixture = fixture!("0.0.9-publishing-stay");
const UNSENT: Fixture = fixture!("0.0.9-unsent-stay");
const UNCERTAIN: Fixture = fixture!("0.0.9-sealed-stay");
const LATER_SENT: Fixture = fixture!("0.0.10-sent-healthy");
const LATER_UNCERTAIN: Fixture = fixture!("0.0.10-sealed-healthy");
const LATER_PUBLISHING: Fixture = fixture!("0.0.10-publishing-healthy");

const REFUSE: &str = "CREATE TRIGGER refuse BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT,'injected failure'); END;";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Damage { Saved, Cycle, Missing, Empty, EmptyUnloaded, EmptyFolder, All }
use Damage::*;
const DAMAGES: [Damage; 6] = [Cycle, Missing, Empty, EmptyUnloaded, EmptyFolder, All];

fn sql(path: &Path) -> rusqlite::Connection { rusqlite::Connection::open(path).unwrap() }

fn count(path: &Path, query: &str) -> i64 { sql(path).query_row(query, [], |r| r.get(0)).unwrap() }

fn write(path: &Path, fixture: Fixture, damage: Damage) { write_as(path, fixture, damage, "home"); }

fn write_as(path: &Path, fixture: Fixture, damage: Damage, home: &str) {
    let db = sql(path);
    db.execute_batch(&fixture.1.replace("home:", &format!("{home}:")).replace("\"home\"", &format!("\"{home}\""))
        .replace("'home'", &format!("'{home}'"))).unwrap();
    let set = |id: &str, field: &str, value: Option<&str>| assert_eq!(db.execute(
        &format!("UPDATE records SET body=json_set(body,'$.{field}',?2) WHERE kind='item' AND id=?1"),
        rusqlite::params![id, value]).unwrap(), 1, "{} {id}", fixture.0);
    let parent = |id: &str, value| set(id, "membership.parent", value);
    if matches!(damage, Cycle | All) { parent("arc-one", Some("arc-two")); parent("arc-two", Some("arc-one")); }
    if damage == Missing { parent("arc-tab", Some("nowhere")); }
    if matches!(damage, Empty | EmptyUnloaded | All) { parent("arc-tab", None); }
    if damage == Empty { set("arc-tab", "lifecycle", Some("Open")); }
    if damage == EmptyUnloaded { set("arc-tab", "lifecycle", Some("Unloaded")); }
    if matches!(damage, EmptyFolder | All) { parent("notes", None); }
}

type Tabs = BTreeMap<String, (String, Option<String>)>;
fn all_tabs(view: &ararat_core::model::Workspace) -> Tabs {
    view.items.values().filter_map(|item| {
        let ItemKind::Tab { url, .. } = &item.kind else { return None };
        Some((item.id.clone(), (url.clone(), item.title.clone())))
    }).collect()
}

fn stored_tabs(path: &Path) -> Tabs {
    sql(path).prepare("SELECT id,json_extract(body,'$.kind.Tab.url'),json_extract(body,'$.title') FROM records
        WHERE kind='item' AND json_extract(body,'$.kind.Tab.url') IS NOT NULL").unwrap()
        .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?)))).unwrap().map(Result::unwrap).collect()
}

fn sound(a: &WorkspaceStore, path: &Path, tabs: &Tabs, scene: &str) {
    let memory = a.workspace.lock().unwrap().clone();
    memory.check_tree().unwrap_or_else(|e| panic!("{scene}: shown {e}"));
    let stored = a.store.replica_local().unwrap();
    stored.check_tree().unwrap_or_else(|e| panic!("{scene}: stored {e}"));
    assert_eq!(&all_tabs(&memory), tabs, "{scene}");
    assert_eq!(&all_tabs(&stored), tabs, "{scene}");
    for table in ["sync_configuration", "sync_outbox", "sync_initial_publish", "uncaptured_edits"] {
        assert_eq!(count(path, &format!("SELECT count(*) FROM {table}")), 0, "{scene} {table}");
    }
    assert_eq!(count(path, "PRAGMA user_version"), ararat_core::storage::SCHEMA_VERSION, "{scene}");
}

fn genesis(a: &WorkspaceStore, backup: &Path) -> Result<Arc<SyncGenesisAction>, CoreError> {
    a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.display().to_string(), "{}".into())
}

fn every_scene(dir: &Path, fixture: Fixture, damage: Damage) {
    let name = format!("{} {damage:?}", fixture.0);
    let start = |scene: &str| {
        let path = dir.join(format!("{}-{damage:?}-{scene}.sqlite", fixture.0));
        write(&path, fixture, damage);
        assert!(ararat_core::storage::SCHEMA_VERSION > count(&path, "PRAGMA user_version"));
        let tabs = stored_tabs(&path);
        assert!(tabs.len() >= 4, "{name} {}", tabs.len());
        (path, tabs, Arc::new(Mac::default()))
    };
    let usable = |a: &WorkspaceStore, path: &Path, scene: &str| {
        a.register_regular_profiles(vec!["Default".into(), "Profile 1".into()]).unwrap();
        genesis(a, &path.with_extension("genesis")).map(|_| ()).unwrap_or_else(|e| panic!("{name} {scene}: genesis {e}"));
        a.initial_sync_backup(path.with_extension("join").display().to_string()).unwrap();
        a.store.replica_local().unwrap().check_tree().unwrap();
        a.create_tab("w".into(), "https://after.example.com/".into()).unwrap();
    };

    let (path, tabs, mac) = start("open");
    let a = open(&path, mac.clone());
    sound(&a, &path, &tabs, &format!("{name} first launch"));
    drop(a);
    let a = open(&path, mac);
    sound(&a, &path, &tabs, &format!("{name} second launch"));
    usable(&a, &path, "second launch");

    let (path, tabs, mac) = start("refused");
    sql(&path).execute_batch(REFUSE).unwrap();
    let a = open(&path, mac);
    a.workspace.lock().unwrap().check_tree().unwrap();
    assert_eq!(all_tabs(&a.workspace.lock().unwrap()), tabs);
    assert!(sql_tree(&path).is_err(), "{name}: the write was not refused");
    assert!(genesis(&a, &path.with_extension("early")).is_err(), "{name}: a broken tree reached genesis");
    assert!(a.initial_sync_backup(path.with_extension("early-join").display().to_string()).is_err());
    sql(&path).execute_batch("DROP TRIGGER refuse").unwrap();
    genesis(&a, &path.with_extension("retry")).map(|_| ()).unwrap();
    sound(&a, &path, &tabs, &format!("{name} after a refused repair"));
    usable(&a, &path, "after a refused repair");

    let (path, tabs, mac) = start("quit");
    sql(&path).execute_batch(REFUSE).unwrap();
    drop(open(&path, mac.clone()));
    assert_eq!(count(&path, "SELECT count(*) FROM sync_configuration"), 0);
    assert_eq!(count(&path, "PRAGMA user_version"), ararat_core::storage::SCHEMA_VERSION);
    assert!(sql_tree(&path).is_err());
    sql(&path).execute_batch("DROP TRIGGER refuse").unwrap();
    let a = open(&path, mac);
    sound(&a, &path, &tabs, &format!("{name} quit between clearing and repair"));
    usable(&a, &path, "quit between clearing and repair");

    for (scene, trigger) in [
        ("publish", "CREATE TRIGGER stop BEFORE DELETE ON sync_initial_publish BEGIN SELECT RAISE(ABORT,'stopped'); END;"),
        ("configuration", "CREATE TRIGGER stop BEFORE DELETE ON sync_configuration BEGIN SELECT RAISE(ABORT,'stopped'); END;"),
    ] {
        let table = if scene == "publish" { "sync_initial_publish" } else { "sync_configuration" };
        let (path, tabs, mac) = start(scene);
        if count(&path, &format!("SELECT count(*) FROM {table}")) == 0 { continue; }
        let version = count(&path, "PRAGMA user_version");
        sql(&path).execute_batch(trigger).unwrap();
        assert!(ararat_core::storage::Store::open_pinned(&path, None, Arc::new(Platform(mac.clone()))).is_err());
        assert_eq!(count(&path, "PRAGMA user_version"), version);
        assert_eq!(count(&path, &format!("SELECT count(*) FROM {table}")), 1);
        assert_eq!(stored_tabs(&path), tabs);
        sql(&path).execute_batch("DROP TRIGGER stop").unwrap();
        let a = open(&path, mac);
        sound(&a, &path, &tabs, &format!("{name} stopped while clearing {scene}"));
        usable(&a, &path, "stopped while clearing");
    }
}

fn sql_tree(path: &Path) -> Result<(), String> {
    let mut view = ararat_core::model::Workspace::default();
    for (kind, id, body) in sql(path).prepare("SELECT kind,id,body FROM records").unwrap()
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).unwrap().map(Result::unwrap) {
        let Some(kind) = ararat_core::model::Kind::parse(&kind) else { continue };
        view.apply(&Op::Put(Record::parse(kind, &id, &body).unwrap()));
    }
    view.check_tree()
}

#[test]
fn trees_broken_in_0_0_9_are_repaired_before_a_group_is_made() {
    FIXED_TIME.store(true, SeqCst);
    let dir = test_folder::create();
    for fixture in [ORPHAN, CYCLE, PUBLISHING, UNSENT, UNCERTAIN] { every_scene(&dir, fixture, Saved); }
}

#[test]
fn damaged_trees_from_0_0_10_are_repaired_before_a_group_is_made() {
    FIXED_TIME.store(true, SeqCst);
    let dir = test_folder::create();
    for fixture in [LATER_SENT, LATER_UNCERTAIN, LATER_PUBLISHING] {
        for damage in DAMAGES { every_scene(&dir, fixture, damage); }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Role { Creator, Invited, Phrase }
use Role::*;

fn syncs(fixture: Fixture, damage: Damage, role: Role) {
    let (a, mac, dir, group, b, other);
    let tabs;
    let legacy = |dir: &Path, mac: &Arc<Mac>| {
        let path = dir.join("legacy.sqlite");
        write_as(&path, fixture, damage, if role == Creator { "home" } else { "old" });
        let tabs = stored_tabs(&path);
        let w = open(&path, mac.clone());
        sound(&w, &path, &tabs, fixture.0);
        w.register_regular_profiles(vec!["Default".into(), "Profile 1".into()]).unwrap();
        (w, tabs)
    };
    let (mut ka, mut kb);
    if role == Creator {
        FIXED_TIME.store(true, SeqCst);
        dir = populated_workspace(0).2;
        mac = Arc::new(Mac::default());
        (a, tabs) = legacy(&dir, &mac);
        let backup = dir.join("before").display().to_string();
        let g = genesis(&a, Path::new(&backup)).unwrap();
        let request = &g.genesis.request;
        let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
        group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone()).unwrap();
        let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
        group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
        assert_eq!(drain(&a, &mac, &group), 0);
        (b, other) = second(&dir, "b");
    } else {
        (a, mac, dir, group) = creator();
        other = Arc::new(Mac::default());
        (b, tabs) = legacy(&dir, &other);
    }
    ka = group.credential_bytes().unwrap();
    let backup = dir.join("joining").display().to_string();
    if role == Phrase {
        stage_recovery(&b, &other, &group, backup, vec![]).unwrap();
        kb = finish_phrase_install(&b, &other);
    } else {
        let joined = admit(&a, &mac, &group, &b, &other, backup);
        let default = a.store.replica_local().unwrap().logical_profile_id("Default").unwrap();
        install_with_profile(&joined, &other, default).unwrap();
        kb = joined.1.credential_bytes().unwrap();
    }
    let mut settle = || for _ in 0..3 {
        advance(61_000);
        settle_copy(&b, &other, &mut kb);
        settle_copy(&a, &mac, &mut ka);
    };
    settle();
    let kept = |w: &WorkspaceStore, stage: &str| {
        let view = w.store.replica_local().unwrap();
        view.check_tree().unwrap();
        let now = all_tabs(&view);
        for (id, (url, _)) in &tabs { assert_eq!(now.get(id).map(|t| &t.0), Some(url), "{} {stage}", fixture.0); }
    };
    for w in [&a, &b] { kept(w, "joined"); }
    same_contents(&a, &b);
    let (old, new) = if role == Creator { (&a, &b) } else { (&b, &a) };
    for id in tabs.keys() { old.rename_tab("w".into(), id.clone(), format!("Old Mac {id}")).unwrap(); }
    old.delete_folder("w".into(), "notes".into()).unwrap();
    let folders: Vec<_> = {
        let view = old.store.replica_local().unwrap();
        view.items.values().filter(|i| matches!(i.kind, ItemKind::Folder) && i.lifecycle != Lifecycle::Archived
            && !view.is_archived(&i.id)).map(|i| i.id.clone()).collect()
    };
    settle();
    for id in tabs.keys() {
        assert_eq!(new.store.replica_local().unwrap().items[id].title.as_deref(), Some(format!("Old Mac {id}").as_str()));
        new.rename_tab("w".into(), id.clone(), format!("New Mac {id}")).unwrap();
    }
    for id in folders {
        if new.store.replica_local().unwrap().items.contains_key(&id) { new.delete_folder("w".into(), id).unwrap(); }
    }
    new.create_tab("w".into(), "https://last.example.com/".into()).unwrap();
    settle();
    for w in [&a, &b] {
        kept(w, "edited");
        assert_eq!(w.replica_pending().unwrap().edits, 0);
        assert!(w.store.replica_local().unwrap().items.values().filter(|i| tabs.contains_key(&i.id)).all(|i| i.title == Some(format!("New Mac {}", i.id))));
    }
    same_contents(&a, &b);
}

macro_rules! synced {
    ($($name:ident: $fixture:ident $damage:ident $role:ident;)*) => { $(#[test] #[ignore] fn $name() { syncs($fixture, $damage, $role); })* };
}
synced! {
    create_from_orphan: ORPHAN Saved Creator;
    create_from_cycle: CYCLE Saved Creator;
    create_from_publishing: PUBLISHING Saved Creator;
    create_from_unsent: UNSENT Saved Creator;
    create_from_uncertain: UNCERTAIN Saved Creator;
    create_from_later_cycle: LATER_SENT Cycle Creator;
    create_from_later_missing: LATER_UNCERTAIN Missing Creator;
    create_from_later_empty: LATER_PUBLISHING Empty Creator;
    create_from_later_all: LATER_SENT All Creator;
    invite_orphan: ORPHAN Saved Invited;
    invite_cycle: CYCLE Saved Invited;
    invite_publishing: PUBLISHING Saved Invited;
    invite_unsent: UNSENT Saved Invited;
    invite_uncertain: UNCERTAIN Saved Invited;
    invite_later_cycle: LATER_SENT Cycle Invited;
    invite_later_missing: LATER_UNCERTAIN Missing Invited;
    invite_later_empty: LATER_PUBLISHING Empty Invited;
    invite_later_all: LATER_SENT All Invited;
    phrase_orphan: ORPHAN Saved Phrase;
    phrase_cycle: CYCLE Saved Phrase;
    phrase_unsent: UNSENT Saved Phrase;
    phrase_later_all: LATER_SENT All Phrase;
}

fn publish_old_rule(fixture: Fixture, expected: &str) {
    FIXED_TIME.store(true, SeqCst);
    let dir = test_folder::create();
    let path = dir.join("before-upgrade.sqlite");
    write(&path, fixture, Saved);
    sql(&path).execute("INSERT INTO records VALUES('routing_rule','probe',?1)", [serde_json::json!({
        "order":"V", "conditions":[{"style":"Contains", "text":"probe.test"}],
        "destination":{"Space":{"Space":"home"}}, "profile":{"Named":"Profile 1"}
    }).to_string()]).unwrap();
    let mac = Arc::new(Mac::default());
    let w = open(&path, mac.clone());
    w.register_regular_profiles(vec!["Default".into(), "Profile 1".into()]).unwrap();
    if expected == "safe" {
        w.create_space_in_profile("w".into(), "Safe".into(), "safe".into(), "Profile 1".into()).unwrap();
    }
    assert_eq!(w.route("https://probe.test/".into()).destination, crate::Destination::Space(crate::SpaceTarget::Space(expected.into())));
    let group = initial_rule::publish(&w, &mac, &dir, false).unwrap();
    initial_rule::check_late(&w, &mac, &dir, &group, expected);
}

#[test]
#[ignore]
fn publish_rule_from_009() { publish_old_rule(ORPHAN, "space-x"); }

#[test]
#[ignore]
fn publish_rule_from_010() { publish_old_rule(LATER_SENT, "safe"); }
