//! Integration tests focused on backup integrity and safe restoration.

use std::fs;
use std::path::{Path, PathBuf};

use modcheckpoint_core::archive::{export_game, import_backup};
use modcheckpoint_core::engine::{NewFolder, NewGame, RestoreOptions, TextSource};
use modcheckpoint_core::model::*;
use modcheckpoint_core::{Engine, Error, NoProgress};
use tempfile::TempDir;

struct Fixture {
    _tmp: TempDir,
    root: PathBuf,
    mods: PathBuf,
    cfg: PathBuf,
    engine: Engine,
    game: Game,
}

fn write(p: &Path, content: impl AsRef<[u8]>) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn fixture() -> Fixture {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    let mods = root.join("Game").join("Mods");
    let cfg = root.join("Config");
    write(&mods.join("SkyUI").join("SkyUI.esp"), vec![1u8; 50_000]);
    write(&mods.join("SkyUI").join("interface.swf"), vec![2u8; 120_000]);
    write(&mods.join("Textures").join("rock.dds"), vec![3u8; 200_000]);
    write(&mods.join("debug.log"), "ignored");
    write(&cfg.join("plugins.txt"), "*SkyUI.esp\n*Rocks.esp\n");
    write(&cfg.join("Game.ini"), "[Display]\nfShadowDistance=3000\n");
    let mut engine = Engine::open(root.join("data")).unwrap();
    let game = engine
        .add_game(NewGame {
            name: "Test Game".into(),
            steam_app_id: None,
            template_id: None,
            exe_path: None,
            launch_args: None,
            process_names: vec![],
            folders: vec![
                NewFolder { label: "Mods".into(), path: mods.display().to_string(), kind: FolderKind::Normal, excludes: vec![] },
                NewFolder { label: "Config".into(), path: cfg.display().to_string(), kind: FolderKind::Normal, excludes: vec![] },
            ],
        })
        .unwrap();
    Fixture { _tmp: tmp, root, mods, cfg, engine, game }
}

fn checkpoint(f: &mut Fixture, name: &str) -> Checkpoint {
    f.engine.create_checkpoint(f.game.id, name, "", CheckpointKind::Manual, &NoProgress).unwrap()
}

fn set_mtime(p: &Path, t: std::time::SystemTime) {
    fs::OpenOptions::new().write(true).open(p).unwrap().set_times(fs::FileTimes::new().set_modified(t)).unwrap();
}

fn mtime(p: &Path) -> std::time::SystemTime {
    fs::metadata(p).unwrap().modified().unwrap()
}

fn full() -> RestoreOptions {
    RestoreOptions { files: None, remove_extra: true }
}

fn snapshot_tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v = Vec::new();
    for e in walkdir::WalkDir::new(dir).sort_by_file_name() {
        let e = e.unwrap();
        if e.file_type().is_file() {
            v.push((e.path().strip_prefix(dir).unwrap().display().to_string(), fs::read(e.path()).unwrap()));
        }
    }
    v
}

#[test]
fn first_checkpoint_stores_everything_except_excluded() {
    let mut f = fixture();
    let cp = checkpoint(&mut f, "Base");
    assert_eq!(cp.file_count, 5, "debug.log must be excluded by default");
    assert_eq!(cp.added, 5);
    assert_eq!(cp.total_size, 50_000 + 120_000 + 200_000 + 22 + 31);
    let status = f.engine.status(f.game.id).unwrap();
    assert!(status.diff.is_empty(), "no changes right after a checkpoint");
}

#[test]
fn identical_content_is_stored_once() {
    let mut f = fixture();
    write(&f.mods.join("Copy").join("rock_copy.dds"), vec![3u8; 200_000]);
    checkpoint(&mut f, "A");
    let objects_after_first = f.engine.store.list().unwrap().len();
    assert_eq!(objects_after_first, 5, "two identical textures share one object");
    // A second checkpoint with no changes stores nothing new.
    checkpoint(&mut f, "B");
    assert_eq!(f.engine.store.list().unwrap().len(), objects_after_first);
    let rep = f.engine.storage_report().unwrap();
    assert!(rep.logical_bytes > rep.stored_bytes * 2 - 1, "dedup makes logical > stored");
}

