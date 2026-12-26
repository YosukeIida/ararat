use crate::storage::Store;

#[derive(Clone)]
pub struct CheckProgress {
    pub step: &'static str,
    pub checked: u64,
    pub target: u64,
    pub waiting: Option<String>,
}

impl Store {
    pub fn sync_check_progress(&self) -> Option<CheckProgress> {
        self.check_progress.lock().unwrap().clone()
    }
}
