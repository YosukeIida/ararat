use super::*;
use crate::model::{ProfileId, SplitSide};
use crate::sync::{
    initial::{
        Choice, Choices, Resolution, publication_operations, remote_records, replica_preview,
    },
    wire,
};

fn answer(n: u8) -> Choices {
    let mut choices = Choices::default();
    choices
        .kept
        .insert(wire::hex(&[4; 16]), wire::hex(&[n; 16]));
    choices
}

fn workspace() -> Workspace {
    let mut base = rejoin_workspace();
    base.profile_bindings
        .insert("Profile 1".into(), ProfileId([5; 16]));
    base.profile_names
        .insert("Profile 1".into(), base.profile_names["Default"].clone());
    for op in base
        .create_space_in_profile_ops("Live", "live", "Profile 1")
        .unwrap()
    {
        base.apply(&op);
    }
    base
}

fn retire(base: &Workspace) -> Workspace {
    let mut shared = base.clone();
    shared.delete_space("extra").unwrap();
    shared.delete_space("home").unwrap();
    shared.profile_names.remove("Default");
    shared.profile_bindings.remove("Default");
    shared.retired_profiles.insert(ProfileId([4; 16]));
    shared
}

fn states(base: &Workspace, shared: &Workspace) -> Result<(State, State)> {
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), base, 1, None)?;
    let mut remote = prior.clone();
    publish_rejoin(&mut remote, base, shared, 2, None)?;
    Ok((prior, remote))
}

#[test]
fn archive_reuses_the_entire_split_and_keeps_distinct_space_roots() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    let widths = vec![(tab.clone(), 0.3), (split.pane.clone(), 0.7)];
    base.set_split_factors(&split.split, widths.clone())
        .unwrap();
    base.create_folder(
        "folder",
        "Folder",
        "extra:pinned",
        0,
        std::slice::from_ref(&split.split),
    )
    .unwrap();
    let (prior, remote) = states(&base, &retire(&base))?;
    let preview = |n| replica_preview([1; 16], &base, &answer(n), &remote, Some(&prior));
    let review = preview(7)?;
    assert!(review.ready(), "{:?}", review.conflicts);
    assert_ne!(review.mapping.id("extra"), "extra");
    assert_ne!(review.mapping.id("extra"), preview(8)?.mapping.id("extra"));
    for id in ["folder", &split.split, &tab, &split.pane] {
        assert_eq!(review.mapping.id(id), id);
        let op = review
            .batches
            .iter()
            .flatten()
            .find(|op| op.key == Key::v1("item", id))
            .unwrap();
        let item: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
        assert_eq!(item.profile, wire::hex(&[7; 16]));
        if let records::ItemBodyKind::Split { width_factors, .. } = item.kind {
            assert_eq!(width_factors, widths);
        }
    }
    let unrelated = replica_preview([2; 16], &base, &answer(7), &remote, None)?;
    assert_ne!(unrelated.mapping.id(&tab), tab);
    Ok(())
}

#[test]
fn restored_on_another_mac_requires_a_location_answer() -> Result<()> {
    let base = workspace();
    let tab = base.selected("w").unwrap();
    let mut shared = retire(&base);
    shared
        .restore_item_in_profile("w", tab, Some("Profile 1"))
        .unwrap();
    let (prior, remote) = states(&base, &shared)?;
    let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
    let mut c = answer(7);
    let question = preview(&c)?;
    assert!(!question.ready());
    let key = Key::v1("item", tab);
    assert!(
        question
            .conflicts
            .iter()
            .any(|q| q.key == key && q.field == "membership")
    );
    for choice in [Choice::Local, Choice::Remote] {
        c.values = vec![Resolution {
            key: key.clone(),
            field: "membership".into(),
            choice,
        }];
        let review = preview(&c)?;
        assert!(review.ready(), "{:?}", review.conflicts);
        assert_eq!(review.mapping.id(tab), tab);
        assert_eq!(
            review.batches.iter().flatten().any(|o| o.key == key),
            choice == Choice::Local
        );
    }
    Ok(())
}

#[test]
fn independent_shares_converge_with_one_copy_of_every_common_item() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    base.create_folder(
        "folder",
        "Folder",
        "extra:pinned",
        0,
        std::slice::from_ref(&split.split),
    )
    .unwrap();
    let (prior, remote) = states(&base, &retire(&base))?;
    let current = remote_records(&remote);
    let send = |n| -> Result<_> {
        let preview = replica_preview([1; 16], &base, &answer(n), &remote, Some(&prior))?;
        assert!(preview.ready());
        assert_eq!(preview.batches.len(), 1);
        let clock = Clock {
            millis: 3,
            counter: 0,
            device: [n; 32],
        };
        let mut fields = Vec::new();
        for op in publication_operations(preview.batches[0].clone(), &current, clock)? {
            fields.extend(records::expand(
                &op,
                current.get(&op.key).map(Vec::as_slice),
            )?);
        }
        Ok((clock, fields))
    };
    let a = send(7)?;
    let b = send(8)?;
    let receive = |order: [&(Clock, Vec<wire::Operation>); 2]| -> Result<_> {
        let mut peer = remote.clone();
        for (clock, fields) in order {
            peer.merge_verified(
                Dot {
                    epoch: 1,
                    device: clock.device,
                    seq: 1,
                }
                .into(),
                &[Dot {
                    epoch: 1,
                    device: [1; 32],
                    seq: 2,
                }
                .into()],
                *clock,
                fields.clone(),
            )?;
        }
        Ok(remote_records(&peer))
    };
    let rows = receive([&a, &b])?;
    assert_eq!(rows, receive([&b, &a])?);
    assert_eq!(rows.keys().filter(|k| k.kind == "item").count(), 4);
    for id in ["folder", &tab, &split.split, &split.pane] {
        let row: records::ItemBody = serde_json::from_slice(&rows[&Key::v1("item", id)])?;
        assert_eq!(row.profile, wire::hex(&[8; 16]));
    }
    Ok(())
}

#[test]
fn individually_deleted_tab_is_recreated_with_its_selection() -> Result<()> {
    let base = workspace();
    let id = base.selected("w").unwrap();
    let mut shared = retire(&base);
    shared.delete_archive_item(id).unwrap();
    let (prior, remote) = states(&base, &shared)?;
    let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
    assert!(review.ready());
    let new = review.mapping.id(id);
    assert_ne!(new, id);
    assert!(
        review
            .batches
            .iter()
            .flatten()
            .any(|o| o.key == Key::v1("item", &new))
    );
    Ok(())
}