#[test]
fn detects_added_removed_modified() {
    let mut f = fixture();
    checkpoint(&mut f, "Base");
    write(&f.mods.join("NewMod").join("new.esp"), "new");
    fs::remove_file(f.mods.join("Textures").join("rock.dds")).unwrap();
    write(&f.cfg.join("Game.ini"), "[Display]\nfShadowDistance=8000\n");
    let st = f.engine.status(f.game.id).unwrap();
    assert_eq!((st.diff.added, st.diff.removed, st.diff.modified), (1, 1, 1));
    let cp = checkpoint(&mut f, "Changed");
    assert_eq!((cp.added, cp.removed, cp.modified), (1, 1, 1));
}

#[test]
fn detects_same_size_content_change_even_with_preserved_mtime() {
    let mut f = fixture();
    checkpoint(&mut f, "Base");
    let p = f.cfg.join("Game.ini");
    let before = mtime(&p);
    write(&p, "[Display]\nfShadowDistance=9000\n"); // same length
    set_mtime(&p, before);
    // Status uses size+mtime as a fast path (like git); restore planning re-hashes same-size files.
    let cp = f.engine.db.checkpoints(f.engine.active_profile(f.game.id).unwrap().id).unwrap()[0].clone();
    let plan = f.engine.plan_restore(cp.id, &full()).unwrap();
    assert!(plan.writes.is_empty(), "same size + same mtime is treated as unchanged");
    let p2 = f.cfg.join("plugins.txt");
    write(&p2, "*SkyUI.esp\n*Rocks.esX\n"); // same size, new mtime
    let plan = f.engine.plan_restore(cp.id, &full()).unwrap();
    assert_eq!(plan.writes.len(), 1);
}

#[test]
fn full_restore_brings_back_exact_bytes_and_removes_extras() {
    let mut f = fixture();
    let before_mods = snapshot_tree(&f.mods);
    let before_cfg = snapshot_tree(&f.cfg);
    let good = checkpoint(&mut f, "Working");
    // Break everything.
    write(&f.mods.join("SkyUI").join("SkyUI.esp"), "corrupted");
    fs::remove_dir_all(f.mods.join("Textures")).unwrap();
    write(&f.mods.join("BadMod").join("crash.dll"), vec![9u8; 1000]);
    write(&f.cfg.join("plugins.txt"), "*BadMod.esp\n");
    let rep = f.engine.restore(good.id, &full(), false, &NoProgress).unwrap();
    assert_eq!(rep.written, 3);
    assert_eq!(rep.deleted, 1);
    assert_eq!(rep.verified, 3);
    let mut after_mods = snapshot_tree(&f.mods);
    after_mods.retain(|(n, _)| n != "debug.log");
    let mut expected_mods = before_mods.clone();
    expected_mods.retain(|(n, _)| n != "debug.log");
    assert_eq!(after_mods, expected_mods);
    assert_eq!(snapshot_tree(&f.cfg), before_cfg);
    assert!(!f.mods.join("BadMod").exists(), "empty folder left by removed mod is cleaned up");
    assert!(f.mods.join("debug.log").exists(), "excluded files are never touched");
}

#[test]
fn restore_creates_safety_checkpoint_that_can_undo_it() {
    let mut f = fixture();
    let good = checkpoint(&mut f, "Working");
    write(&f.mods.join("Experimental").join("x.esp"), "experiment");
    write(&f.cfg.join("Game.ini"), "[Display]\nfShadowDistance=99999\n");
    let experimental = snapshot_tree(&f.cfg);
    let rep = f.engine.restore(good.id, &full(), false, &NoProgress).unwrap();
    let safety_id = rep.safety_checkpoint_id.expect("safety checkpoint");
    let safety = f.engine.db.checkpoint(safety_id).unwrap();
    assert_eq!(safety.kind, CheckpointKind::Safety);
    assert!(!f.mods.join("Experimental").exists());
    // Undo: restore the safety checkpoint.
    f.engine.restore(safety_id, &full(), false, &NoProgress).unwrap();
    assert_eq!(fs::read_to_string(f.mods.join("Experimental").join("x.esp")).unwrap(), "experiment");
    assert_eq!(snapshot_tree(&f.cfg), experimental);
}

