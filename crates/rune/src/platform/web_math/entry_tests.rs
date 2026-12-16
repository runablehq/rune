//! A DOM callback reaches the running web app only through `platform/web/entry.rs`, which holds
//! the event loop's wakes, so a DOM event the app fires synchronously cannot start a nested turn.

use std::path::{Path, PathBuf};

const ALLOWED: [&str; 2] = ["entry.rs", "panic_hook.rs"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read platform/web") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn dom_callbacks_reach_the_running_app_only_through_entry() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/platform/web");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    assert!(files.len() > 10, "found {} files under {}", files.len(), root.display());
    let offenders: Vec<String> = files
        .iter()
        .filter(|path| !ALLOWED.iter().any(|name| path.ends_with(name)))
        .filter_map(|path| {
            let source = std::fs::read_to_string(path).expect("read source");
            let hit = source.lines().position(|line| line.contains("running.upgrade()"))?;
            Some(format!("{}:{}", path.display(), hit + 1))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "borrow the running app with `entry::with_running`, which holds event-loop wakes: {offenders:?}"
    );
}
