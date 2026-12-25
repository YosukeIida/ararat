use super::*;

#[derive(uniffi::Record)]
pub struct SyncCheckProgress {
    pub step: String,
    pub checked: u64,
    pub target: u64,
    pub waiting: Option<String>,
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn sync_check_progress(&self) -> Option<SyncCheckProgress> {
        self.store.sync_check_progress().map(|progress| SyncCheckProgress {
            step: progress.step.into(),
            checked: progress.checked,
            target: progress.target,
            waiting: progress.waiting,
        })
    }
}