#[test]
fn no_safety_checkpoint_needed_when_nothing_unsaved() {
    let mut f = fixture();
    let a = checkpoint(&mut f, "A");
    write(&f.cfg.join("Game.ini"), "changed");
    let b = checkpoint(&mut f, "B");
    let rep = f.engine.restore(a.id, &full(), false, &NoProgress).unwrap();
    assert_eq!(rep.safety_checkpoint_id, Some(b.id), "current state was already saved as B");
}

#[test]
fn corrupted_backup_aborts_before_touching_anything() {
    let mut f = fixture();
    let good = checkpoint(&mut f, "Working");
    write(&f.cfg.join("Game.ini"), "[Display]\nfShadowDistance=1\n");
    write(&f.mods.join("SkyUI").join("SkyUI.esp"), "user's newer file");
    let before = (snapshot_tree(&f.mods), snapshot_tree(&f.cfg));
    // Corrupt the stored copy of SkyUI.esp.
    let entry = f.engine.db.entries(good.id).unwrap().into_iter().find(|e| e.rel_path.ends_with("SkyUI.esp")).unwrap();
    let obj = f.engine.store.path_of(&entry.hash);
    modcheckpoint_core::store::clear_readonly(&obj);
    fs::write(&obj, b"bit rot").unwrap();
    let err = f.engine.restore(good.id, &full(), false, &NoProgress).unwrap_err();
    assert!(matches!(err, Error::Integrity(_)), "got {err:?}");
    assert_eq!((snapshot_tree(&f.mods), snapshot_tree(&f.cfg)), before, "no file was modified");
    assert!(f.engine.pending_journal().unwrap().is_none());
    let v = f.engine.verify_all(&NoProgress).unwrap();
    assert_eq!(v.corrupted.len(), 1);
}

#[test]
fn missing_object_aborts_before_touching_anything() {
    let mut f = fixture();
    let good = checkpoint(&mut f, "Working");
    write(&f.cfg.join("plugins.txt"), "changed");
    let before = snapshot_tree(&f.cfg);
    let entry = f.engine.db.entries(good.id).unwrap().into_iter().find(|e| e.rel_path == "plugins.txt").unwrap();
    f.engine.store.remove(&entry.hash).unwrap();
    assert!(matches!(f.engine.restore(good.id, &full(), false, &NoProgress), Err(Error::Integrity(_))));
    assert_eq!(snapshot_tree(&f.cfg), before);
}

#[test]
fn single_file_restore_leaves_other_files_alone() {
    let mut f = fixture();
    let good = checkpoint(&mut f, "Working");
    write(&f.cfg.join("Game.ini"), "bad ini");
    write(&f.cfg.join("plugins.txt"), "new load order I want to keep");
    let cfg_id = f.engine.db.folders(f.game.id).unwrap().into_iter().find(|x| x.label == "Config").unwrap().id;
    let opts = RestoreOptions { files: Some(vec![(cfg_id, "Game.ini".into())]), remove_extra: false };
    let rep = f.engine.restore(good.id, &opts, false, &NoProgress).unwrap();
    assert_eq!(rep.written, 1);
    assert_eq!(fs::read_to_string(f.cfg.join("Game.ini")).unwrap(), "[Display]\nfShadowDistance=3000\n");
    assert_eq!(fs::read_to_string(f.cfg.join("plugins.txt")).unwrap(), "new load order I want to keep");
    // The kept change still shows up as unsaved.
    assert_eq!(f.engine.status(f.game.id).unwrap().diff.modified, 1);
}

#[test]
fn restore_preserves_modification_times() {
    let mut f = fixture();
    let p = f.mods.join("SkyUI").join("SkyUI.esp");
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000);
    set_mtime(&p, old);
    let good = checkpoint(&mut f, "Working");
    write(&p, "changed");
    f.engine.restore(good.id, &full(), false, &NoProgress).unwrap();

    assert_eq!(mtime(&p), old, "load-order tools rely on file dates");
    assert!(f.engine.status(f.game.id).unwrap().diff.is_empty());
}

