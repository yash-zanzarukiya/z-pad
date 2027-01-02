use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

/// Watches parent directories of open file-backed tabs (non-recursively) so atomic
/// rename writes by external editors and tools are detected reliably on Windows.
pub struct FileWatcher {
    watcher: RecommendedWatcher,
    watched_dirs: BTreeSet<PathBuf>,
}

impl FileWatcher {
    pub fn start(tx: Sender<PathBuf>) -> anyhow::Result<Self> {
        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            if !matches!(
                event.kind,
                EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_) | EventKind::Any
            ) {
                return;
            }
            for path in event.paths {
                let _ = tx.send(path);
            }
        })?;

        Ok(Self {
            watcher,
            watched_dirs: BTreeSet::new(),
        })
    }

    /// Synchronizes watched parent directories to match the given set of open files.
    pub fn sync_files(&mut self, files: &[PathBuf]) {
        let desired: BTreeSet<PathBuf> = files
            .iter()
            .filter_map(|p| parent_dir_to_watch(p))
            .collect();

        let to_remove: Vec<PathBuf> = self.watched_dirs.difference(&desired).cloned().collect();
        for dir in to_remove {
            let _ = self.watcher.unwatch(&dir);
            self.watched_dirs.remove(&dir);
        }

        let to_add: Vec<PathBuf> = desired.difference(&self.watched_dirs).cloned().collect();
        for dir in to_add {
            if self.watcher.watch(&dir, RecursiveMode::NonRecursive).is_ok() {
                self.watched_dirs.insert(dir);
            }
        }
    }
}

fn parent_dir_to_watch(file: &Path) -> Option<PathBuf> {
    let parent = file.parent()?;
    if parent.as_os_str().is_empty() || !parent.is_dir() {
        return None;
    }
    Some(parent.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn file_watcher_detects_external_write_and_rename() {
        let dir = std::env::temp_dir().join(format!(
            "zpad-watch-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("note.md");
        let tmp = dir.join("note.md.tmp");
        std::fs::write(&target, "initial").unwrap();

        let (tx, rx) = mpsc::channel();
        let mut fw = FileWatcher::start(tx).unwrap();
        fw.sync_files(std::slice::from_ref(&target));

        // Give OS watcher a brief moment to attach.
        std::thread::sleep(Duration::from_millis(120));
        std::fs::write(&tmp, "updated").unwrap();
        std::fs::rename(&tmp, &target).unwrap();

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_target = false;
        while Instant::now() < deadline {
            if let Ok(p) = rx.recv_timeout(Duration::from_millis(200))
                && zpad_core::normalized_paths_match(&p, &target)
            {
                saw_target = true;
                break;
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
        assert!(saw_target, "expected watcher event for {}", target.display());
    }
}
