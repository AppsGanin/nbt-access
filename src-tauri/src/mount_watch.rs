//! Observe root-level changes only; never hold a watch while removing a drive.
use crate::{changes::Changes, contracts::Volume};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    time::Duration,
};

struct Watch {
    identity: Option<String>,
    _handle: RecommendedWatcher,
}
static ACTIVE: Mutex<Option<HashMap<PathBuf, Watch>>> = Mutex::new(None);
static TX: OnceLock<Changes> = OnceLock::new();
static RETRY: AtomicBool = AtomicBool::new(false);
static INVALID: AtomicBool = AtomicBool::new(false);

pub fn init(tx: Changes) {
    if TX.set(tx.clone()).is_err() {
        return;
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        if RETRY.load(Ordering::Acquire) && tx.send("volumes").is_err() {
            break;
        }
    });
}
fn watch(root: &Path, tx: Changes) -> notify::Result<RecommendedWatcher> {
    let mut handle = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        match result {
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => return,
            Err(_) => INVALID.store(true, Ordering::Release),
            _ => {}
        }
        let _ = tx.send("volumes");
    })?;
    handle.watch(root, RecursiveMode::NonRecursive)?;
    Ok(handle)
}
pub fn sync(volumes: &[Volume]) {
    let Some(tx) = TX.get() else { return };
    let mut state = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    let active = state.get_or_insert_with(HashMap::new);
    if INVALID.swap(false, Ordering::AcqRel) {
        active.clear();
    }
    active.retain(|path, w| {
        volumes.iter().any(|v| {
            Path::new(&v.path) == path
                && v.target.as_ref().map(|t| &t.identity) == w.identity.as_ref()
        })
    });
    let mut retry = false;
    for v in volumes {
        let path = Path::new(&v.path);
        if active.contains_key(path) {
            continue;
        }
        match watch(path, tx.clone()) {
            Ok(handle) => {
                active.insert(
                    path.to_owned(),
                    Watch {
                        identity: v.target.as_ref().map(|t| t.identity.clone()),
                        _handle: handle,
                    },
                );
            }
            Err(_) => retry = true,
        }
    }
    RETRY.store(retry, Ordering::Release);
}
pub fn release(path: &str) {
    if let Some(active) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        active.remove(Path::new(path));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_temp_directory_event() {
        let root = std::env::temp_dir().join(format!("nbt-changes-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(self.0.join("example.txt"));
                let _ = std::fs::remove_dir(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let (tx, rx) = crate::changes::channel();
        let handle = watch(&root, tx).unwrap();
        let (send, recv) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if rx.wait() {
                let _ = send.send(rx.take());
            }
        });
        std::fs::write(root.join("example.txt"), "test").unwrap();
        let event = recv.recv_timeout(Duration::from_secs(6));
        drop(handle);

        assert_eq!(event.unwrap(), "volumes");
    }
}
