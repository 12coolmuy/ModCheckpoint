#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod watcher;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use modcheckpoint_core::Engine;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};

pub struct AppState {
    pub engine: Arc<Mutex<Engine>>,
    pub cancel: Arc<AtomicBool>,
    pub watcher: Mutex<Option<watcher::Watcher>>,
    pub data_dir: PathBuf,
}

pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("MODCHECKPOINT_DATA_DIR") {
        return PathBuf::from(p);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("ModCheckpoint")
}

fn self_test(args: &[String]) -> i32 {
    let out = args.iter().skip_while(|a| *a != "--self-test").nth(1).cloned();
    let work = std::env::temp_dir().join(format!("modcheckpoint-selftest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let report = modcheckpoint_core::selftest::run(&work);
    let _ = std::fs::remove_dir_all(&work);
    let text = serde_json::to_string_pretty(&report).unwrap_or_default();
    match out {
        Some(p) if !p.starts_with("--") => {
            let _ = std::fs::write(p, &text);
        }
        _ => println!("{text}"),
    }
    if report.ok { 0 } else { 1 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        std::process::exit(self_test(&args));
    }

    let dir = data_dir();
    let engine = match Engine::open(&dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Could not open ModCheckpoint data folder {}: {e}", dir.display());
            std::process::exit(2);
        }
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            engine: Arc::new(Mutex::new(engine)),
            cancel: Arc::new(AtomicBool::new(false)),
            watcher: Mutex::new(None),
            data_dir: dir,
        })
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "Show ModCheckpoint", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let _tray = TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("app icon"))
                .tooltip("ModCheckpoint")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, .. } = event {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            watcher::restart(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let to_tray = state
                    .engine
                    .lock()
                    .ok()
                    .and_then(|e| e.db.setting("close_to_tray").ok().flatten())
                    .map(|v| v == "true")
                    .unwrap_or(false);
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_games,
            commands::detect_steam_games,
            commands::list_templates,
            commands::resolve_template,
            commands::add_game,
            commands::update_game,
            commands::remove_game,
            commands::add_folder,
            commands::remove_folder,
            commands::update_folder,
            commands::relocate_folder,
            commands::get_status,
            commands::list_checkpoints,
            commands::create_checkpoint,
            commands::update_checkpoint,
            commands::delete_checkpoint,
            commands::checkpoint_changes,
            commands::compare,
            commands::text_diff,
            commands::plan_restore,
            commands::restore,
            commands::undo_interrupted,
            commands::dismiss_interrupted,
            commands::create_profile,
            commands::switch_profile,
            commands::rename_profile,
            commands::delete_profile,
            commands::launch_game,
            commands::running_processes,
            commands::storage_report,
            commands::unique_bytes,
            commands::run_gc,
            commands::verify_all,
            commands::export_game,
            commands::import_backup,
            commands::get_settings,
            commands::set_setting,
            commands::cancel_operation,
            commands::open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ModCheckpoint");
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