#[test]
fn restore_handles_read_only_files() {
    let mut f = fixture();
    let p = f.cfg.join("Game.ini");
    modcheckpoint_core::store::set_readonly(&p);
    let good = checkpoint(&mut f, "Working");
    modcheckpoint_core::store::clear_readonly(&p);
    write(&p, "changed");
    f.engine.restore(good.id, &full(), false, &NoProgress).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "[Display]\nfShadowDistance=3000\n");
    assert!(fs::metadata(&p).unwrap().permissions().readonly(), "read-only flag restored");
    modcheckpoint_core::store::clear_readonly(&p);
}

#[test]
fn unicode_and_spaces_in_names() {
    let mut f = fixture();
    write(&f.mods.join("Мод с пробелами").join("ファイル (1).ini"), "a=1");
    let good = checkpoint(&mut f, "Unicode");
    fs::remove_dir_all(f.mods.join("Мод с пробелами")).unwrap();
    f.engine.restore(good.id, &full(), false, &NoProgress).unwrap();
    assert_eq!(fs::read_to_string(f.mods.join("Мод с пробелами").join("ファイル (1).ini")).unwrap(), "a=1");
}

#[test]
fn empty_and_large_files() {
    let mut f = fixture();
    write(&f.mods.join("empty.txt"), b"");
    let big: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
    write(&f.mods.join("big.bsa"), &big);
    let good = checkpoint(&mut f, "Sizes");
    fs::remove_file(f.mods.join("empty.txt")).unwrap();
    write(&f.mods.join("big.bsa"), b"truncated");
    f.engine.restore(good.id, &full(), false, &NoProgress).unwrap();
    assert_eq!(fs::read(f.mods.join("empty.txt")).unwrap().len(), 0);
    assert_eq!(fs::read(f.mods.join("big.bsa")).unwrap(), big);
}

#[test]
fn interrupted_restore_journal_allows_undo() {
    let mut f = fixture();
    let good = checkpoint(&mut f, "Working");
    write(&f.cfg.join("Game.ini"), "my latest tweaks");
    // Simulate a crash mid-restore: a safety checkpoint and journal exist, files half-written.
    let safety = f.engine.create_checkpoint(f.game.id, "Before restoring", "", CheckpointKind::Safety, &NoProgress).unwrap();
    let journal = serde_json::json!({
        "gameId": f.game.id, "targetCheckpointId": good.id, "safetyCheckpointId": safety.id,
        "startedAt": 0, "writes": 3, "deletes": 0
    });
    fs::write(f.engine.data_dir.join("restore-journal.json"), journal.to_string()).unwrap();
    write(&f.cfg.join("Game.ini"), "half-restored garbage");
    // Other restores are blocked until the user decides.
    let other = checkpoint(&mut f, "other");
    assert!(f.engine.restore(other.id, &full(), false, &NoProgress).is_err());
    assert!(f.engine.delete_checkpoint(safety.id, true).is_err(), "safety checkpoint is protected");
    f.engine.undo_interrupted(&NoProgress).unwrap();
    assert_eq!(fs::read_to_string(f.cfg.join("Game.ini")).unwrap(), "my latest tweaks");
    assert!(f.engine.pending_journal().unwrap().is_none());
}

#[cfg(windows)]
#[test]
fn locked_file_is_reported_not_skipped() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut f = fixture();
    checkpoint(&mut f, "Base");
    write(&f.cfg.join("Game.ini"), "changed while game runs");
    let _lock = fs::OpenOptions::new().read(true).share_mode(0).open(f.cfg.join("Game.ini")).unwrap();
    let err = f.engine.create_checkpoint(f.game.id, "x", "", CheckpointKind::Manual, &NoProgress).unwrap_err();
    assert!(matches!(err, Error::Locked(_)), "got {err:?}");
}

