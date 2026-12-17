//! Headless end-to-end check used to verify release builds (`ModCheckpoint.exe --self-test`).
//! Works entirely inside a temporary folder.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::engine::{Engine, NewFolder, NewGame, NoProgress, RestoreOptions};
use crate::model::{CheckpointKind, FolderKind};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfTestReport {
    pub version: String,
    pub ok: bool,
    pub checks: Vec<(String, bool)>,
    pub error: Option<String>,
}

pub fn run(work: &Path) -> SelfTestReport {
    let mut checks = Vec::new();
    let res = (|| -> crate::Result<()> {
        let game_dir = work.join("game").join("Mods");
        fs::create_dir_all(game_dir.join("CoolMod")).unwrap();
        fs::write(game_dir.join("CoolMod").join("mod.dll"), vec![7u8; 300_000]).unwrap();
        fs::write(game_dir.join("settings.ini"), "[General]\nvolume=5\n").unwrap();
        let mut e = Engine::open(work.join("data"))?;
        let g = e.add_game(NewGame {
            name: "Self-test game".into(),
            steam_app_id: None,
            template_id: None,
            exe_path: None,
            launch_args: None,
            process_names: vec![],
            folders: vec![NewFolder { label: "Mods".into(), path: game_dir.display().to_string(), kind: FolderKind::Normal, excludes: vec![] }],
        })?;
        let good = e.create_checkpoint(g.id, "Working setup", "", CheckpointKind::Manual, &NoProgress)?;
        checks.push(("checkpoint created".into(), good.file_count == 2));

        fs::write(game_dir.join("settings.ini"), "[General]\nvolume=11\n").unwrap();
        fs::write(game_dir.join("broken.esp"), b"junk").unwrap();
        fs::remove_file(game_dir.join("CoolMod").join("mod.dll")).unwrap();
        let st = e.status(g.id)?;
        checks.push(("changes detected".into(), st.diff.added == 1 && st.diff.modified == 1 && st.diff.removed == 1));

        let rep = e.restore(good.id, &RestoreOptions { files: None, remove_extra: true }, true, &NoProgress)?;
        checks.push(("restore verified".into(), rep.verified == 2 && rep.deleted == 1));
        checks.push((
            "files match backup".into(),
            fs::read_to_string(game_dir.join("settings.ini")).unwrap().contains("volume=5")
                && fs::metadata(game_dir.join("CoolMod").join("mod.dll")).map(|m| m.len() == 300_000).unwrap_or(false)
                && !game_dir.join("broken.esp").exists(),
        ));
        let safety = rep.safety_checkpoint_id.map(|id| e.db.checkpoint(id)).transpose()?;
        checks.push(("safety checkpoint kept".into(), safety.map(|s| s.kind == CheckpointKind::Safety).unwrap_or(false)));
        let v = e.verify_all(&NoProgress)?;
        checks.push(("store integrity".into(), v.corrupted.is_empty() && v.missing.is_empty()));
        Ok(())
    })();
    let ok = res.is_ok() && checks.iter().all(|(_, v)| *v);
    SelfTestReport { version: env!("CARGO_PKG_VERSION").into(), ok, checks, error: res.err().map(|e| e.to_string()) }
}
