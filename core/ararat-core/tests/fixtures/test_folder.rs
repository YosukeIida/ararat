use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Once;

thread_local! {
    static FOLDERS: RefCell<Vec<tempfile::TempDir>> = const { RefCell::new(Vec::new()) };
}

pub fn create() -> PathBuf {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = FOLDERS.try_with(|folders| {
                for folder in folders.borrow_mut().drain(..) {
                    eprintln!("Kept test folder: {}", folder.keep().display());
                }
            });
            previous(info);
        }));
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    FOLDERS.with(|folders| folders.borrow_mut().push(dir));
    path
}