#[test]
fn path_traversal_in_stored_entries_is_rejected() {
    let mut f = fixture();
    let good = checkpoint(&mut f, "Working");
    // Tamper with the database as a malicious import might.
    f.engine
        .db
        .conn
        .execute("UPDATE entries SET rel_path='../../escape.txt' WHERE checkpoint_id=?1 AND rel_path='plugins.txt'", [good.id])
        .unwrap();
    fs::remove_file(f.cfg.join("plugins.txt")).unwrap();
    let err = f.engine.restore(good.id, &full(), false, &NoProgress).unwrap_err();
    assert!(matches!(err, Error::UnsafePath(_)), "got {err:?}");
    assert!(!f.root.join("escape.txt").exists());
}

#[cfg(unix)]
#[test]
fn symlinks_are_skipped_and_never_written_through() {
    let mut f = fixture();
    let outside = f.root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "do not touch").unwrap();
    std::os::unix::fs::symlink(&outside, f.mods.join("link")).unwrap();
    let cp = checkpoint(&mut f, "With link");
    let entries = f.engine.db.entries(cp.id).unwrap();
    assert!(entries.iter().all(|e| !e.rel_path.starts_with("link")));
    let st = f.engine.status(f.game.id).unwrap();
    assert_eq!(st.skipped_links.len(), 1);
}

#[cfg(windows)]
#[test]
fn junctions_are_skipped_and_never_written_through() {
    let mut f = fixture();
    let outside = f.root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "do not touch").unwrap();
    let link = f.mods.join("junction");
    let ok = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J", &link.display().to_string(), &outside.display().to_string()])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("mklink /J unavailable; skipping");
        return;
    }
    let cp = checkpoint(&mut f, "With junction");
    let entries = f.engine.db.entries(cp.id).unwrap();
    assert!(entries.iter().all(|e| !e.rel_path.starts_with("junction")), "junction contents not backed up");
    assert_eq!(f.engine.status(f.game.id).unwrap().skipped_links, vec!["Mods/junction".to_string()]);
    // An entry pointing through the junction must be refused at restore time.
    f.engine
        .db
        .conn
        .execute("UPDATE entries SET rel_path='junction/secret.txt' WHERE checkpoint_id=?1 AND rel_path='SkyUI/SkyUI.esp'", [cp.id])
        .unwrap();
    let err = f.engine.restore(cp.id, &full(), false, &NoProgress).unwrap_err();
    assert!(matches!(err, Error::UnsafePath(_)), "got {err:?}");
    assert_eq!(fs::read_to_string(outside.join("secret.txt")).unwrap(), "do not touch");
    fs::remove_dir(&link).unwrap();
}

#[test]
fn tracked_folder_validation() {
    let mut f = fixture();
    let inside = f.mods.join("SkyUI");
    let err = f.engine.add_folder(f.game.id, NewFolder { label: "x".into(), path: inside.display().to_string(), kind: FolderKind::Normal, excludes: vec![] });
    assert!(err.is_err(), "overlapping folder rejected");
    let data = f.engine.data_dir.clone();
    let err = f.engine.add_folder(f.game.id, NewFolder { label: "x".into(), path: data.display().to_string(), kind: FolderKind::Normal, excludes: vec![] });
    assert!(err.is_err(), "own data folder rejected");
    let err = f.engine.add_folder(f.game.id, NewFolder { label: "x".into(), path: f.root.join("nope").display().to_string(), kind: FolderKind::Normal, excludes: vec![] });
    assert!(err.is_err(), "missing folder rejected");
}

#[test]
fn workshop_folders_are_tracked_but_never_restored_into() {
    let mut f = fixture();
    let ws = f.root.join("workshop").join("294100");
    write(&ws.join("12345").join("About.xml"), "v1");
    f.engine.add_folder(f.game.id, NewFolder { label: "Workshop".into(), path: ws.display().to_string(), kind: FolderKind::Workshop, excludes: vec![] }).unwrap();
    let good = checkpoint(&mut f, "Base");
    write(&ws.join("12345").join("About.xml"), "v2 (Steam updated it)");
    let st = f.engine.status(f.game.id).unwrap();
    assert_eq!(st.diff.modified, 1, "workshop updates are detected");
    let rep = f.engine.restore(good.id, &full(), false, &NoProgress).unwrap();
    assert_eq!(rep.written, 0);
    assert_eq!(fs::read_to_string(ws.join("12345").join("About.xml")).unwrap(), "v2 (Steam updated it)");
}

