//! Tauri commands. Every engine call runs on a blocking worker thread so the UI never freezes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use modcheckpoint_core::archive::{self, ImportReport};
use modcheckpoint_core::engine::{
    GcReport, NewFolder, NewGame, RestoreOptions, RestorePlan, RestoreReport, StorageReport, TextSource, VerifyReport,
};
use modcheckpoint_core::model::*;
use modcheckpoint_core::templates::{self, DetectedGame, ResolvedFolder, Template};
use modcheckpoint_core::textdiff::TextDiff;
use modcheckpoint_core::{process, steam, Engine, Error, Progress};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::{watcher, AppState};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CmdError {
    kind: String,
    message: String,
}

impl From<Error> for CmdError {
    fn from(e: Error) -> Self {
        let kind = match &e {
            Error::Integrity(_) => "integrity",
            Error::Locked(_) => "locked",
            Error::GameRunning(_) => "gameRunning",
            Error::NotFound(_) => "notFound",
            Error::UnsafePath(_) => "unsafePath",
            Error::DiskSpace { .. } => "diskSpace",
            Error::Cancelled => "cancelled",
            Error::Invalid(_) => "invalid",
            _ => "error",
        };
        CmdError { kind: kind.into(), message: e.to_string() }
    }
}

fn internal(msg: impl ToString) -> CmdError {
    CmdError { kind: "error".into(), message: msg.to_string() }
}

type CmdResult<T> = Result<T, CmdError>;

async fn blocking<T, F>(state: &State<'_, AppState>, f: F) -> CmdResult<T>
where
    T: Send + 'static,
    F: FnOnce(&mut Engine) -> modcheckpoint_core::Result<T> + Send + 'static,
{
    let engine = state.engine.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut e = engine.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut e).map_err(CmdError::from)
    })
    .await
    .map_err(internal)?
}

struct Emit {
    app: AppHandle,
    cancel: Arc<AtomicBool>,
    last: Mutex<Instant>,
}

