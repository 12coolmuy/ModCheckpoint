//! High-level operations: checkpoints, status, comparisons, restores, clean-up.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::db::{now_ms, Db};
use crate::error::{Error, IoContext, Result};
use crate::model::*;
use crate::paths::{is_link, safe_join};
use crate::scan::{scan, ScanResult};
use crate::store::{clear_readonly, hash_file, set_readonly, short, ObjectStore};
use crate::{process, system};

pub const TEXT_EXTENSIONS: &[&str] = &[
    "ini", "cfg", "conf", "config", "txt", "json", "jsonc", "json5", "xml", "yaml", "yml", "toml", "lua", "lsx", "md",
    "csv", "properties", "js", "ts", "py", "cs", "sh", "bat", "cmd", "ps1", "vdf", "acf", "lst", "log", "esp.txt", "skse",
    "nfo", "html", "css",
];
pub const MAX_TEXT_DIFF_BYTES: i64 = 2 * 1024 * 1024;
const JOURNAL: &str = "restore-journal.json";

pub trait Progress: Send + Sync {
    fn report(&self, phase: &str, done: u64, total: u64);
    fn is_cancelled(&self) -> bool {
        false
    }
}

pub struct NoProgress;
impl Progress for NoProgress {
    fn report(&self, _: &str, _: u64, _: u64) {}
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewFolder {
    pub label: String,
    pub path: String,
    #[serde(default = "normal_kind")]
    pub kind: FolderKind,
    #[serde(default)]
    pub excludes: Vec<String>,
}

fn normal_kind() -> FolderKind {
    FolderKind::Normal
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewGame {
    pub name: String,
    pub steam_app_id: Option<u32>,
    pub template_id: Option<String>,
    pub exe_path: Option<String>,
    pub launch_args: Option<String>,
    #[serde(default)]
    pub process_names: Vec<String>,
    pub folders: Vec<NewFolder>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOptions {
    /// Restore only these files (folder id, relative path). `None` = whole checkpoint.
    pub files: Option<Vec<(i64, String)>>,
    /// For whole-checkpoint restores: remove files that did not exist in the checkpoint.
    /// They are kept in the safety checkpoint, so this is reversible.
    pub remove_extra: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedOp {
    pub folder_id: i64,
    pub folder_label: String,
    pub rel_path: String,
    pub size: i64,
    pub hash: Option<String>,
    pub mtime_ms: i64,
    pub readonly: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestorePlan {
    pub checkpoint_id: i64,
    pub checkpoint_name: String,
    pub writes: Vec<PlannedOp>,
    pub deletes: Vec<PlannedOp>,
    pub unchanged: usize,
    pub workshop_skipped: usize,
    pub bytes_to_write: u64,
    pub running_processes: Vec<String>,
    pub has_unsaved_changes: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub safety_checkpoint_id: Option<i64>,
    pub written: usize,
    pub deleted: usize,
    pub verified: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    pub game_id: i64,
    pub target_checkpoint_id: i64,
    pub safety_checkpoint_id: Option<i64>,
    pub started_at: i64,
    pub writes: usize,
    pub deletes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GcReport {
    pub objects_removed: usize,
    pub bytes_freed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStorage {
    pub game_id: i64,
    pub name: String,
    pub stored_bytes: i64,
    pub logical_bytes: i64,
    pub checkpoints: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupCandidate {
    pub checkpoint: Checkpoint,
    pub game_name: String,
    pub profile_name: String,
    pub unique_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    pub data_dir: String,
    pub stored_bytes: i64,
    pub logical_bytes: i64,
    pub object_count: usize,
    pub free_bytes: Option<u64>,
    pub games: Vec<GameStorage>,
    pub cleanup: Vec<CleanupCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub checked: usize,
    pub corrupted: Vec<String>,
    pub missing: Vec<String>,
}

pub struct Engine {
    pub db: Db,
    pub store: ObjectStore,
    pub data_dir: PathBuf,
}

type Key = (i64, String);

fn entry_map(entries: Vec<Entry>) -> BTreeMap<Key, Entry> {
    entries.into_iter().map(|e| ((e.folder_id, e.rel_path.clone()), e)).collect()
}

/// Use the platform's separator and drop trailing separators ("C:/Games/x/" -> "C:\Games\x").
pub fn normalize_folder_path(p: &str) -> String {
    let mut s = p.trim().to_string();
    if cfg!(windows) {
        s = s.replace('/', "\\");
    }
    while s.len() > 3 && (s.ends_with('\\') || s.ends_with('/')) {
        s.pop();
    }
    s
}

pub fn is_text_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    if name == "plugins.txt" || name == "loadorder.txt" {
        return true;
    }
    match name.rsplit_once('.') {
        Some((_, ext)) => TEXT_EXTENSIONS.contains(&ext),
        None => false,
    }
}

impl Engine {
    pub fn open(data_dir: impl Into<PathBuf>) -> Result<Self> {
        let data_dir = data_dir.into();
        fs::create_dir_all(&data_dir).at(&data_dir)?;
        let db = Db::open(&data_dir.join("modcheckpoint.db"))?;
        let store = ObjectStore::open(data_dir.join("objects"))?;
        store.clean_tmp();
        Ok(Self { db, store, data_dir })
    }

    // ------------------------------------------------------------------ games
    fn validate_folder_path(&self, path: &str, others: &[String]) -> Result<PathBuf> {
        let p = PathBuf::from(path);
        if !p.is_absolute() {
            return Err(Error::Invalid(format!("{path} is not a full folder path")));
        }
        let meta = fs::symlink_metadata(&p).map_err(|_| Error::NotFound(format!("folder not found: {path}")))?;
        if is_link(&meta) {
            return Err(Error::UnsafePath(format!("{path} is a link (symlink or junction); select the real folder")));
        }
        if !meta.is_dir() {
            return Err(Error::Invalid(format!("{path} is not a folder")));
        }
        let canon = dunce(&p);
        let data = dunce(&self.data_dir);
        if canon.starts_with(&data) || data.starts_with(&canon) {
            return Err(Error::Invalid("a tracked folder cannot contain or be inside ModCheckpoint's own data folder".into()));
        }
        if canon.parent().is_none() {
            return Err(Error::Invalid("tracking an entire drive is not allowed; pick the game's mod folder".into()));
        }
        for o in others {
            let oc = dunce(Path::new(o));
            if canon.starts_with(&oc) || oc.starts_with(&canon) {
                return Err(Error::Invalid(format!("{path} overlaps with already tracked folder {o}")));
            }
        }
        Ok(p)
    }

    pub fn add_game(&mut self, g: NewGame) -> Result<Game> {
        if g.name.trim().is_empty() {
            return Err(Error::Invalid("game name is required".into()));
        }
        if g.folders.is_empty() {
            return Err(Error::Invalid("add at least one folder to track".into()));
        }
        let mut g = g;
        for f in &mut g.folders {
            f.path = normalize_folder_path(&f.path);
        }
        let mut seen: Vec<String> = Vec::new();
        for f in &g.folders {
            self.validate_folder_path(&f.path, &seen)?;
            crate::scan::build_globs(&f.excludes)?;
            seen.push(f.path.clone());
        }
        let game = Game {
            id: 0,
            name: g.name.trim().to_string(),
            steam_app_id: g.steam_app_id,
            template_id: g.template_id,
            exe_path: g.exe_path.filter(|s| !s.trim().is_empty()),
            launch_args: g.launch_args.filter(|s| !s.trim().is_empty()),
            process_names: g.process_names.into_iter().filter(|s| !s.trim().is_empty()).collect(),
            active_profile_id: None,
            created_at: now_ms(),
        };
        let id = self.db.insert_game(&game)?;
        for f in g.folders {
            self.db.insert_folder(&Folder { id: 0, game_id: id, label: f.label, path: f.path, kind: f.kind, excludes: f.excludes })?;
        }
        let pid = self.db.insert_profile(id, "Default")?;
        self.db.set_active_profile(id, pid)?;
        self.db.game(id)
    }

    pub fn add_folder(&mut self, game_id: i64, mut f: NewFolder) -> Result<Folder> {
        f.path = normalize_folder_path(&f.path);
        let others: Vec<String> = self.db.folders(game_id)?.into_iter().map(|f| f.path).collect();
        self.validate_folder_path(&f.path, &others)?;
        crate::scan::build_globs(&f.excludes)?;
        let id = self.db.insert_folder(&Folder { id: 0, game_id, label: f.label, path: f.path, kind: f.kind, excludes: f.excludes })?;
        self.db.folder(id)
    }

    /// Point an existing folder at a new location (e.g. after importing on another PC).
    pub fn relocate_folder(&mut self, folder_id: i64, new_path: &str) -> Result<Folder> {
        let new_path = &normalize_folder_path(new_path);
        let f = self.db.folder(folder_id)?;
        let others: Vec<String> =
            self.db.folders(f.game_id)?.into_iter().filter(|o| o.id != folder_id).map(|o| o.path).collect();
        self.validate_folder_path(new_path, &others)?;
        self.db.conn.execute("UPDATE folders SET path=?2 WHERE id=?1", rusqlite::params![folder_id, new_path])?;
        self.db.folder(folder_id)
    }

    /// Removes the game and its checkpoints from ModCheckpoint. The game's own files are untouched.
    pub fn remove_game(&mut self, game_id: i64) -> Result<GcReport> {
        self.db.delete_game(game_id)?;
        self.gc()
    }

    pub fn active_profile(&self, game_id: i64) -> Result<Profile> {
        let g = self.db.game(game_id)?;
        match g.active_profile_id {
            Some(p) => self.db.profile(p),
            None => {
                let pid = self.db.insert_profile(game_id, "Default")?;
                self.db.set_active_profile(game_id, pid)?;
                self.db.profile(pid)
            }
        }
    }

    // ---------------------------------------------------------------- scanning
    fn scan_folders(&self, folders: &[Folder]) -> Result<(Vec<(Folder, ScanResult)>, Vec<String>)> {
        let mut out = Vec::new();
        let mut missing = Vec::new();
        for f in folders {
            match scan(Path::new(&f.path), &f.excludes) {
                Ok(r) => out.push((f.clone(), r)),
                Err(Error::NotFound(_)) => missing.push(f.label.clone()),
                Err(e) => return Err(e),
            }
        }
        Ok((out, missing))
    }

    fn head_entries(&self, profile: &Profile) -> Result<BTreeMap<Key, Entry>> {
        match profile.head_checkpoint_id {
            Some(h) => Ok(entry_map(self.db.entries(h)?)),
            None => Ok(BTreeMap::new()),
        }
    }

    /// Current state of the folders vs. the active profile's latest checkpoint ("unsaved changes").
    pub fn status(&self, game_id: i64) -> Result<WorkingStatus> {
        let profile = self.active_profile(game_id)?;
        let folders = self.db.folders(game_id)?;
        let labels: HashMap<i64, String> = folders.iter().map(|f| (f.id, f.label.clone())).collect();
        let head = self.head_entries(&profile)?;
        let (scans, missing) = self.scan_folders(&folders)?;
        let missing_ids: Vec<i64> =
            folders.iter().filter(|f| missing.contains(&f.label)).map(|f| f.id).collect();
        let mut current: BTreeMap<Key, Entry> = BTreeMap::new();
        let mut skipped = Vec::new();
        let mut total = 0u64;
        for (f, r) in &scans {
            for l in &r.skipped_links {
                skipped.push(format!("{}/{}", f.label, l));
            }
            for sf in &r.files {
                total += sf.size;
                let key = (f.id, sf.rel.clone());
                let hash = match head.get(&key) {
                    Some(h) if h.size == sf.size as i64 && h.mtime_ms == sf.mtime_ms => h.hash.clone(),
                    _ => {
                        let p = Path::new(&f.path).join(crate::paths::validate_rel(&sf.rel)?);
                        match hash_file(&p) {
                            Ok(h) => h,
                            Err(_) => String::from("unreadable"),
                        }
                    }
                };
                current.insert(
                    key,
                    Entry { folder_id: f.id, rel_path: sf.rel.clone(), hash, size: sf.size as i64, mtime_ms: sf.mtime_ms, readonly: sf.readonly },
                );
            }
        }
        // Files in folders that are currently missing are reported as missing, not removed.
        let head_visible: BTreeMap<Key, Entry> =
            head.into_iter().filter(|(k, _)| !missing_ids.contains(&k.0)).collect();
        let diff = diff_maps(&head_visible, &current, &labels);
        Ok(WorkingStatus { file_count: current.len(), total_size: total, diff, skipped_links: skipped, missing_folders: missing })
    }

    // ------------------------------------------------------------- checkpoints
    pub fn create_checkpoint(
        &mut self,
        game_id: i64,
        name: &str,
        description: &str,
        kind: CheckpointKind,
        progress: &dyn Progress,
    ) -> Result<Checkpoint> {
        let profile = self.active_profile(game_id)?;
        let folders = self.db.folders(game_id)?;
        let labels: HashMap<i64, String> = folders.iter().map(|f| (f.id, f.label.clone())).collect();
        let head = self.head_entries(&profile)?;
        let (scans, missing) = self.scan_folders(&folders)?;
        if !missing.is_empty() {
            return Err(Error::NotFound(format!(
                "these folders are missing, so a complete checkpoint can't be made: {}",
                missing.join(", ")
            )));
        }

        // Work out what must be copied and check there is room for it.
        let mut to_copy_bytes = 0u64;
        for (f, r) in &scans {
            for sf in &r.files {
                let reusable = matches!(head.get(&(f.id, sf.rel.clone())),
                    Some(h) if h.size == sf.size as i64 && h.mtime_ms == sf.mtime_ms && self.store.has(&h.hash));
                if !reusable {
                    to_copy_bytes += sf.size;
                }
            }
        }
        if let Some(avail) = system::available_space(&self.data_dir) {
            let needed = to_copy_bytes + 64 * 1024 * 1024;
            if avail < needed {
                return Err(Error::DiskSpace { needed, available: avail });
            }
        }

        let mut entries = Vec::new();
        let mut locked = Vec::new();
        let mut done = 0u64;
        let mut total_size = 0i64;
        for (f, r) in &scans {
            let root = Path::new(&f.path);
            for sf in &r.files {
                if progress.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let key = (f.id, sf.rel.clone());
                let reuse = match head.get(&key) {
                    Some(h) if h.size == sf.size as i64 && h.mtime_ms == sf.mtime_ms && self.store.has(&h.hash) => Some(h.clone()),
                    _ => None,
                };
                let entry = if let Some(mut h) = reuse {
                    h.readonly = sf.readonly;
                    h
                } else {
                    let p = root.join(crate::paths::validate_rel(&sf.rel)?);
                    let label = format!("{}/{}", f.label, sf.rel);
                    let mut on_bytes = |n: u64| {
                        done += n;
                        progress.report(&label, done, to_copy_bytes);
                    };
                    match self.store.put_file(&p, &mut on_bytes) {
                        Ok((hash, size)) => {
                            let mtime = fs::metadata(&p).map(|m| crate::scan::mtime_ms(&m)).unwrap_or(sf.mtime_ms);
                            Entry { folder_id: f.id, rel_path: sf.rel.clone(), hash, size: size as i64, mtime_ms: mtime, readonly: sf.readonly }
                        }
                        Err(Error::Locked(_)) => {
                            locked.push(label);
                            continue;
                        }
                        Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => continue, // deleted mid-scan
                        Err(e) => return Err(e),
                    }
                };
                total_size += entry.size;
                entries.push(entry);
            }
        }
        if !locked.is_empty() {
            let mut msg = locked.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            if locked.len() > 5 {
                msg.push_str(&format!(" and {} more", locked.len() - 5));
            }
            return Err(Error::Locked(msg));
        }
        let new_map = entry_map(entries.clone());
        let d = diff_maps(&head, &new_map, &labels);
        let cp = Checkpoint {
            id: 0,
            profile_id: profile.id,
            parent_id: profile.head_checkpoint_id,
            name: if name.trim().is_empty() { default_name(kind) } else { name.trim().to_string() },
            description: description.trim().to_string(),
            kind,
            status: Stability::Unmarked,
            created_at: now_ms(),
            file_count: entries.len() as i64,
            total_size,
            added: d.added as i64,
            modified: d.modified as i64,
            removed: d.removed as i64,
        };
        let id = self.db.insert_checkpoint(&cp, &entries)?;
        self.db.checkpoint(id)
    }

    pub fn update_checkpoint(&self, id: i64, name: &str, description: &str, status: Stability) -> Result<Checkpoint> {
        if name.trim().is_empty() {
            return Err(Error::Invalid("name cannot be empty".into()));
        }
        self.db.update_checkpoint_meta(id, name.trim(), description.trim(), status)?;
        self.db.checkpoint(id)
    }

    /// Delete a checkpoint (metadata only), then free storage nobody references any more.
    /// Stable checkpoints require `allow_stable`; a checkpoint needed to undo an
    /// interrupted restore can never be deleted.
    pub fn delete_checkpoint(&mut self, id: i64, allow_stable: bool) -> Result<GcReport> {
        let cp = self.db.checkpoint(id)?;
        if cp.status == Stability::Stable && !allow_stable {
            return Err(Error::Invalid("this checkpoint is marked Stable; confirm to delete it".into()));
        }
        if let Some(j) = self.pending_journal()? {
            if j.safety_checkpoint_id == Some(id) || j.target_checkpoint_id == id {
                return Err(Error::Invalid("this checkpoint is needed to undo an interrupted restore".into()));
            }
        }
        self.db.delete_checkpoint(id)?;
        self.gc()
    }

    pub fn diff(&self, from: Option<i64>, to: i64) -> Result<Diff> {
        let to_cp = self.db.checkpoint(to)?;
        let game_id = self.db.profile(to_cp.profile_id)?.game_id;
        let labels: HashMap<i64, String> = self.db.folders(game_id)?.into_iter().map(|f| (f.id, f.label)).collect();
        let old = match from {
            Some(f) => entry_map(self.db.entries(f)?),
            None => BTreeMap::new(),
        };
        let new = entry_map(self.db.entries(to)?);
        Ok(diff_maps(&old, &new, &labels))
    }

    /// Changes a checkpoint introduced relative to its parent.
    pub fn checkpoint_changes(&self, id: i64) -> Result<Diff> {
        let cp = self.db.checkpoint(id)?;
        self.diff(cp.parent_id, id)
    }

    // ----------------------------------------------------------------- restore
    pub fn plan_restore(&self, checkpoint_id: i64, opts: &RestoreOptions) -> Result<RestorePlan> {
        let cp = self.db.checkpoint(checkpoint_id)?;
        let game_id = self.db.profile(cp.profile_id)?.game_id;
        let game = self.db.game(game_id)?;
        let folders = self.db.folders(game_id)?;
        let by_id: HashMap<i64, &Folder> = folders.iter().map(|f| (f.id, f)).collect();
        let target = entry_map(self.db.entries(checkpoint_id)?);
        let wanted: Option<std::collections::HashSet<Key>> =
            opts.files.as_ref().map(|v| v.iter().map(|(f, r)| (*f, r.clone())).collect());

        let mut writes = Vec::new();
        let mut deletes = Vec::new();
        let mut unchanged = 0;
        let mut workshop_skipped = 0;
        let mut bytes = 0u64;
        let mut current: BTreeMap<Key, (u64, i64)> = BTreeMap::new();
        for f in &folders {
            if f.kind == FolderKind::Workshop {
                continue;
            }
            let r = scan(Path::new(&f.path), &f.excludes).map_err(|e| match e {
                Error::NotFound(_) => Error::NotFound(format!(
                    "folder \"{}\" was not found at {}; reconnect it in the game settings first",
                    f.label, f.path
                )),
                other => other,
            })?;
            for sf in r.files {
                current.insert((f.id, sf.rel), (sf.size, sf.mtime_ms));
            }
        }
        for (key, e) in &target {
            if let Some(w) = &wanted {
                if !w.contains(key) {
                    continue;
                }
            }
            let Some(folder) = by_id.get(&key.0) else { continue };
            if folder.kind == FolderKind::Workshop {
                workshop_skipped += 1;
                continue;
            }
            let same = match current.get(key) {
                Some((size, mtime)) if *size as i64 == e.size && *mtime == e.mtime_ms => true,
                Some((size, _)) if *size as i64 == e.size => {
                    // Same size, different date: compare contents to be sure.
                    let p = Path::new(&folder.path).join(crate::paths::validate_rel(&key.1)?);
                    hash_file(&p).map(|h| h == e.hash).unwrap_or(false)
                }
                _ => false,
            };
            if same {
                unchanged += 1;
            } else {
                bytes += e.size as u64;
                writes.push(PlannedOp {
                    folder_id: key.0,
                    folder_label: folder.label.clone(),
                    rel_path: key.1.clone(),
                    size: e.size,
                    hash: Some(e.hash.clone()),
                    mtime_ms: e.mtime_ms,
                    readonly: e.readonly,
                });
            }
        }
        if wanted.is_none() && opts.remove_extra {
            for (key, (size, _)) in &current {
                if !target.contains_key(key) {
                    let folder = by_id[&key.0];
                    deletes.push(PlannedOp {
                        folder_id: key.0,
                        folder_label: folder.label.clone(),
                        rel_path: key.1.clone(),
                        size: *size as i64,
                        hash: None,
                        mtime_ms: 0,
                        readonly: false,
                    });
                }
            }
        }
        let running = process::running_matches(&game.process_names);
        let has_unsaved = !self.status(game_id).map(|s| s.diff.is_empty()).unwrap_or(true);
        Ok(RestorePlan {
            checkpoint_id,
            checkpoint_name: cp.name,
            writes,
            deletes,
            unchanged,
            workshop_skipped,
            bytes_to_write: bytes,
            running_processes: running,
            has_unsaved_changes: has_unsaved,
        })
    }

    pub fn pending_journal(&self) -> Result<Option<Journal>> {
        let p = self.data_dir.join(JOURNAL);
        if !p.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&p).at(&p)?;
        Ok(serde_json::from_str(&text).ok())
    }

    fn write_journal(&self, j: &Journal) -> Result<()> {
        let p = self.data_dir.join(JOURNAL);
        let tmp = self.data_dir.join(format!("{JOURNAL}.tmp"));
        {
            let mut f = fs::File::create(&tmp).at(&tmp)?;
            f.write_all(serde_json::to_string_pretty(j)?.as_bytes()).at(&tmp)?;
            f.sync_all().at(&tmp)?;
        }
        fs::rename(&tmp, &p).at(&p)
    }

    fn clear_journal(&self) -> Result<()> {
        let p = self.data_dir.join(JOURNAL);
        if p.exists() {
            fs::remove_file(&p).at(&p)?;
        }
        Ok(())
    }

    /// Forget about an interrupted restore without undoing it.
    pub fn dismiss_journal(&self) -> Result<()> {
        self.clear_journal()
    }

    /// Restore a checkpoint (or some of its files) into the tracked folders.
    ///
    /// Steps: running-game check → integrity verification of every needed object →
    /// safety checkpoint of the current state → journal → atomic per-file replacement
    /// (temp file + verify + rename) → removal of extra files (if requested) →
    /// verification of every written file → journal cleared.
    pub fn restore(
        &mut self,
        checkpoint_id: i64,
        opts: &RestoreOptions,
        allow_running: bool,
        progress: &dyn Progress,
    ) -> Result<RestoreReport> {
        if let Some(j) = self.pending_journal()? {
            if j.target_checkpoint_id != checkpoint_id && j.safety_checkpoint_id != Some(checkpoint_id) {
                return Err(Error::Invalid(
                    "a previous restore was interrupted; undo or dismiss it before starting another".into(),
                ));
            }
        }
        let cp = self.db.checkpoint(checkpoint_id)?;
        let game_id = self.db.profile(cp.profile_id)?.game_id;
        let plan = self.plan_restore(checkpoint_id, opts)?;
        if !plan.running_processes.is_empty() && !allow_running {
            return Err(Error::GameRunning(plan.running_processes.join(", ")));
        }

        // 1. Every byte we are about to write must be intact in the backup store.
        let total = plan.writes.len() as u64;
        for (i, op) in plan.writes.iter().enumerate() {
            if progress.is_cancelled() {
                return Err(Error::Cancelled);
            }
            progress.report("Verifying backup", i as u64, total);
            self.store.verify(op.hash.as_deref().unwrap_or_default())?;
        }
        if plan.writes.is_empty() && plan.deletes.is_empty() {
            if opts.files.is_none() {
                self.mark_current(game_id, &cp)?;
            }
            return Ok(RestoreReport { safety_checkpoint_id: None, written: 0, deleted: 0, verified: 0 });
        }
        let folders = self.db.folders(game_id)?;
        let by_id: HashMap<i64, Folder> = folders.into_iter().map(|f| (f.id, f)).collect();
        if let Some(first) = plan.writes.first() {
            if let Some(avail) = system::available_space(Path::new(&by_id[&first.folder_id].path)) {
                let largest = plan.writes.iter().map(|w| w.size as u64).max().unwrap_or(0);
                if avail < largest + 16 * 1024 * 1024 {
                    return Err(Error::DiskSpace { needed: largest + 16 * 1024 * 1024, available: avail });
                }
            }
        }

        // 2. Safety checkpoint of the current state, so this restore can be undone.
        let safety_id = {
            let status = self.status(game_id)?;
            let head = self.active_profile(game_id)?.head_checkpoint_id;
            if status.diff.is_empty() && status.missing_folders.is_empty() && head.is_some() {
                head
            } else {
                let name = format!("Before restoring \u{201c}{}\u{201d}", cp.name);
                Some(self.create_checkpoint(game_id, &name, "Created automatically so this restore can be undone.", CheckpointKind::Safety, progress)?.id)
            }
        };

        // 3. Journal: if we crash from here on, the app offers to undo using the safety checkpoint.
        self.write_journal(&Journal {
            game_id,
            target_checkpoint_id: checkpoint_id,
            safety_checkpoint_id: safety_id,
            started_at: now_ms(),
            writes: plan.writes.len(),
            deletes: plan.deletes.len(),
        })?;

        // 4. Write files atomically.
        let mut written = 0;
        for (i, op) in plan.writes.iter().enumerate() {
            if progress.is_cancelled() {
                return Err(Error::Cancelled); // journal stays: user can undo
            }
            progress.report(&format!("Restoring {}", op.rel_path), i as u64, total);
            let folder = &by_id[&op.folder_id];
            let dest = safe_join(Path::new(&folder.path), &op.rel_path)?;
            self.write_one(op, &dest)?;
            written += 1;
        }

        // 5. Remove extra files (all of them are in the safety checkpoint).
        let mut deleted = 0;
        for op in &plan.deletes {
            let folder = &by_id[&op.folder_id];
            let root = Path::new(&folder.path);
            let path = safe_join(root, &op.rel_path)?;
            if let Ok(m) = fs::symlink_metadata(&path) {
                if m.is_file() && !is_link(&m) {
                    clear_readonly(&path);
                    fs::remove_file(&path).map_err(|e| lock_or_io(&path, e))?;
                    deleted += 1;
                    remove_empty_parents(root, &path);
                }
            }
        }

        // 6. Verify every written file.
        let mut verified = 0;
        for op in &plan.writes {
            let folder = &by_id[&op.folder_id];
            let dest = safe_join(Path::new(&folder.path), &op.rel_path)?;
            let h = hash_file(&dest).at(&dest)?;
            if Some(h.as_str()) != op.hash.as_deref() {
                return Err(Error::Integrity(format!("{} did not match the backup after restoring", op.rel_path)));
            }
            verified += 1;
        }
        if opts.files.is_none() {
            self.mark_current(game_id, &cp)?;
        }
        self.clear_journal()?;
        progress.report("Done", total, total);
        Ok(RestoreReport { safety_checkpoint_id: safety_id, written, deleted, verified })
    }

    fn mark_current(&self, game_id: i64, cp: &Checkpoint) -> Result<()> {
        self.db.set_active_profile(game_id, cp.profile_id)?;
        self.db.set_head(cp.profile_id, Some(cp.id))
    }

    fn write_one(&self, op: &PlannedOp, dest: &Path) -> Result<()> {
        let hash = op.hash.as_deref().unwrap_or_default();
        let parent = dest.parent().ok_or_else(|| Error::UnsafePath(dest.display().to_string()))?;
        fs::create_dir_all(parent).at(parent)?;
        let fname = dest.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let tmp = parent.join(format!(".{fname}.mcp-restore-{}", std::process::id()));
        let res = (|| {
            let mut src = self.store.open_object(hash)?;
            let mut out = fs::File::create(&tmp).map_err(|e| lock_or_io(&tmp, e))?;
            let mut hasher = blake3::Hasher::new();
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let n = src.read(&mut buf).at(self.store.path_of(hash))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                out.write_all(&buf[..n]).at(&tmp)?;
            }
            let mtime = std::time::UNIX_EPOCH
                + std::time::Duration::from_millis(op.mtime_ms.max(0) as u64);
            let _ = out.set_times(fs::FileTimes::new().set_modified(mtime));
            out.sync_all().at(&tmp)?;
            drop(out);
            if hasher.finalize().to_hex().as_str() != hash {
                return Err(Error::Integrity(format!("backup copy of {} is corrupted", op.rel_path)));
            }
            if let Ok(m) = fs::symlink_metadata(dest) {
                if is_link(&m) || m.is_dir() {
                    return Err(Error::UnsafePath(format!("{} is not a regular file", dest.display())));
                }
                clear_readonly(dest);
            }
            fs::rename(&tmp, dest).map_err(|e| lock_or_io(dest, e))?;
            if op.readonly {
                set_readonly(dest);
            }
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        res
    }

    /// Undo an interrupted restore by restoring its safety checkpoint.
    pub fn undo_interrupted(&mut self, progress: &dyn Progress) -> Result<RestoreReport> {
        let j = self.pending_journal()?.ok_or_else(|| Error::NotFound("no interrupted restore".into()))?;
        let safety = j.safety_checkpoint_id.ok_or_else(|| Error::NotFound("no safety checkpoint recorded".into()))?;
        let opts = RestoreOptions { files: None, remove_extra: true };
        let report = self.restore(safety, &opts, true, progress)?;
        self.clear_journal()?;
        Ok(report)
    }

    // ---------------------------------------------------------------- profiles
    pub fn create_profile(&mut self, game_id: i64, name: &str, copy_current: bool) -> Result<Profile> {
        if name.trim().is_empty() {
            return Err(Error::Invalid("profile name is required".into()));
        }
        let pid = self.db.insert_profile(game_id, name.trim())?;
        if copy_current {
            // Start the new profile from the active profile's latest checkpoint (cheap: shares storage).
            if let Some(head) = self.active_profile(game_id)?.head_checkpoint_id {
                let src = self.db.checkpoint(head)?;
                let entries = self.db.entries(head)?;
                let cp = Checkpoint {
                    id: 0,
                    profile_id: pid,
                    parent_id: None,
                    name: format!("Copied from \u{201c}{}\u{201d}", src.name),
                    description: String::new(),
                    kind: CheckpointKind::Manual,
                    status: src.status,
                    created_at: now_ms(),
                    file_count: src.file_count,
                    total_size: src.total_size,
                    added: src.file_count,
                    modified: 0,
                    removed: 0,
                };
                self.db.insert_checkpoint(&cp, &entries)?;
            }
        }
        self.db.profile(pid)
    }

    /// Switch the game's folders to another profile. Unsaved changes are saved to the current
    /// profile first; then the target profile's latest checkpoint is restored.
    pub fn switch_profile(&mut self, game_id: i64, profile_id: i64, allow_running: bool, progress: &dyn Progress) -> Result<Option<RestoreReport>> {
        let target = self.db.profile(profile_id)?;
        if target.game_id != game_id {
            return Err(Error::Invalid("profile belongs to another game".into()));
        }
        let current = self.active_profile(game_id)?;
        if current.id == profile_id {
            return Ok(None);
        }
        let game = self.db.game(game_id)?;
        let running = process::running_matches(&game.process_names);
        if !running.is_empty() && !allow_running {
            return Err(Error::GameRunning(running.join(", ")));
        }
        let status = self.status(game_id)?;
        if !status.diff.is_empty() || current.head_checkpoint_id.is_none() {
            let name = format!("Before switching to \u{201c}{}\u{201d}", target.name);
            self.create_checkpoint(game_id, &name, "", CheckpointKind::ProfileSwitch, progress)?;
        }
        match target.head_checkpoint_id {
            Some(head) => {
                let r = self.restore(head, &RestoreOptions { files: None, remove_extra: true }, allow_running, progress)?;
                Ok(Some(r))
            }
            None => {
                // Empty profile: it starts from the files as they are now.
                self.db.set_active_profile(game_id, profile_id)?;
                self.create_checkpoint(game_id, "Profile created", "", CheckpointKind::Manual, progress)?;
                Ok(None)
            }
        }
    }

    pub fn delete_profile(&mut self, profile_id: i64) -> Result<GcReport> {
        let p = self.db.profile(profile_id)?;
        let g = self.db.game(p.game_id)?;
        if g.active_profile_id == Some(profile_id) {
            return Err(Error::Invalid("switch to another profile before deleting this one".into()));
        }
        self.db.delete_profile(profile_id)?;
        self.gc()
    }

    // ----------------------------------------------------------------- storage
    /// Delete stored objects that no checkpoint references (and stray files on disk).
    pub fn gc(&mut self) -> Result<GcReport> {
        let mut removed = 0;
        let mut freed = 0u64;
        for (hash, size) in self.db.unreferenced_objects()? {
            self.store.remove(&hash)?;
            self.db.forget_object(&hash)?;
            removed += 1;
            freed += size as u64;
        }
        // Objects written by an interrupted checkpoint never made it into the database.
        for hash in self.store.list()? {
            if !self.db.known_object(&hash)? {
                let size = fs::metadata(self.store.path_of(&hash)).map(|m| m.len()).unwrap_or(0);
                self.store.remove(&hash)?;
                removed += 1;
                freed += size;
            }
        }
        self.store.clean_tmp();
        Ok(GcReport { objects_removed: removed, bytes_freed: freed })
    }

    pub fn storage_report(&self) -> Result<StorageReport> {
        let mut games = Vec::new();
        let mut logical = 0;
        let mut cleanup = Vec::new();
        let cutoff = now_ms() - 14 * 24 * 3600 * 1000;
        for g in self.db.games()? {
            let cps = self.db.checkpoints_for_game(g.id)?;
            let l = self.db.game_logical_bytes(g.id)?;
            logical += l;
            let profiles: HashMap<i64, Profile> = self.db.profiles(g.id)?.into_iter().map(|p| (p.id, p)).collect();
            let heads: Vec<i64> = profiles.values().filter_map(|p| p.head_checkpoint_id).collect();
            for c in &cps {
                if c.kind.is_automatic() && c.created_at < cutoff && c.status != Stability::Stable && !heads.contains(&c.id) {
                    cleanup.push(CleanupCandidate {
                        checkpoint: c.clone(),
                        game_name: g.name.clone(),
                        profile_name: profiles.get(&c.profile_id).map(|p| p.name.clone()).unwrap_or_default(),
                        unique_bytes: self.db.unique_bytes(c.id)?,
                    });
                }
            }
            games.push(GameStorage { game_id: g.id, name: g.name.clone(), stored_bytes: self.db.game_stored_bytes(g.id)?, logical_bytes: l, checkpoints: cps.len() });
        }
        let object_count: i64 = self.db.conn.query_row("SELECT COUNT(*) FROM objects", [], |r| r.get(0))?;
        Ok(StorageReport {
            data_dir: self.data_dir.display().to_string(),
            stored_bytes: self.db.stored_bytes()?,
            logical_bytes: logical,
            object_count: object_count as usize,
            free_bytes: system::available_space(&self.data_dir),
            games,
            cleanup,
        })
    }

    pub fn unique_bytes(&self, checkpoint_id: i64) -> Result<i64> {
        self.db.unique_bytes(checkpoint_id)
    }

    /// Re-hash every stored object.
    pub fn verify_all(&self, progress: &dyn Progress) -> Result<VerifyReport> {
        let mut st = self.db.conn.prepare("SELECT hash FROM objects")?;
        let hashes: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut rep = VerifyReport { checked: 0, corrupted: vec![], missing: vec![] };
        for (i, h) in hashes.iter().enumerate() {
            if progress.is_cancelled() {
                return Err(Error::Cancelled);
            }
            progress.report("Verifying", i as u64, hashes.len() as u64);
            if !self.store.path_of(h).is_file() {
                rep.missing.push(short(h).to_string());
            } else if self.store.verify(h).is_err() {
                rep.corrupted.push(short(h).to_string());
            }
            rep.checked += 1;
        }
        Ok(rep)
    }

    // ---------------------------------------------------------------- text diff
    pub fn read_text(&self, source: &TextSource) -> Result<Option<String>> {
        let bytes = match source {
            TextSource::None => return Ok(None),
            TextSource::Object { hash } => {
                let mut f = self.store.open_object(hash)?;
                let mut v = Vec::new();
                f.read_to_end(&mut v).at(self.store.path_of(hash))?;
                v
            }
            TextSource::Working { folder_id, rel_path } => {
                let f = self.db.folder(*folder_id)?;
                let p = safe_join(Path::new(&f.path), rel_path)?;
                if !p.exists() {
                    return Ok(None);
                }
                fs::read(&p).at(&p)?
            }
        };
        if bytes.len() as i64 > MAX_TEXT_DIFF_BYTES {
            return Err(Error::Invalid("file is too large to compare as text".into()));
        }
        let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| {
            // UTF-16 LE with BOM (common for some game configs)
            if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
                let u: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&u)
            } else {
                String::from_utf8_lossy(&bytes).to_string()
            }
        });
        if text.contains('\0') {
            return Err(Error::Invalid("this looks like a binary file".into()));
        }
        Ok(Some(text.trim_start_matches('\u{feff}').to_string()))
    }

    pub fn text_diff(&self, old: &TextSource, new: &TextSource) -> Result<crate::textdiff::TextDiff> {
        let a = self.read_text(old)?.unwrap_or_default();
        let b = self.read_text(new)?.unwrap_or_default();
        Ok(crate::textdiff::diff(&a, &b))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TextSource {
    None,
    #[serde(rename_all = "camelCase")]
    Object { hash: String },
    #[serde(rename_all = "camelCase")]
    Working { folder_id: i64, rel_path: String },
}

pub fn diff_maps(old: &BTreeMap<Key, Entry>, new: &BTreeMap<Key, Entry>, labels: &HashMap<i64, String>) -> Diff {
    let mut d = Diff::default();
    let label = |id: i64| labels.get(&id).cloned().unwrap_or_else(|| "Removed folder".into());
    for (k, n) in new {
        match old.get(k) {
            None => {
                d.added += 1;
                d.changes.push(FileChange {
                    folder_id: k.0, folder_label: label(k.0), rel_path: k.1.clone(), change: ChangeKind::Added,
                    old_hash: None, new_hash: Some(n.hash.clone()), old_size: None, new_size: Some(n.size),
                    text_diffable: is_text_path(&k.1) && n.size <= MAX_TEXT_DIFF_BYTES,
                });
            }
            Some(o) if o.hash != n.hash => {
                d.modified += 1;
                d.changes.push(FileChange {
                    folder_id: k.0, folder_label: label(k.0), rel_path: k.1.clone(), change: ChangeKind::Modified,
                    old_hash: Some(o.hash.clone()), new_hash: Some(n.hash.clone()), old_size: Some(o.size), new_size: Some(n.size),
                    text_diffable: is_text_path(&k.1) && n.size.max(o.size) <= MAX_TEXT_DIFF_BYTES,
                });
            }
            Some(_) => d.unchanged += 1,
        }
    }
    for (k, o) in old {
        if !new.contains_key(k) {
            d.removed += 1;
            d.changes.push(FileChange {
                folder_id: k.0, folder_label: label(k.0), rel_path: k.1.clone(), change: ChangeKind::Removed,
                old_hash: Some(o.hash.clone()), new_hash: None, old_size: Some(o.size), new_size: None,
                text_diffable: is_text_path(&k.1) && o.size <= MAX_TEXT_DIFF_BYTES,
            });
        }
    }
    d.changes.sort_by(|a, b| (a.folder_id, &a.rel_path).cmp(&(b.folder_id, &b.rel_path)));
    d
}

fn default_name(kind: CheckpointKind) -> String {
    match kind {
        CheckpointKind::Launch => "Before launching".into(),
        CheckpointKind::Safety => "Safety checkpoint".into(),
        CheckpointKind::ProfileSwitch => "Before switching profile".into(),
        CheckpointKind::Import => "Imported".into(),
        CheckpointKind::Manual => "Checkpoint".into(),
    }
}

fn lock_or_io(path: &Path, e: std::io::Error) -> Error {
    if matches!(e.raw_os_error(), Some(32) | Some(33)) {
        Error::Locked(path.display().to_string())
    } else {
        Error::Io { path: path.to_path_buf(), source: e }
    }
}

fn remove_empty_parents(root: &Path, file: &Path) {
    let mut cur = file.parent();
    while let Some(dir) = cur {
        if dir == root || !dir.starts_with(root) {
            break;
        }
        if fs::remove_dir(dir).is_err() {
            break; // not empty (or not ours to remove)
        }
        cur = dir.parent();
    }
}

/// Canonicalise without the Windows `\\?\` prefix, for prefix comparisons.
fn dunce(p: &Path) -> PathBuf {
    let c = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = c.to_string_lossy().to_string();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    PathBuf::from(if cfg!(windows) { s.to_lowercase() } else { s })
}