#[test]
fn delete_checkpoint_frees_only_unshared_storage() {
    let mut f = fixture();
    let a = checkpoint(&mut f, "A");
    write(&f.mods.join("Huge").join("big.ba2"), vec![5u8; 400_000]);
    let b = checkpoint(&mut f, "B");
    assert_eq!(f.engine.unique_bytes(b.id).unwrap(), 400_000);
    fs::remove_dir_all(f.mods.join("Huge")).unwrap();
    let _c = checkpoint(&mut f, "C");
    let gc = f.engine.delete_checkpoint(b.id, false).unwrap();
    assert_eq!(gc.bytes_freed, 400_000);
    // A is intact and restorable.
    write(&f.cfg.join("Game.ini"), "x");
    f.engine.restore(a.id, &full(), false, &NoProgress).unwrap();
    assert_eq!(fs::read_to_string(f.cfg.join("Game.ini")).unwrap(), "[Display]\nfShadowDistance=3000\n");
    assert!(f.engine.verify_all(&NoProgress).unwrap().corrupted.is_empty());
}

#[test]
fn stable_checkpoints_need_confirmation_to_delete() {
    let mut f = fixture();
    let a = checkpoint(&mut f, "A");
    f.engine.update_checkpoint(a.id, "A", "works great", Stability::Stable).unwrap();
    assert!(f.engine.delete_checkpoint(a.id, false).is_err());
    assert!(f.engine.delete_checkpoint(a.id, true).is_ok());
}

#[test]
fn gc_removes_orphans_from_interrupted_checkpoints() {
    let mut f = fixture();
    checkpoint(&mut f, "A");
    let orphan = f.root.join("orphan.bin");
    fs::write(&orphan, b"written by a crashed checkpoint").unwrap();
    let (hash, _) = f.engine.store.put_file(&orphan, &mut |_| {}).unwrap();
    assert!(f.engine.store.has(&hash));
    let gc = f.engine.gc().unwrap();
    assert_eq!(gc.objects_removed, 1);
    assert!(!f.engine.store.has(&hash));
}

#[test]
fn profiles_switch_folder_contents_and_keep_unsaved_work() {
    let mut f = fixture();
    checkpoint(&mut f, "Vanilla-ish");
    let survival = f.engine.create_profile(f.game.id, "Survival", true).unwrap();
    let default_id = f.engine.active_profile(f.game.id).unwrap().id;
    // Switch to Survival and install a survival mod there.
    f.engine.switch_profile(f.game.id, survival.id, false, &NoProgress).unwrap();
    write(&f.mods.join("Frostfall").join("frost.esp"), "brr");
    checkpoint(&mut f, "Frostfall added");
    // Back to Default: Frostfall disappears.
    f.engine.switch_profile(f.game.id, default_id, false, &NoProgress).unwrap();
    assert!(!f.mods.join("Frostfall").exists());
    // Unsaved change in Default is preserved when switching away and back.
    write(&f.cfg.join("Game.ini"), "default tweak");
    f.engine.switch_profile(f.game.id, survival.id, false, &NoProgress).unwrap();
    assert!(f.mods.join("Frostfall").join("frost.esp").exists());
    f.engine.switch_profile(f.game.id, default_id, false, &NoProgress).unwrap();
    assert_eq!(fs::read_to_string(f.cfg.join("Game.ini")).unwrap(), "default tweak");
}