impl Emit {
    fn new(app: &AppHandle, state: &State<'_, AppState>) -> Self {
        state.cancel.store(false, Ordering::SeqCst);
        Emit { app: app.clone(), cancel: state.cancel.clone(), last: Mutex::new(Instant::now() - Duration::from_secs(1)) }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent {
    phase: String,
    done: u64,
    total: u64,
}

impl Progress for Emit {
    fn report(&self, phase: &str, done: u64, total: u64) {
        let mut last = self.last.lock().unwrap();
        if done >= total || last.elapsed() > Duration::from_millis(80) {
            *last = Instant::now();
            let _ = self.app.emit("progress", ProgressEvent { phase: phase.to_string(), done, total });
        }
    }
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

// ------------------------------------------------------------------- app
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: String,
    platform: String,
    steam_found: bool,
    pending_journal: Option<modcheckpoint_core::engine::Journal>,
    start_view: Option<String>,
}

#[tauri::command]
pub async fn app_info(state: State<'_, AppState>) -> CmdResult<AppInfo> {
    let dir = state.data_dir.display().to_string();
    blocking(&state, move |e| {
        Ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            data_dir: dir,
            platform: std::env::consts::OS.into(),
            steam_found: steam::steam_root().is_some(),
            pending_journal: e.pending_journal()?,
            start_view: std::env::var("MODCHECKPOINT_START_VIEW").ok(),
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSummary {
    game: Game,
    folders: Vec<Folder>,
    profiles: Vec<Profile>,
    checkpoint_count: usize,
    last_checkpoint_at: Option<i64>,
    stored_bytes: i64,
}

#[tauri::command]
pub async fn list_games(state: State<'_, AppState>) -> CmdResult<Vec<GameSummary>> {
    blocking(&state, |e| {
        let mut out = Vec::new();
        for g in e.db.games()? {
            let cps = e.db.checkpoints_for_game(g.id)?;
            out.push(GameSummary {
                folders: e.db.folders(g.id)?,
                profiles: e.db.profiles(g.id)?,
                checkpoint_count: cps.len(),
                last_checkpoint_at: cps.first().map(|c| c.created_at),
                stored_bytes: e.db.game_stored_bytes(g.id)?,
                game: g,
            });
        }
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn detect_steam_games(state: State<'_, AppState>) -> CmdResult<Vec<DetectedGame>> {
    let dir = state.data_dir.join("templates");
    blocking(&state, move |e| {
        let (tpls, _) = templates::all(&dir);
        let added: Vec<u32> = e.db.games()?.into_iter().filter_map(|g| g.steam_app_id).collect();
        Ok(templates::detect(steam::installed_games(), &tpls, &added))
    })
    .await
}

#[tauri::command]
pub async fn list_templates(state: State<'_, AppState>) -> CmdResult<Vec<Template>> {
    let dir = state.data_dir.join("templates");
    Ok(templates::all(&dir).0)
}

#[tauri::command]
pub async fn resolve_template(state: State<'_, AppState>, template_id: String, install_dir: Option<String>) -> CmdResult<Vec<ResolvedFolder>> {
    let dir = state.data_dir.join("templates");
    let (tpls, _) = templates::all(&dir);
    let t = tpls.into_iter().find(|t| t.id == template_id).ok_or_else(|| internal("template not found"))?;
    let ctx = templates::Context { install: install_dir.map(PathBuf::from), workshop: None };
    Ok(templates::resolve(&t, &ctx))
}

#[tauri::command]
pub async fn add_game(app: AppHandle, state: State<'_, AppState>, game: NewGame) -> CmdResult<Game> {
    let g = blocking(&state, move |e| e.add_game(game)).await?;
    watcher::restart(&app);
    Ok(g)
}

#[tauri::command]
pub async fn update_game(state: State<'_, AppState>, game: Game) -> CmdResult<Game> {
    blocking(&state, move |e| {
        e.db.update_game(&game)?;
        e.db.game(game.id)
    })
    .await
}

#[tauri::command]
pub async fn remove_game(app: AppHandle, state: State<'_, AppState>, game_id: i64) -> CmdResult<GcReport> {
    let r = blocking(&state, move |e| e.remove_game(game_id)).await?;
    watcher::restart(&app);
    Ok(r)
}

#[tauri::command]
pub async fn add_folder(app: AppHandle, state: State<'_, AppState>, game_id: i64, folder: NewFolder) -> CmdResult<Folder> {
    let f = blocking(&state, move |e| e.add_folder(game_id, folder)).await?;
    watcher::restart(&app);
    Ok(f)
}

#[tauri::command]
pub async fn remove_folder(app: AppHandle, state: State<'_, AppState>, folder_id: i64) -> CmdResult<()> {
    blocking(&state, move |e| e.db.delete_folder(folder_id)).await?;
    watcher::restart(&app);
    Ok(())
}

#[tauri::command]
pub async fn update_folder(state: State<'_, AppState>, folder: Folder) -> CmdResult<Folder> {
    blocking(&state, move |e| {
        modcheckpoint_core::scan::build_globs(&folder.excludes)?;
        e.db.update_folder(&folder)?;
        e.db.folder(folder.id)
    })
    .await
}

#[tauri::command]
pub async fn relocate_folder(app: AppHandle, state: State<'_, AppState>, folder_id: i64, path: String) -> CmdResult<Folder> {
    let f = blocking(&state, move |e| e.relocate_folder(folder_id, &path)).await?;
    watcher::restart(&app);
    Ok(f)
}

// ----------------------------------------------------------- checkpoints
#[tauri::command]
pub async fn get_status(state: State<'_, AppState>, game_id: i64) -> CmdResult<WorkingStatus> {
    blocking(&state, move |e| e.status(game_id)).await
}

#[tauri::command]
pub async fn list_checkpoints(state: State<'_, AppState>, profile_id: i64) -> CmdResult<Vec<Checkpoint>> {
    blocking(&state, move |e| e.db.checkpoints(profile_id)).await
}

#[tauri::command]
pub async fn create_checkpoint(app: AppHandle, state: State<'_, AppState>, game_id: i64, name: String, description: String) -> CmdResult<Checkpoint> {
    let p = Emit::new(&app, &state);
    blocking(&state, move |e| e.create_checkpoint(game_id, &name, &description, CheckpointKind::Manual, &p)).await
}

#[tauri::command]
pub async fn update_checkpoint(state: State<'_, AppState>, id: i64, name: String, description: String, status: Stability) -> CmdResult<Checkpoint> {
    blocking(&state, move |e| e.update_checkpoint(id, &name, &description, status)).await
}

#[tauri::command]
pub async fn delete_checkpoint(state: State<'_, AppState>, id: i64, allow_stable: bool) -> CmdResult<GcReport> {
    blocking(&state, move |e| e.delete_checkpoint(id, allow_stable)).await
}

#[tauri::command]
pub async fn checkpoint_changes(state: State<'_, AppState>, id: i64) -> CmdResult<Diff> {
    blocking(&state, move |e| e.checkpoint_changes(id)).await
}

#[tauri::command]
pub async fn compare(state: State<'_, AppState>, from: i64, to: i64) -> CmdResult<Diff> {
    blocking(&state, move |e| e.diff(Some(from), to)).await
}

#[tauri::command]
pub async fn text_diff(state: State<'_, AppState>, old: TextSource, new: TextSource) -> CmdResult<TextDiff> {
    blocking(&state, move |e| e.text_diff(&old, &new)).await
}

// --------------------------------------------------------------- restore
#[tauri::command]
pub async fn plan_restore(state: State<'_, AppState>, id: i64, options: RestoreOptions) -> CmdResult<RestorePlan> {
    blocking(&state, move |e| e.plan_restore(id, &options)).await
}

#[tauri::command]
pub async fn restore(app: AppHandle, state: State<'_, AppState>, id: i64, options: RestoreOptions, allow_running: bool) -> CmdResult<RestoreReport> {
    let p = Emit::new(&app, &state);
    blocking(&state, move |e| e.restore(id, &options, allow_running, &p)).await
}

#[tauri::command]
pub async fn undo_interrupted(app: AppHandle, state: State<'_, AppState>) -> CmdResult<RestoreReport> {
    let p = Emit::new(&app, &state);
    blocking(&state, move |e| e.undo_interrupted(&p)).await
}

#[tauri::command]
pub async fn dismiss_interrupted(state: State<'_, AppState>) -> CmdResult<()> {
    blocking(&state, |e| e.dismiss_journal()).await
}

// -------------------------------------------------------------- profiles
#[tauri::command]
pub async fn create_profile(state: State<'_, AppState>, game_id: i64, name: String, copy_current: bool) -> CmdResult<Profile> {
    blocking(&state, move |e| e.create_profile(game_id, &name, copy_current)).await
}

#[tauri::command]
pub async fn switch_profile(app: AppHandle, state: State<'_, AppState>, game_id: i64, profile_id: i64, allow_running: bool) -> CmdResult<Option<RestoreReport>> {
    let p = Emit::new(&app, &state);
    blocking(&state, move |e| e.switch_profile(game_id, profile_id, allow_running, &p)).await
}

#[tauri::command]
pub async fn rename_profile(state: State<'_, AppState>, profile_id: i64, name: String) -> CmdResult<()> {
    if name.trim().is_empty() {
        return Err(internal("profile name is required"));
    }
    blocking(&state, move |e| e.db.rename_profile(profile_id, name.trim())).await
}

#[tauri::command]
pub async fn delete_profile(state: State<'_, AppState>, profile_id: i64) -> CmdResult<GcReport> {
    blocking(&state, move |e| e.delete_profile(profile_id)).await
}

// ---------------------------------------------------------------- launch
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    checkpoint: Option<Checkpoint>,
    method: String,
}

#[tauri::command]
pub async fn launch_game(app: AppHandle, state: State<'_, AppState>, game_id: i64) -> CmdResult<LaunchResult> {
    let p = Emit::new(&app, &state);
    let (game, checkpoint) = blocking(&state, move |e| {
        let game = e.db.game(game_id)?;
        let auto = e.db.setting("auto_checkpoint_on_launch")?.map(|v| v != "false").unwrap_or(true);
        let mut cp = None;
        if auto {
            let status = e.status(game_id)?;
            let none_yet = e.active_profile(game_id)?.head_checkpoint_id.is_none();
            if (!status.diff.is_empty() || none_yet) && status.missing_folders.is_empty() {
                cp = Some(e.create_checkpoint(game_id, "Before launching", "Created automatically before the game started.", CheckpointKind::Launch, &p)?);
            }
        }
        Ok((game, cp))
    })
    .await?;
    let method = start_game(&game).map_err(internal)?;
    Ok(LaunchResult { checkpoint, method })
}

fn start_game(game: &Game) -> Result<String, String> {
    if let Some(exe) = game.exe_path.as_ref().filter(|s| !s.is_empty()) {
        let exe = PathBuf::from(exe);
        if !exe.is_file() {
            return Err(format!("game executable not found: {}", exe.display()));
        }
        let args: Vec<String> = game.launch_args.as_deref().map(split_args).unwrap_or_default();
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(args);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.spawn().map_err(|e| e.to_string())?;
        return Ok("exe".into());
    }
    if let Some(id) = game.steam_app_id {
        let url = format!("steam://rungameid/{id}");
        open_url(&url)?;
        return Ok("steam".into());
    }
    Err("set the game's executable (or Steam app ID) in the game settings to launch it from ModCheckpoint".into())
}

fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn running_processes(state: State<'_, AppState>, game_id: i64) -> CmdResult<Vec<String>> {
    let names = blocking(&state, move |e| Ok(e.db.game(game_id)?.process_names)).await?;
    Ok(process::running_matches(&names))
}

// --------------------------------------------------------------- storage
#[tauri::command]
pub async fn storage_report(state: State<'_, AppState>) -> CmdResult<StorageReport> {
    blocking(&state, |e| e.storage_report()).await
}

#[tauri::command]
pub async fn unique_bytes(state: State<'_, AppState>, id: i64) -> CmdResult<i64> {
    blocking(&state, move |e| e.unique_bytes(id)).await
}

#[tauri::command]
pub async fn run_gc(state: State<'_, AppState>) -> CmdResult<GcReport> {
    blocking(&state, |e| e.gc()).await
}

#[tauri::command]
pub async fn verify_all(app: AppHandle, state: State<'_, AppState>) -> CmdResult<VerifyReport> {
    let p = Emit::new(&app, &state);
    blocking(&state, move |e| e.verify_all(&p)).await
}

#[tauri::command]
pub async fn export_game(app: AppHandle, state: State<'_, AppState>, game_id: i64, path: String) -> CmdResult<u64> {
    let p = Emit::new(&app, &state);
    blocking(&state, move |e| archive::export_game(e, game_id, Path::new(&path), &p)).await
}

#[tauri::command]
pub async fn import_backup(app: AppHandle, state: State<'_, AppState>, path: String) -> CmdResult<ImportReport> {
    let p = Emit::new(&app, &state);
    let r = blocking(&state, move |e| archive::import_backup(e, Path::new(&path), &p)).await?;
    watcher::restart(&app);
    Ok(r)
}

// -------------------------------------------------------------- settings
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    auto_checkpoint_on_launch: bool,
    watch_folders: bool,
    close_to_tray: bool,
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    blocking(&state, |e| {
        let b = |k: &str, d: bool| -> modcheckpoint_core::Result<bool> { Ok(e.db.setting(k)?.map(|v| v == "true").unwrap_or(d)) };
        Ok(Settings {
            auto_checkpoint_on_launch: b("auto_checkpoint_on_launch", true)?,
            watch_folders: b("watch_folders", true)?,
            close_to_tray: b("close_to_tray", false)?,
        })
    })
    .await
}

#[tauri::command]
pub async fn set_setting(app: AppHandle, state: State<'_, AppState>, key: String, value: bool) -> CmdResult<()> {
    if !["auto_checkpoint_on_launch", "watch_folders", "close_to_tray"].contains(&key.as_str()) {
        return Err(internal("unknown setting"));
    }
    let k = key.clone();
    blocking(&state, move |e| e.db.set_setting(&k, if value { "true" } else { "false" })).await?;
    if key == "watch_folders" {
        watcher::restart(&app);
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_operation(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// Open a tracked folder (or the data folder) in the file manager. Arbitrary paths are refused.
#[tauri::command]
pub async fn open_folder(state: State<'_, AppState>, path: String) -> CmdResult<()> {
    let data = state.data_dir.display().to_string();
    let allowed = blocking(&state, {
        let path = path.clone();
        move |e| {
            if path == data {
                return Ok(true);
            }
            for g in e.db.games()? {
                if e.db.folders(g.id)?.iter().any(|f| f.path == path) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    })
    .await?;
    if !allowed || !Path::new(&path).is_dir() {
        return Err(internal("folder not available"));
    }
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(&path).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(&path).spawn();
    r.map(|_| ()).map_err(internal)
}
