use super::*;
use crate::{
    storage::{self, Store},
    sync::{
        crypto::Epoch,
        initial::{self, Choices, Preview},
        store::read_backup,
    },
};
use std::{path::Path, sync::atomic::Ordering};

pub(in crate::sync) fn creator_head(epoch: &Epoch, seed: &Digest) -> Result<Value> {
    let signer = digest(&crypto::public_key(seed));
    if epoch.epoch() != 1 || epoch.revision() != 1 || !epoch.can_mark_initial_ready(signer) {
        return Err(invalid("Expected the creator of an unchanged group"));
    }
    Manifest {
        scope: array([
            uint(2),
            bytes(epoch.generation()),
            bytes(epoch.group()),
            uint(1),
            uint(1),
            bytes(epoch.roster_tip()),
        ]),
        revision: 1,
        positions: array([]),
        root: state_root(Tree::default().root(), epoch.base(), &[]),
        transition: epoch.roster_tip(),
        parent: None,
        signer,
    }
    .sign(seed)
}

pub struct Creator<'a> {
    pub(super) pairing: Option<(Digest, bool)>,
    pub(super) pin: StatePin,
    pub(super) directory: Directory,
    pub(super) map: Map,
    pub(super) state: State,
    pub(super) group: Group,
    pub(super) client: &'a Client<'a>,
}

fn version(local: &Workspace) -> Result<Digest> {
    let bindings: BTreeMap<_, _> = local.profile_bindings.iter().collect();
    Ok(digest(&pack(&(records::project(local)?, bindings))?))
}

impl<'a> Creator<'a> {
    pub fn verify(client: &'a Client<'a>, epoch: &Epoch, content: &Digest) -> Result<Self> {
        if !client.matches_state(epoch.group(), epoch.generation()) {
            return Err(invalid("Invalid creator session"));
        }
        let head = creator_head(epoch, &client.signing)?;
        let read = crypto::epoch_key(content, epoch.group(), 1, "relay");
        let seconds = client.time()?;
        let reply = client.state_request(
            1,
            &read,
            seconds,
            "page",
            encode(&array([uint(1), uint(1), Value::Bool(false)])),
        )?;
        if reply.status != 200 {
            return Err(super::super::Error::http(reply.status));
        }
        let cursor = array([bytes(epoch.base()), uint(1), uint(1), bytes([255; 32])]);
        if reply.body
            != encode(&array([
                head.clone(),
                array([]),
                array([]),
                cursor,
                Value::Bool(true),
                Value::Null,
            ]))
        {
            return Err(invalid(
                "The initial group changed. Review the workspace again.",
            ));
        }
        let directory = Directory {
            base: epoch.base(),
            entries: vec![],
        };
        let key = crypto::public_key(&client.signing);
        let incarnation = epoch.roster_tip()[..16].try_into().unwrap();
        let pin = StatePin::from_trusted(
            &encode(&head),
            vec![(key, incarnation)],
            &directory,
            digest(&key),
        )?;
        Ok(Self {
            pairing: None,
            pin,
            directory,
            map: Map {
                items: Default::default(),
                bitmap: vec![],
            },
            state: State::default(),
            group: epoch.group(),
            client,
        })
    }

    fn review(&self, backup: &Path, choices: &Choices) -> Result<(Preview, Digest)> {
        let local = read_backup(backup)?;
        let baseline = version(&local)?;
        let mut preview = initial::replica_preview(self.group, &local, choices, &self.state)?;
        preview.approved_content = digest(&pack(&(
            self.pin.hash(),
            self.pairing.map(|(anchor, _)| anchor),
            backup,
            baseline,
            preview.approved_content,
        ))?);
        Ok((preview, baseline))
    }

    pub fn preview(&self, backup: &Path, choices: &Choices) -> Result<Preview> {
        Ok(self.review(backup, choices)?.0)
    }

