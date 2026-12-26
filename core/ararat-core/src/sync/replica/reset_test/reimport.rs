use super::*;
use crate::sync::{merge::Dot, wire::Clock};

fn deleted(mac: &mut Replica<'_>, key: Key) -> Result<()> {
    let device = [3; 32];
    mac.image.state.merge_verified(
        Dot { epoch: 1, device, incarnation: [4; 16], seq: 1 }, &[],
        Clock { millis: 11, counter: 0, device },
        vec![Operation { key, verb: Verb::Delete, body: None }],
    )?;
    Ok(())
}

fn workspace() -> Workspace {
    let mut ws = Workspace::default();
    ws.profile_bindings
        .insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws
}

#[test]
fn reimported_space_does_not_raise_a_tab_notice() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let before = workspace();
    let mut ws = before.clone();
    ws.create_space("w", "Home", "home").unwrap();
    deleted(&mut mac, Key::v1("space", "home"))?;
    mac.queue_workspace(&before, &ws)?;
    let due = mac.blocked_restores();
    assert!(!due.is_empty());
    mac.discard_due(due.into_iter().collect())?;
    assert!(mac.notices().is_empty(), "{:?}", mac.notices());
    Ok(())
}

#[test]
fn reimported_tab_notifies_once_after_edits() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut ws = workspace();
    ws.create_space("w", "Home", "home").unwrap();
    let before = ws.clone();
    ws.create_tab("w", "https://gone.test/").unwrap();
    let gone = Key::v1("item", ws.selected("w").unwrap());
    deleted(&mut mac, gone.clone())?;
    mac.queue_workspace(&before, &ws)?;
    let mut edited = ws.clone();
    edited.create_tab("w", "https://other.test/").unwrap();
    mac.queue_workspace(&ws, &edited)?;
    let due = mac.blocked_restores();
    mac.discard_due(due.into_iter().collect())?;
    assert!(matches!(mac.notices(), [Notice::RestoreDiscarded { key, .. }] if *key == gone));
    let due = mac.blocked_restores();
    assert!(due.is_empty());
    mac.discard_due(due.into_iter().collect())?;
    assert_eq!(mac.notices().len(), 1);
    Ok(())
}
