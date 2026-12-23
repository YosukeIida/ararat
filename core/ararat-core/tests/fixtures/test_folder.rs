use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Once;

struct Folders(Vec<PathBuf>);

thread_local! {
    static FOLDERS: RefCell<Folders> = const { RefCell::new(Folders(Vec::new())) };
}

impl Drop for Folders {
    fn drop(&mut self) {
        for path in &self.0 {
            if let Err(error) = std::fs::remove_dir_all(path) {
                eprintln!("Could not remove {}: {error}", path.display());
            }
        }
    }
}

pub fn create() -> PathBuf {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = FOLDERS.try_with(|folders| {
                for path in folders.borrow_mut().0.drain(..) {
                    eprintln!("Kept test folder: {}", path.display());
                }
            });
            previous(info);
        }));
    });
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.scratch");
    std::fs::create_dir_all(&root).unwrap();
    let dir = root.join(format!("review-{}-{}", std::process::id(), getrandom::u64().unwrap()));
    std::fs::create_dir(&dir).unwrap();
    FOLDERS.with(|folders| folders.borrow_mut().0.push(dir.clone()));
    dir
}
