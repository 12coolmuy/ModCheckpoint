//! Build a demo library for screenshots and manual QA.
//!   cargo run -p modcheckpoint-core --example seed_demo -- <empty dir>
//! Creates synthetic game folders under <dir>/games and ModCheckpoint data under <dir>/data.
//! All files are generated; no real game or mod content is used.

use std::fs;
use std::path::{Path, PathBuf};

use modcheckpoint_core::engine::{NewFolder, NewGame};
use modcheckpoint_core::model::{CheckpointKind, FolderKind, Stability};
use modcheckpoint_core::{Engine, NoProgress, RestoreOptions};

fn w(p: &Path, content: impl AsRef<[u8]>) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn blob(seed: u32, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(2654435761).wrapping_add(1);
    (0..len).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (x & 0xff) as u8 }).collect()
}

fn backdate(e: &Engine, id: i64, hours_ago: f64) {
    let t = modcheckpoint_core::db::now_ms() - (hours_ago * 3_600_000.0) as i64;
    e.db.conn.execute("UPDATE checkpoints SET created_at=?2 WHERE id=?1", rusqlite_params(id, t)).unwrap();
}

fn rusqlite_params(a: i64, b: i64) -> [i64; 2] {
    [a, b]
}

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("target dir"));
    let games = root.join("games");
    let mut e = Engine::open(root.join("data")).unwrap();

    // ---------------- Game 1: a Bethesda-style setup ----------------
    let data = games.join("Skyrim Special Edition").join("Data");
    let ini = games.join("Documents").join("My Games").join("Skyrim Special Edition");
    let lo = games.join("AppData").join("Skyrim Special Edition");
    w(&data.join("Skyrim.esm"), blob(1, 4000)); // excluded base file
    w(&data.join("ImmersiveWeather.esp"), blob(2, 180_000));
    w(&data.join("meshes/weather/clouds01.nif"), blob(3, 900_000));
    w(&data.join("textures/sky/aurora.dds"), blob(4, 2_400_000));
    w(&data.join("BetterInterface.esp"), blob(5, 95_000));
    w(&data.join("interface/menus/inventory.swf"), blob(6, 640_000));
    w(&data.join("SKSE/Plugins/BetterInterface.ini"), "[General]\nbShowWeight=1\nfScale=1.0\n");
    w(&lo.join("plugins.txt"), "# Load order\n*ImmersiveWeather.esp\n*BetterInterface.esp\n");
    w(&ini.join("Skyrim.ini"), "[General]\nsLanguage=ENGLISH\n\n[Display]\nfShadowDistance=3000.0000\niShadowMapResolution=2048\n");
    w(&ini.join("SkyrimPrefs.ini"), "[Display]\niSize W=1920\niSize H=1080\nbFull Screen=1\n");
    let g = e.add_game(NewGame {
        name: "The Elder Scrolls V: Skyrim Special Edition".into(),
        steam_app_id: Some(489830),
        template_id: Some("skyrim-se".into()),
        exe_path: None,
        launch_args: None,
        process_names: vec!["SkyrimSE.exe".into(), "skse64_loader.exe".into()],
        folders: vec![
            NewFolder { label: "Data (mods)".into(), path: data.display().to_string(), kind: FolderKind::Normal, excludes: vec!["Skyrim.esm".into()] },
            NewFolder { label: "Load order (plugins.txt)".into(), path: lo.display().to_string(), kind: FolderKind::Normal, excludes: vec![] },
            NewFolder { label: "INI settings".into(), path: ini.display().to_string(), kind: FolderKind::Normal, excludes: vec!["Saves/**".into()] },
        ],
    }).unwrap();
    let c1 = e.create_checkpoint(g.id, "Fresh install + UI mods", "Base setup with the interface overhaul. Runs fine.", CheckpointKind::Manual, &NoProgress).unwrap();
    e.update_checkpoint(c1.id, &c1.name, &c1.description, Stability::Stable).unwrap();
    backdate(&e, c1.id, 96.0);

    w(&data.join("LushForests.esp"), blob(7, 210_000));
    w(&data.join("textures/landscape/grass01.dds"), blob(8, 3_100_000));
    w(&data.join("textures/landscape/tree_bark.dds"), blob(9, 1_800_000));
    w(&lo.join("plugins.txt"), "# Load order\n*ImmersiveWeather.esp\n*LushForests.esp\n*BetterInterface.esp\n");
    let c2 = e.create_checkpoint(g.id, "Added forest & grass overhaul", "", CheckpointKind::Manual, &NoProgress).unwrap();
    e.update_checkpoint(c2.id, &c2.name, "Looks amazing. 55–60 FPS outdoors.", Stability::Stable).unwrap();
    backdate(&e, c2.id, 50.0);

    w(&ini.join("Skyrim.ini"), "[General]\nsLanguage=ENGLISH\n\n[Display]\nfShadowDistance=8000.0000\niShadowMapResolution=4096\nbEnableContactShadows=1\n");
    let c3 = e.create_checkpoint(g.id, "Before launching", "Created automatically before the game started.", CheckpointKind::Launch, &NoProgress).unwrap();
    backdate(&e, c3.id, 26.0);

    w(&data.join("CombatRebalance.esp"), blob(10, 150_000));
    w(&data.join("scripts/combat_ai.pex"), blob(11, 48_000));
    w(&lo.join("plugins.txt"), "# Load order\n*ImmersiveWeather.esp\n*CombatRebalance.esp\n*LushForests.esp\n*BetterInterface.esp\n");
    w(&data.join("SKSE/Plugins/BetterInterface.ini"), "[General]\nbShowWeight=1\nfScale=0.85\nbCompactMode=1\n");
    let c4 = e.create_checkpoint(g.id, "Testing combat overhaul", "CTD when entering Whiterun?", CheckpointKind::Manual, &NoProgress).unwrap();
    e.update_checkpoint(c4.id, &c4.name, &c4.description, Stability::Broken).unwrap();
    backdate(&e, c4.id, 5.0);

    // Restore the last stable one (creates a safety checkpoint? no: state is saved as c4).
    e.restore(c2.id, &RestoreOptions { files: None, remove_extra: true }, true, &NoProgress).unwrap();
    w(&data.join("ImmersiveWeather.esp"), blob(12, 182_000));
    w(&data.join("textures/sky/nebula.dds"), blob(13, 1_200_000));
    let c5 = e.create_checkpoint(g.id, "Weather mod update 2.4", "Updated weather; combat mod removed.", CheckpointKind::Manual, &NoProgress).unwrap();
    e.update_checkpoint(c5.id, &c5.name, &c5.description, Stability::Experimental).unwrap();
    backdate(&e, c5.id, 1.5);
    // Leave some unsaved changes.
    w(&ini.join("SkyrimPrefs.ini"), "[Display]\niSize W=2560\niSize H=1440\nbFull Screen=0\nbBorderless=1\n");
    w(&data.join("FarmhouseChimneys.esp"), blob(14, 40_000));
    e.create_profile(g.id, "Survival playthrough", true).unwrap();

    // ---------------- Game 2 ----------------
    let mods = games.join("Stardew Valley").join("Mods");
    w(&mods.join("SMAPI-ConsoleCommands/manifest.json"), "{ \"Name\": \"Console Commands\" }");
    w(&mods.join("CozyFarmExpansion/manifest.json"), "{ \"Name\": \"Cozy Farm Expansion\", \"Version\": \"1.2.0\" }");
    w(&mods.join("CozyFarmExpansion/config.json"), "{\n  \"ExtraFields\": true,\n  \"Greenhouses\": 2\n}\n");
    w(&mods.join("CozyFarmExpansion/assets/farm.tmx"), blob(20, 260_000));
    w(&mods.join("RainyDayMusic/music.ogg"), blob(21, 3_500_000));
    let g2 = e.add_game(NewGame {
        name: "Stardew Valley".into(), steam_app_id: Some(413150), template_id: Some("stardew-valley".into()), exe_path: None, launch_args: None,
        process_names: vec!["Stardew Valley.exe".into()],
        folders: vec![NewFolder { label: "SMAPI Mods".into(), path: mods.display().to_string(), kind: FolderKind::Normal, excludes: vec![] }],
    }).unwrap();
    let s1 = e.create_checkpoint(g2.id, "Year 1 setup", "", CheckpointKind::Manual, &NoProgress).unwrap();
    e.update_checkpoint(s1.id, &s1.name, "", Stability::Stable).unwrap();
    backdate(&e, s1.id, 200.0);
    w(&mods.join("CozyFarmExpansion/config.json"), "{\n  \"ExtraFields\": true,\n  \"Greenhouses\": 3,\n  \"SpawnForage\": false\n}\n");
    let s2 = e.create_checkpoint(g2.id, "More greenhouses", "", CheckpointKind::Manual, &NoProgress).unwrap();
    backdate(&e, s2.id, 30.0);

    // ---------------- Game 3: workshop ----------------
    let rw = games.join("RimWorld");
    w(&rw.join("Mods/LocalTweaks/About/About.xml"), "<ModMetaData><name>Local Tweaks</name></ModMetaData>");
    w(&rw.join("Config/ModsConfig.xml"), "<ModsConfigData>\n  <activeMods>\n    <li>ludeon.rimworld</li>\n    <li>local.tweaks</li>\n  </activeMods>\n</ModsConfigData>\n");
    w(&rw.join("workshop/2009463077/About/About.xml"), "<ModMetaData><name>Workshop item</name></ModMetaData>");
    let g3 = e.add_game(NewGame {
        name: "RimWorld".into(), steam_app_id: Some(294100), template_id: Some("rimworld".into()), exe_path: None, launch_args: None,
        process_names: vec!["RimWorldWin64.exe".into()],
        folders: vec![
            NewFolder { label: "Local mods".into(), path: rw.join("Mods").display().to_string(), kind: FolderKind::Normal, excludes: vec![] },
            NewFolder { label: "Mod list & config".into(), path: rw.join("Config").display().to_string(), kind: FolderKind::Normal, excludes: vec![] },
            NewFolder { label: "Steam Workshop mods".into(), path: rw.join("workshop").display().to_string(), kind: FolderKind::Workshop, excludes: vec![] },
        ],
    }).unwrap();
    let r1 = e.create_checkpoint(g3.id, "Colony start", "", CheckpointKind::Manual, &NoProgress).unwrap();
    backdate(&e, r1.id, 400.0);
    println!("demo ready: {}", root.display());
}
