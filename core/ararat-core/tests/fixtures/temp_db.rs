pub fn fresh_db(name: &str) -> std::path::PathBuf {
    thread_local! {
        static ROOT: tempfile::TempDir = tempfile::tempdir().unwrap();
    }
    ROOT.with(|dir| dir.path().join(format!("{name}.sqlite")))
}
