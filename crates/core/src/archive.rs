//! Export / import of a game's checkpoints as a single `.mcpbackup` file (a ZIP archive with a
//! JSON manifest and the content-addressed objects). Every object is re-hashed on import;
//! nothing is added to the database unless the whole archive is intact.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;

use crate::db::now_ms;
use crate::engine::{Engine, Progress};
use crate::error::{Error, IoContext, Result};
use crate::model::*;
use crate::store::is_valid_hash;

const MANIFEST: &str = "modcheckpoint-backup.json";
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: u32,
    app_version: String,
    exported_at: i64,
    game: Game,
    folders: Vec<Folder>,
    profiles: Vec<ProfileExport>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileExport {
    profile: Profile,
    checkpoints: Vec<CheckpointExport>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckpointExport {
    checkpoint: Checkpoint,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub game_id: i64,
    pub game_name: String,
    pub checkpoints: usize,
    pub objects: usize,
    pub missing_folders: Vec<String>,
}

pub fn export_game(engine: &Engine, game_id: i64, dest: &Path, progress: &dyn Progress) -> Result<u64> {
    if dest.exists() {
        return Err(Error::Invalid(format!("{} already exists; choose a new file name", dest.display())));
    }
    let game = engine.db.game(game_id)?;
    let folders = engine.db.folders(game_id)?;
    let mut profiles = Vec::new();
    let mut hashes = BTreeSet::new();
    for p in engine.db.profiles(game_id)? {
        let mut cps = Vec::new();
        for c in engine.db.checkpoints(p.id)? {
            let entries = engine.db.entries(c.id)?;
            for e in &entries {
                hashes.insert(e.hash.clone());
            }
            cps.push(CheckpointExport { checkpoint: c, entries });
        }
        profiles.push(ProfileExport { profile: p, checkpoints: cps });
    }
    for h in &hashes {
        engine.store.verify(h)?;
    }
    let manifest = Manifest {
        format: FORMAT,
        app_version: env!("CARGO_PKG_VERSION").into(),
        exported_at: now_ms(),
        game,
        folders,
        profiles,
    };
    let tmp = dest.with_extension("mcpbackup.part");
    let res = (|| {
        let file = File::create(&tmp).at(&tmp)?;
        let mut zip = zip::ZipWriter::new(file);
        let deflate = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
        zip.start_file(MANIFEST, deflate)?;
        zip.write_all(serde_json::to_string(&manifest)?.as_bytes()).at(&tmp)?;
        let total = hashes.len() as u64;
        for (i, h) in hashes.iter().enumerate() {
            if progress.is_cancelled() {
                return Err(Error::Cancelled);
            }
            progress.report("Exporting", i as u64, total);
            zip.start_file(format!("objects/{h}"), stored)?;
            let mut f = engine.store.open_object(h)?;
            std::io::copy(&mut f, &mut zip).at(engine.store.path_of(h))?;
        }
        let mut file = zip.finish()?;
        file.flush().at(&tmp)?;
        file.sync_all().at(&tmp)?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, dest).at(dest)?;
    Ok(std::fs::metadata(dest).at(dest)?.len())
}

pub fn import_backup(engine: &mut Engine, src: &Path, progress: &dyn Progress) -> Result<ImportReport> {
    let file = File::open(src).at(src)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let manifest: Manifest = {
        let mut m = zip.by_name(MANIFEST).map_err(|_| Error::Invalid("not a ModCheckpoint backup file".into()))?;
        let mut s = String::new();
        m.read_to_string(&mut s).at(src)?;
        serde_json::from_str(&s)?
    };
    if manifest.format > FORMAT {
        return Err(Error::Invalid("this backup was made by a newer ModCheckpoint; please update".into()));
    }
    // Validate entries before touching anything.
    let mut needed = BTreeSet::new();
    for p in &manifest.profiles {
        for c in &p.checkpoints {
            for e in &c.entries {
                crate::paths::validate_rel(&e.rel_path)?;
                if !is_valid_hash(&e.hash) {
                    return Err(Error::Integrity(format!("invalid object id in manifest: {}", e.hash)));
                }
                needed.insert(e.hash.clone());
            }
        }
    }
    // Copy and verify every object (hash is recomputed while streaming).
    let total = needed.len() as u64;
    for (i, h) in needed.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(Error::Cancelled);
        }
        progress.report("Importing", i as u64, total);
        if engine.store.has(h) {
            continue;
        }
        let entry = zip
            .by_name(&format!("objects/{h}"))
            .map_err(|_| Error::Integrity(format!("backup is incomplete: object {} is missing", &h[..10])))?;
        let (got, _) = engine.store.put_reader(entry, src, &mut |_| {})?;
        if &got != h {
            engine.store.remove(&got)?;
            return Err(Error::Integrity(format!("backup is corrupted: object {} does not match its checksum", &h[..10])));
        }
    }

    // All objects present and verified: insert metadata in one transaction.
    let existing: Vec<String> = engine.db.games()?.into_iter().map(|g| g.name).collect();
    let mut name = manifest.game.name.clone();
    if existing.contains(&name) {
        name = format!("{name} (imported)");
    }
    let tx = engine.db.conn.transaction()?;
    tx.execute(
        "INSERT INTO games(name, steam_app_id, template_id, exe_path, launch_args, process_names, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        rusqlite::params![
            name, manifest.game.steam_app_id, manifest.game.template_id, manifest.game.exe_path, manifest.game.launch_args,
            serde_json::to_string(&manifest.game.process_names)?, now_ms()
        ],
    )?;
    let game_id = tx.last_insert_rowid();
    let mut folder_map = HashMap::new();
    let mut missing = Vec::new();
    for f in &manifest.folders {
        tx.execute(
            "INSERT INTO folders(game_id, label, path, kind, excludes) VALUES (?1,?2,?3,?4,?5)",
            rusqlite::params![game_id, f.label, f.path, f.kind.as_str(), serde_json::to_string(&f.excludes)?],
        )?;
        folder_map.insert(f.id, tx.last_insert_rowid());
        if !Path::new(&f.path).is_dir() {
            missing.push(f.label.clone());
        }
    }
    let mut cp_count = 0;
    let mut active = None;
    for p in &manifest.profiles {
        tx.execute(
            "INSERT INTO profiles(game_id, name, created_at) VALUES (?1,?2,?3)",
            rusqlite::params![game_id, p.profile.name, p.profile.created_at],
        )?;
        let pid = tx.last_insert_rowid();
        if manifest.game.active_profile_id == Some(p.profile.id) || active.is_none() {
            active = Some(pid);
        }
        let mut cp_map: HashMap<i64, i64> = HashMap::new();
        // Oldest first so parents exist before children.
        let mut cps: Vec<&CheckpointExport> = p.checkpoints.iter().collect();
        cps.sort_by_key(|c| (c.checkpoint.created_at, c.checkpoint.id));
        for c in cps {
            let k = &c.checkpoint;
            tx.execute(
                "INSERT INTO checkpoints(profile_id, parent_id, name, description, kind, status, created_at, file_count, total_size, added, modified, removed)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                rusqlite::params![
                    pid, k.parent_id.and_then(|x| cp_map.get(&x).copied()), k.name, k.description, k.kind.as_str(), k.status.as_str(),
                    k.created_at, k.file_count, k.total_size, k.added, k.modified, k.removed
                ],
            )?;
            let new_id = tx.last_insert_rowid();
            cp_map.insert(k.id, new_id);
            for e in &c.entries {
                let Some(fid) = folder_map.get(&e.folder_id) else { continue };
                tx.execute(
                    "INSERT INTO entries(checkpoint_id, folder_id, rel_path, hash, size, mtime_ms, readonly) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    rusqlite::params![new_id, fid, e.rel_path, e.hash, e.size, e.mtime_ms, e.readonly as i64],
                )?;
                tx.execute("INSERT OR IGNORE INTO objects(hash, size) VALUES (?1, ?2)", rusqlite::params![e.hash, e.size])?;
            }
            cp_count += 1;
        }
        if let Some(h) = p.profile.head_checkpoint_id.and_then(|x| cp_map.get(&x)) {
            tx.execute("UPDATE profiles SET head_checkpoint_id=?2 WHERE id=?1", rusqlite::params![pid, h])?;
        }
    }
    tx.execute("UPDATE games SET active_profile_id=?2 WHERE id=?1", rusqlite::params![game_id, active])?;
    tx.commit()?;
    Ok(ImportReport { game_id, game_name: name, checkpoints: cp_count, objects: needed.len(), missing_folders: missing })
}
