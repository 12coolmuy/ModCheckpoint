//! Background monitoring of tracked folders. File-system events are collected per game and
//! forwarded to the UI (debounced) so it can show "unsaved changes". Watching is read-only.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;

pub struct Watcher {
    _inner: RecommendedWatcher,
}

pub fn restart(app: &AppHandle) {
    let state = app.state::<AppState>();
    let enabled;
    let folders: Vec<(i64, PathBuf)>;
    {
        let Ok(engine) = state.engine.lock() else { return };
        enabled = engine.db.setting("watch_folders").ok().flatten().map(|v| v != "false").unwrap_or(true);
        let mut v = Vec::new();
        if let Ok(games) = engine.db.games() {
            for g in games {
                if let Ok(fs) = engine.db.folders(g.id) {
                    for f in fs {
                        v.push((g.id, PathBuf::from(f.path)));
                    }
                }
            }
        }
        folders = v;
    }
    let mut slot = state.watcher.lock().unwrap();
    *slot = None; // drop the old watcher first
    if !enabled || folders.is_empty() {
        return;
    }
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let Ok(mut w) = notify::recommended_watcher(tx) else { return };
    let mut roots: Vec<(i64, PathBuf)> = Vec::new();
    for (gid, p) in folders {
        if p.is_dir() && w.watch(&p, RecursiveMode::Recursive).is_ok() {
            roots.push((gid, p));
        }
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut pending: HashSet<i64> = HashSet::new();
        let mut last = Instant::now();
        let ignore = |p: &PathBuf| {
            let s = p.to_string_lossy();
            s.contains(".mcp-restore-") || s.ends_with(".log") || s.ends_with(".tmp")
        };
        let by_root: HashMap<usize, i64> = roots.iter().enumerate().map(|(i, (g, _))| (i, *g)).collect();
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Ok(ev)) => {
                    for p in ev.paths.iter().filter(|p| !ignore(p)) {
                        for (i, (_, root)) in roots.iter().enumerate() {
                            if p.starts_with(root) {
                                pending.insert(by_root[&i]);
                            }
                        }
                    }
                    last = Instant::now();
                }
                Ok(Err(_)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break, // watcher dropped
            }
            if !pending.is_empty() && last.elapsed() > Duration::from_millis(1500) {
                let ids: Vec<i64> = pending.drain().collect();
                let _ = handle.emit("folders-changed", ids);
            }
        }
    });
    *slot = Some(Watcher { _inner: w });
}
