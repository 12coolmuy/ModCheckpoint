//! Local Steam library discovery: reads `libraryfolders.vdf` and `appmanifest_*.acf` from the
//! Steam installation on this PC. No network access, no Steam API.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SteamGame {
    pub app_id: u32,
    pub name: String,
    pub install_dir: String,
    pub library: String,
    pub workshop_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(items) => items.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// Minimal parser for Valve's KeyValues text format.
pub fn parse_vdf(text: &str) -> Option<Vdf> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            '"' => {
                chars.next();
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some(n) = chars.next() {
                                s.push(match n {
                                    'n' => '\n',
                                    't' => '\t',
                                    other => other,
                                });
                            }
                        }
                        '"' => break,
                        other => s.push(other),
                    }
                }
                tokens.push(Some(s));
            }
            '{' => {
                chars.next();
                tokens.push(Some("{".into()));
                tokens.push(None);
            }
            '}' => {
                chars.next();
                tokens.push(Some("}".into()));
                tokens.push(None);
            }
            '/' => {
                // comment until end of line
                while let Some(c) = chars.next() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {
                chars.next();
            }
        }
    }
    // tokens: Some(str) for quoted strings; braces encoded as Some("{")+None marker
    let mut pos = 0;
    fn parse_obj(t: &[Option<String>], pos: &mut usize) -> Vec<(String, Vdf)> {
        let mut items = Vec::new();
        while *pos < t.len() {
            match (&t[*pos], t.get(*pos + 1)) {
                (Some(s), Some(None)) if s == "}" => {
                    *pos += 2;
                    break;
                }
                (Some(key), _) => {
                    *pos += 1;
                    match (t.get(*pos), t.get(*pos + 1)) {
                        (Some(Some(b)), Some(None)) if b == "{" => {
                            *pos += 2;
                            let obj = parse_obj(t, pos);
                            items.push((key.clone(), Vdf::Obj(obj)));
                        }
                        (Some(Some(v)), _) => {
                            *pos += 1;
                            items.push((key.clone(), Vdf::Str(v.clone())));
                        }
                        _ => break,
                    }
                }
                (None, _) => *pos += 1,
            }
        }
        items
    }
    let items = parse_obj(&tokens, &mut pos);
    Some(Vdf::Obj(items))
}

pub fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        use winreg::RegKey;
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam") {
            if let Ok(p) = k.get_value::<String, _>("SteamPath") {
                let p = PathBuf::from(p.replace('/', "\\"));
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
        if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\Valve\Steam") {
            if let Ok(p) = k.get_value::<String, _>("InstallPath") {
                let p = PathBuf::from(p);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
        let p = PathBuf::from(r"C:\Program Files (x86)\Steam");
        if p.is_dir() {
            return Some(p);
        }
        None
    }
    #[cfg(not(windows))]
    {
        let home = dirs::home_dir()?;
        for c in [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"] {
            let p = home.join(c);
            if p.join("steamapps").is_dir() {
                return Some(p);
            }
        }
        None
    }
}

pub fn library_folders(root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![root.to_path_buf()];
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(&vdf) {
        if let Some(Vdf::Obj(top)) = parse_vdf(&text) {
            if let Some((_, Vdf::Obj(items))) = top.first() {
                for (_, v) in items {
                    let path = match v {
                        Vdf::Obj(_) => v.get("path").and_then(|p| p.as_str()).map(String::from),
                        Vdf::Str(s) => Some(s.clone()), // very old format
                    };
                    if let Some(p) = path {
                        let pb = PathBuf::from(p.replace("\\\\", "\\"));
                        if pb.is_dir() && !libs.iter().any(|l| same_path(l, &pb)) {
                            libs.push(pb);
                        }
                    }
                }
            }
        }
    }
    libs
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase().trim_end_matches(['\\', '/']) == b.to_string_lossy().to_lowercase().trim_end_matches(['\\', '/'])
}

pub fn games_in_library(lib: &Path) -> Vec<SteamGame> {
    let apps = lib.join("steamapps");
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&apps) else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        let Some(Vdf::Obj(top)) = parse_vdf(&text) else { continue };
        let Some((_, state)) = top.first() else { continue };
        let app_id = state.get("appid").and_then(|v| v.as_str()).and_then(|s| s.parse::<u32>().ok());
        let gname = state.get("name").and_then(|v| v.as_str());
        let dir = state.get("installdir").and_then(|v| v.as_str());
        if let (Some(app_id), Some(gname), Some(dir)) = (app_id, gname, dir) {
            let install = apps.join("common").join(dir);
            if !install.is_dir() {
                continue;
            }
            let ws = apps.join("workshop").join("content").join(app_id.to_string());
            out.push(SteamGame {
                app_id,
                name: gname.to_string(),
                install_dir: install.display().to_string(),
                library: lib.display().to_string(),
                workshop_dir: ws.is_dir().then(|| ws.display().to_string()),
            });
        }
    }
    out
}

/// Every installed Steam game on this PC (empty if Steam is not installed).
pub fn installed_games() -> Vec<SteamGame> {
    let Some(root) = steam_root() else { return vec![] };
    let mut seen = HashMap::new();
    for lib in library_folders(&root) {
        for g in games_in_library(&lib) {
            seen.entry(g.app_id).or_insert(g);
        }
    }
    let mut v: Vec<SteamGame> = seen.into_values().filter(|g| !is_tool(&g.name)).collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

fn is_tool(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("steamworks common") || n.starts_with("proton") || n.starts_with("steam linux runtime") || n.contains("redistributable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_library_and_manifest() {
        let lib = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"apps" { "228980" "1" }
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}"#;
        let v = parse_vdf(lib).unwrap();
        let top = v.get("libraryfolders").unwrap();
        assert_eq!(top.get("1").unwrap().get("path").unwrap().as_str(), Some("D:\\SteamLibrary"));
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"489830\"\n\t\"name\"\t\t\"The Elder Scrolls V: Skyrim Special Edition\"\n\t\"installdir\"\t\t\"Skyrim Special Edition\"\n}";
        let v = parse_vdf(acf).unwrap();
        let s = v.get("AppState").unwrap();
        assert_eq!(s.get("appid").unwrap().as_str(), Some("489830"));
        assert_eq!(s.get("installdir").unwrap().as_str(), Some("Skyrim Special Edition"));
    }

    #[test]
    fn finds_games_in_fake_library() {
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("steamapps");
        std::fs::create_dir_all(apps.join("common").join("Stardew Valley")).unwrap();
        std::fs::create_dir_all(apps.join("workshop").join("content").join("413150")).unwrap();
        std::fs::write(
            apps.join("appmanifest_413150.acf"),
            "\"AppState\" { \"appid\" \"413150\" \"name\" \"Stardew Valley\" \"installdir\" \"Stardew Valley\" }",
        )
        .unwrap();
        std::fs::write(apps.join("appmanifest_1.acf"), "\"AppState\" { \"appid\" \"1\" \"name\" \"Gone\" \"installdir\" \"Gone\" }").unwrap();
        let games = games_in_library(dir.path());
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].app_id, 413150);
        assert!(games[0].workshop_dir.is_some());
    }
}
