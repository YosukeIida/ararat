use super::*;
use crate::sync::store::local_keys;
use crate::storage::Store;
use crate::sync::initial::Choices;
use std::sync::Arc;

fn joined(ws: &Workspace, choices: Choices) -> Result<(tempfile::TempDir, std::path::PathBuf, Arc<Pins>, Device, crate::sync::initial::Preview)> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = Arc::new(Pins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(ws.to_ops())?;
    let preview = install_rejoin(&store, dir.path(), Map::default(), State::default(), choices)?;
    let writer = store.with_replica(|mac| Ok(mac.image.pin.stored.local))?;
    Ok((dir, path, pins, writer, preview))
}

#[test]
fn repairing_the_sync_position_keeps_shared_tabs_syncing() -> Result<()> {
    let (_dir, path, pins, writer, first) = joined(&first_join_workspace(), Choices::default())?;
    let db = Connection::open(&path)?;
    db.execute_batch("UPDATE sync_replica SET anchor=x'ff';
        INSERT INTO sync_local_key VALUES ('unknown','one')")?;
    let (store, _) = Store::open_pinned(&path, None, pins).unwrap();
    assert_eq!(store.replica_damage(Some(writer))?, Some(LocalDamage::Position));
    store.repair_replica(Some(writer), LocalDamage::Position)?;
    let id = first.mapping.id("one");
    store.write_confirmed(store.replica_local()?.set_tab_url(&id, "https://edited.test/").unwrap())?;
    assert!(captured(&db, 0)?.iter().any(|(_, intent)| intent.ops.iter().any(|op| op.key == Key::v1("item", &id))));
    Ok(())
}

#[test]
fn broken_exclusion_storage_requires_review_before_repair() -> Result<()> {
    for corruption in [
        "INSERT INTO sync_local_key VALUES (CAST(x'ff' AS TEXT),'one')",
        "INSERT INTO sync_local_key VALUES ('item',x'ff')",
        "DROP TABLE sync_local_key",
    ] {
        let (_dir, path, pins, writer, _) = joined(&first_join_workspace(), Choices::default())?;
        let db = Connection::open(&path)?;
        db.execute_batch("UPDATE sync_replica SET anchor=x'ff'")?;
        db.execute_batch(corruption)?;
        let (store, _) = Store::open_pinned(&path, None, pins).unwrap();
        assert_eq!(store.replica_damage(Some(writer))?, Some(LocalDamage::Membership), "{corruption}");
        assert!(store.repair_replica(Some(writer), LocalDamage::Position).is_err());
        store.repair_replica(None, LocalDamage::Membership)?;
        let review = store.creation_preflight(None, &Choices::default())?;
        assert!(!review.added.iter().any(|key| key.kind == "item"));
        assert!(!review.review()?["saved_local"].as_array().unwrap().is_empty());
    }
    Ok(())
}

#[test]
fn repairing_the_sync_position_keeps_settings_private_after_a_reset() -> Result<()> {
    let mut ws = first_join_workspace();
    ws.settings.tooltips_shown = false;
    let private = ws.settings.clone();
    let mut choices = Choices::default();
    choices.keep_local.insert(Key::v1("settings", "workspace"));
    let (_dir, path, pins, writer, _) = joined(&ws, choices)?;
    let db = Connection::open(&path)?;
    let put = |s| crate::model::Op::Put(crate::model::Record::Settings(s));
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(vec![put(Default::default())])?;
    drop(store);
    db.execute_batch("UPDATE sync_replica SET anchor=x'ff'")?;
    let (store, _) = Store::open_pinned(&path, None, pins).unwrap();
    store.repair_replica(Some(writer), LocalDamage::Position)?;
    store.write_confirmed(vec![put(private)])?;
    assert!(captured(&db, 0)?.is_empty());
    Ok(())
}

#[test]
fn every_tab_can_be_included_again_after_unreadable_exclusions() -> Result<()> {
    let mut ws = first_join_workspace();
    with_split(&mut ws);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = Arc::new(Pins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(ws.to_ops())?;
    *pins.0.lock().unwrap() = Some(vec![1]);
    Connection::open(&path)?.execute("INSERT INTO sync_local_key VALUES ('unknown','one')", [])?;
    store.repair_replica(None, LocalDamage::State)?;
    *pins.0.lock().unwrap() = None;
    let mut review = store.creation_preflight(None, &Choices::default())?;
    assert!(!review.added.iter().any(|key| key.kind == "item"));
    loop {
        let mut choices = review.choices.clone();
        for row in review.review()?["saved_local"].as_array().unwrap() {
            choices.keep_local.remove(&serde_json::from_value::<Key>(row["key"].clone())?);
        }
        if choices.keep_local == review.choices.keep_local { break; }
        review = store.creation_preflight(None, &choices)?;
    }
    assert!(review.local_only.is_empty(), "{:?}", review.local_only);
    for id in ["split", "one", "two"] {
        assert!(review.added.contains(&Key::v1("item", id)));
    }
    Ok(())
}

#[test]
fn including_a_moved_folder_keeps_its_private_child_through_repair_and_restart() -> Result<()> {
    let mut ws = first_join_workspace();
    ws.rename_tab("spec", "Secret tab").unwrap();
    let choices = Choices { keep_local: BTreeSet::from([Key::v1("item", "folder"), Key::v1("item", "spec")]), ..Default::default() };
    let (_dir, path, pins, writer, first) = joined(&ws, choices)?;
    let db = Connection::open(&path)?;
    db.execute_batch("UPDATE sync_replica SET anchor=x'ff'")?;
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.repair_replica(Some(writer), LocalDamage::Position)?;
    let folder = Key::v1("item", &first.mapping.id("folder"));
    let tab = Key::v1("item", &first.mapping.id("spec"));
    let mut local = store.replica_local()?;
    store.write_confirmed(local.move_item(&folder.id, "home:pinned", 0, false).unwrap())?;
    let blocked = store.include_local(BTreeSet::from([tab.clone()]), None)?;
    assert!(blocked["rows"].as_array().unwrap().iter().all(|r| r["kept"] == true && r["space"] == "home"));
    let selected = BTreeSet::from([folder.clone()]);
    let review = store.include_local(selected.clone(), None)?;
    let token = review["approval"].as_str().unwrap().to_string();
    let before = captured(&db, 0)?.len();
    db.execute_batch("CREATE TRIGGER interrupt BEFORE DELETE ON sync_local_key BEGIN SELECT RAISE(ABORT,'stop'); END;")?;
    assert!(store.include_local(selected.clone(), Some(token.clone())).is_err());
    assert_eq!(captured(&db, 0)?.len(), before);
    assert!(local_keys(&db)?.contains(&folder));
    db.execute_batch("DROP TRIGGER interrupt")?;
    store.write_confirmed(local.rename_folder(&folder.id, "Updated").unwrap())?;
    assert!(store.include_local(selected.clone(), Some(token)).is_err());
    let review = store.include_local(selected.clone(), None)?;
    store.include_local(selected, Some(review["approval"].as_str().unwrap().into()))?;
    drop(store);
    let (store, mut local) = Store::open_pinned(&path, None, pins).unwrap();
    assert!(!local_keys(&db)?.contains(&folder));
    assert!(local_keys(&db)?.contains(&tab));
    let mut published = first;
    published.batches = store.with_replica(|mac| Ok(mac.image.queue.iter().map(|i| i.ops.clone()).collect()))?;
    let other = published_join(State::default(), &Workspace::default(), &published)?;
    let rows = crate::sync::initial::remote_records(&other);
    assert!(!rows.contains_key(&tab));
    for raw in rows.values() {
        let text = String::from_utf8_lossy(raw);
        assert!(!text.contains("Secret tab") && !text.contains("spec.test"));
    }
    let there = other.workspace(&local)?;
    assert_eq!(there.items[&folder.id].title, local.items[&folder.id].title);
    assert_eq!(there.items[&folder.id].membership.parent, local.items[&folder.id].membership.parent);
    assert_eq!(there.items[&folder.id].membership.order, local.items[&folder.id].membership.order);
    store.write_confirmed(local.delete_folder(&folder.id).unwrap())?;
    assert!(store.local_sync_rows()?.as_array().unwrap().iter().any(|r| r["name"] == "Secret tab"));
    assert!(local_keys(&db)?.contains(&tab));
    Ok(())
}

#[test]
fn including_a_space_skips_only_the_page_that_is_too_large() -> Result<()> {
    let choices = Choices { keep_local: BTreeSet::from([Key::v1("space", "extra")]), ..Default::default() };
    let (_dir, path, pins, _, first) = joined(&first_join_workspace(), choices)?;
    let (store, mut local) = Store::open_pinned(&path, None, pins).unwrap();
    let id = first.mapping.id("spec");
    store.write_confirmed(local.set_tab_url(&id, &format!("https://large.test/{}", "x".repeat(1024 * 1024))).unwrap())?;
    let selected: BTreeSet<Key> = store.local_sync_rows()?.as_array().unwrap().iter()
        .filter(|row| row["space"] == first.mapping.id("extra"))
        .map(|row| serde_json::from_value(row["key"].clone()).unwrap()).collect();
    let review = store.include_local(selected.clone(), None)?;
    let rows = review["rows"].as_array().unwrap();
    assert!(rows.iter().any(|row| row["key"]["id"] == id && row["oversized"].is_object() && row["kept"] == true));
    assert!(rows.iter().any(|row| row["kind"] == "Folder" && row["kept"] == false));
    store.include_local(selected, Some(review["approval"].as_str().unwrap().into()))?;
    assert!(store.sync_kept_here("item".into(), id)?);
    assert!(!store.sync_kept_here("space".into(), first.mapping.id("extra"))?);
    Ok(())
}
