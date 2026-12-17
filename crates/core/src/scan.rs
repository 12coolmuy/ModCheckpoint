//! Walk a tracked folder. Links (symlinks, junctions, reparse points) are never followed:
//! they are skipped and reported, so the user knows they are not backed up.

use std::path::Path;
use std::time::UNIX_EPOCH;

use globset::{Glob, GlobSet, GlobSetBuilder};
use walkdir::WalkDir;

use crate::error::{Error, Result};
use crate::paths::{is_link, to_rel_string};

pub const DEFAULT_EXCLUDES: &[&str] = &[
    "*.log", "*.tmp", "*.dmp", "Thumbs.db", "desktop.ini", ".DS_Store", "**/ShaderCache/**", "**/__pycache__/**",
];

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub rel: String,
    pub size: u64,
    pub mtime_ms: i64,
    pub readonly: bool,
}

#[derive(Debug, Default)]
pub struct ScanResult {
    pub files: Vec<ScannedFile>,
    pub skipped_links: Vec<String>,
    pub unreadable: Vec<String>,
}

pub fn build_globs(patterns: &[String]) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in DEFAULT_EXCLUDES.iter().map(|s| s.to_string()).chain(patterns.iter().cloned()) {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        let glob = Glob::new(p).map_err(|e| Error::Invalid(format!("bad exclude pattern {p:?}: {e}")))?;
        b.add(glob);
        // "*.log" should match in sub-folders too.
        if !p.contains('/') {
            if let Ok(g) = Glob::new(&format!("**/{p}")) {
                b.add(g);
            }
        }
    }
    b.build().map_err(|e| Error::Invalid(e.to_string()))
}

pub fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn scan(root: &Path, excludes: &[String]) -> Result<ScanResult> {
    let root_meta = std::fs::symlink_metadata(root)
        .map_err(|_| Error::NotFound(format!("folder not found: {}", root.display())))?;
    if is_link(&root_meta) {
        return Err(Error::UnsafePath(format!("{} is a link; select the real folder instead", root.display())));
    }
    if !root_meta.is_dir() {
        return Err(Error::Invalid(format!("{} is not a folder", root.display())));
    }
    let globs = build_globs(excludes)?;
    let mut out = ScanResult::default();
    let walker = WalkDir::new(root).follow_links(false).sort_by_file_name().into_iter();
    let mut it = walker;
    while let Some(entry) = it.next() {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                out.unreadable.push(e.path().map(|p| p.display().to_string()).unwrap_or_default());
                continue;
            }
        };
        if entry.depth() == 0 {
            continue;
        }
        let path = entry.path();
        let Some(rel) = to_rel_string(root, path) else {
            out.unreadable.push(path.display().to_string());
            continue;
        };
        let meta = match std::fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(_) => {
                out.unreadable.push(rel);
                continue;
            }
        };
        if is_link(&meta) {
            out.skipped_links.push(rel);
            if entry.file_type().is_dir() {
                it.skip_current_dir();
            }
            continue;
        }
        if globs.is_match(&rel) {
            if meta.is_dir() {
                it.skip_current_dir();
            }
            continue;
        }
        if meta.is_file() {
            out.files.push(ScannedFile {
                rel,
                size: meta.len(),
                mtime_ms: mtime_ms(&meta),
                readonly: meta.permissions().readonly(),
            });
        }
    }
    Ok(out)
}