    pub fn install(
        self,
        store: &Store,
        backup: &Path,
        choices: &Choices,
        approval: Digest,
    ) -> Result<()> {
        let (mut preview, baseline) = self.review(backup, choices)?;
        let changed = || if self.pairing.is_some() {
            storage::StoreError::join_changed()
        } else {
            invalid("The local or remote inputs need a new preview approval")
        };
        if matches!(self.pairing, Some((_, false))) {
            return Err(changed());
        }
        if !preview.ready() || preview.approved_content != approval {
            return Err(changed());
        }
        let seconds = self.client.fresh_time()?;
        let connection = store
            .replica_db
            .try_lock()
            .map_err(|_| invalid("A sync operation is already in progress"))?;
        let (Some(db), Some(pins)) = (connection.as_ref(), store.pins.as_deref()) else {
            return Err(invalid("Independent sync pins are required"));
        };
        store.flush()?;
        let mut replica =
            Replica::new_install(db, pins, self.pin, self.directory, self.map, self.state)?;
        replica.image.contact.installed = Some(replica.contact(seconds));
        let mut pending = preview.local_only.clone();
        let edit = crypto::random()?;
        for ops in std::mem::take(&mut preview.batches) {
            pending.extend(ops.iter().map(|op| op.key.clone()));
            replica.image.queue.push_back(Intent {
                history: BTreeMap::new(),
                edits: BTreeMap::from([(edit, (0..ops.len()).collect())]),
                plan: Plan::Open,
                id: crypto::random()?,
                before: ops
                    .iter()
                    .map(|op| {
                        replica
                            .state()
                            .winning()
                            .get(&op.key)
                            .and_then(|e| e.operation.body.clone())
                    })
                    .collect(),
                ops,
                references: vec![],
                action: Action::Edit,
                local: BTreeMap::new(),
                expires: 0,
            });
        }
        let state = replica.state().clone();
        let result = replica.persist_checked(Change::Install, |tx| {
            let local = storage::load(tx)?;
            if installed(tx)? || store.sync_enabled() || version(&local)? != baseline {
                return Err(changed());
            }
            super::super::store::apply_mapping(tx, &local, &preview, &pending, &state, seconds.saturating_mul(1000))
        });
        store
            .replica_active
            .store(installed(db)?, Ordering::Release);
        result
    }
}

impl Store {
    pub fn cancel_replica_pairing(&self, device: Device) -> Result<()> {
        let _connection = self.replica_db.try_lock().map_err(|_| invalid("A sync operation is already in progress"))?;
        let pins = self.pins.clone().ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            if pins.read()?.is_some() {
                return Err(invalid("This Mac has already installed sync."));
            }
            if installed(tx)? {
                let raw: Vec<u8> = tx.query_row(
                    "SELECT image FROM sync_replica WHERE slot=1 AND prior IS NULL AND NOT EXISTS (SELECT 1 FROM sync_replica WHERE slot=0)",
                    [], |row| row.get(0),
                )?;
                let (image, _, _) = Rows::load(tx, &raw)?;
                if image.pin.stored.local != device {
                    return Err(invalid("Pending installation belongs to another device"));
                }
                tx.execute_batch("DELETE FROM sync_replica; DELETE FROM sync_rows;
                    DELETE FROM sync_pages; DELETE FROM sync_pace;
                    DELETE FROM sync_local_key; DELETE FROM sync_outbox WHERE status='state';")?;
            }
            tx.execute("DELETE FROM sync_pair_anchor WHERE device=?1", [device])?;
            Ok(())
        })?;
        self.replica_active.store(false, Ordering::Release);
        Ok(())
    }

    pub fn replica_backup_matches(&self, path: &Path) -> Result<bool> {
        Ok(version(&read_backup(path)?)? == version(&self.replica_local()?)?)
    }

    pub fn replica_local(&self) -> Result<Workspace> {
        self.sync_transaction(|tx| storage::load(tx))
    }

    pub fn replica_active(&self) -> bool {
        self.replica_active.load(Ordering::Acquire)
    }
}