#[test]
fn export_import_roundtrip_and_corruption_detection() {
    let mut f = fixture();
    let a = checkpoint(&mut f, "A");
    write(&f.cfg.join("Game.ini"), "v2");
    checkpoint(&mut f, "B");
    let out = f.root.join("backup.mcpbackup");
    export_game(&f.engine, f.game.id, &out, &NoProgress).unwrap();
    assert!(export_game(&f.engine, f.game.id, &out, &NoProgress).is_err(), "never overwrites an existing file");

    // Import into a fresh data directory (another PC).
    let other = TempDir::new().unwrap();
    let mut e2 = Engine::open(other.path().join("data")).unwrap();
    let rep = import_backup(&mut e2, &out, &NoProgress).unwrap();
    assert_eq!(rep.checkpoints, 2);
    let g2 = e2.db.game(rep.game_id).unwrap();
    let cps = e2.db.checkpoints_for_game(g2.id).unwrap();
    assert_eq!(cps.len(), 2);
    assert!(e2.verify_all(&NoProgress).unwrap().corrupted.is_empty());
    let a2 = cps.iter().find(|c| c.name == "A").unwrap();
    assert_eq!(e2.db.entries(a2.id).unwrap().len(), f.engine.db.entries(a.id).unwrap().len());

    // Corrupt one object inside the archive: import must fail and add nothing.
    let bad = f.root.join("bad.mcpbackup");
    {
        let mut src = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap();
        let mut dst = zip::ZipWriter::new(fs::File::create(&bad).unwrap());
        for i in 0..src.len() {
            let mut file = src.by_index(i).unwrap();
            let name = file.name().to_string();
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut data).unwrap();
            if name.starts_with("objects/") && data.len() > 1000 {
                data[500] ^= 0xFF;
            }
            dst.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut dst, &data).unwrap();
        }
        dst.finish().unwrap();
    }
    let third = TempDir::new().unwrap();
    let mut e3 = Engine::open(third.path().join("data")).unwrap();
    let err = import_backup(&mut e3, &bad, &NoProgress).unwrap_err();
    assert!(matches!(err, Error::Integrity(_)), "got {err:?}");
    assert!(e3.db.games().unwrap().is_empty(), "nothing imported from a corrupted backup");
}

#[test]
fn text_diff_between_checkpoints_and_working_copy() {
    let mut f = fixture();
    let a = checkpoint(&mut f, "A");
    write(&f.cfg.join("Game.ini"), "[Display]\nfShadowDistance=8000\nbFull Screen=1\n");
    let cfg_id = f.engine.db.folders(f.game.id).unwrap().into_iter().find(|x| x.label == "Config").unwrap().id;
    let old_hash = f.engine.db.entries(a.id).unwrap().into_iter().find(|e| e.rel_path == "Game.ini").unwrap().hash;
    let d = f
        .engine
        .text_diff(&TextSource::Object { hash: old_hash }, &TextSource::Working { folder_id: cfg_id, rel_path: "Game.ini".into() })
        .unwrap();
    assert_eq!((d.insertions, d.deletions), (2, 1));
}

#[test]
fn missing_folder_blocks_checkpoint_but_not_status() {
    let mut f = fixture();
    checkpoint(&mut f, "A");
    let moved = f.root.join("Config-moved");
    fs::rename(&f.cfg, &moved).unwrap();
    let st = f.engine.status(f.game.id).unwrap();
    assert_eq!(st.missing_folders, vec!["Config".to_string()]);
    assert_eq!(st.diff.removed, 0, "files in a missing folder are not reported as deleted");
    assert!(f.engine.create_checkpoint(f.game.id, "B", "", CheckpointKind::Manual, &NoProgress).is_err());
    let cfg_id = f.engine.db.folders(f.game.id).unwrap().into_iter().find(|x| x.label == "Config").unwrap().id;
    f.engine.relocate_folder(cfg_id, &moved.display().to_string()).unwrap();
    assert!(f.engine.status(f.game.id).unwrap().diff.is_empty());
}

#[test]
fn removing_a_game_never_touches_its_files() {
    let mut f = fixture();
    checkpoint(&mut f, "A");
    let before = snapshot_tree(&f.mods);
    let gc = f.engine.remove_game(f.game.id).unwrap();
    assert!(gc.objects_removed >= 5);
    assert_eq!(snapshot_tree(&f.mods), before);
    assert!(f.engine.store.list().unwrap().is_empty());
}

#[test]
fn self_test_passes() {
    let t = TempDir::new().unwrap();
    let r = modcheckpoint_core::selftest::run(t.path());
    assert!(r.ok, "{r:?}");
}
