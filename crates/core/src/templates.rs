//! Game templates: which folders hold mods/configs for a known game. Built-in templates live
//! in `templates/*.json` in the repository (community contributions welcome); users can drop
//! their own JSON files into `<data dir>/templates/`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::FolderKind;
use crate::steam::SteamGame;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateFolder {
    pub label: String,
    pub path: String,
    #[serde(default = "normal")]
    pub kind: FolderKind,
    #[serde(default)]
    pub excludes: Vec<String>,
}

fn normal() -> FolderKind {
    FolderKind::Normal
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub steam_app_id: Option<u32>,
    #[serde(default)]
    pub process_names: Vec<String>,
    pub folders: Vec<TemplateFolder>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedFolder {
    pub label: String,
    pub path: String,
    pub kind: FolderKind,
    pub excludes: Vec<String>,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGame {
    pub steam: SteamGame,
    pub template: Option<Template>,
    pub folders: Vec<ResolvedFolder>,
    pub already_added: bool,
}

const BUILTIN: &[&str] = &[
    include_str!("../../../templates/skyrim-se.json"),
    include_str!("../../../templates/fallout4.json"),
    include_str!("../../../templates/stardew-valley.json"),
    include_str!("../../../templates/rimworld.json"),
    include_str!("../../../templates/cities-skylines.json"),
    include_str!("../../../templates/baldurs-gate-3.json"),
    include_str!("../../../templates/cyberpunk-2077.json"),
    include_str!("../../../templates/witcher-3.json"),
    include_str!("../../../templates/valheim.json"),
    include_str!("../../../templates/kerbal-space-program.json"),
    include_str!("../../../templates/bannerlord.json"),
    include_str!("../../../templates/minecraft-java.json"),
];

pub fn builtin() -> Vec<Template> {
    BUILTIN
        .iter()
        .map(|s| {
            let mut t: Template = serde_json::from_str(s).expect("built-in template is valid JSON");
            t.builtin = true;
            t
        })
        .collect()
}

/// Built-in templates plus user templates from `dir` (user templates override by id).
pub fn all(user_dir: &Path) -> (Vec<Template>, Vec<String>) {
    let mut list = builtin();
    let mut errors = Vec::new();
    if let Ok(rd) = std::fs::read_dir(user_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            match std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Template>(&s).map_err(|e| e.to_string()).map_err(|e| errors.push(format!("{}: {e}", p.display()))).ok()) {
                Some(mut t) => {
                    t.builtin = false;
                    list.retain(|x| x.id != t.id);
                    list.push(t);
                }
                None => {}
            }
        }
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    (list, errors)
}

pub struct Context {
    pub install: Option<PathBuf>,
    pub workshop: Option<PathBuf>,
}

pub fn expand(path: &str, ctx: &Context) -> Option<PathBuf> {
    let mut s = path.to_string();
    let home = dirs::home_dir()?;
    let subs: Vec<(&str, Option<PathBuf>)> = vec![
        ("{install}", ctx.install.clone()),
        ("{workshop}", ctx.workshop.clone()),
        ("{documents}", dirs::document_dir()),
        ("{appdata}", dirs::config_dir()),
        ("{localappdata}", dirs::data_local_dir()),
        ("{localappdatalow}", Some(home.join("AppData").join("LocalLow"))),
        ("{home}", Some(home.clone())),
    ];
    for (k, v) in subs {
        if s.contains(k) {
            let v = v?;
            s = s.replace(k, &v.display().to_string());
        }
    }
    if s.contains('{') {
        return None;
    }
    let p: PathBuf = s.split(['/', '\\']).collect::<Vec<_>>().join(std::path::MAIN_SEPARATOR_STR).into();
    Some(p)
}

pub fn resolve(t: &Template, ctx: &Context) -> Vec<ResolvedFolder> {
    t.folders
        .iter()
        .filter_map(|f| {
            let p = expand(&f.path, ctx)?;
            Some(ResolvedFolder {
                label: f.label.clone(),
                exists: p.is_dir(),
                path: p.display().to_string(),
                kind: f.kind,
                excludes: f.excludes.clone(),
            })
        })
        .collect()
}

pub fn detect(steam_games: Vec<SteamGame>, templates: &[Template], added_app_ids: &[u32]) -> Vec<DetectedGame> {
    let mut out: Vec<DetectedGame> = steam_games
        .into_iter()
        .map(|g| {
            let template = templates.iter().find(|t| t.steam_app_id == Some(g.app_id)).cloned();
            let ctx = Context { install: Some(PathBuf::from(&g.install_dir)), workshop: g.workshop_dir.as_ref().map(PathBuf::from) };
            let folders = template.as_ref().map(|t| resolve(t, &ctx)).unwrap_or_default();
            DetectedGame { already_added: added_app_ids.contains(&g.app_id), steam: g, template, folders }
        })
        .collect();
    // Games with a template first, then alphabetical.
    out.sort_by(|a, b| b.template.is_some().cmp(&a.template.is_some()).then(a.steam.name.to_lowercase().cmp(&b.steam.name.to_lowercase())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_templates_parse_and_are_unique() {
        let t = builtin();
        assert!(t.len() >= 10);
        let mut ids: Vec<_> = t.iter().map(|t| t.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), t.len());
        for tpl in &t {
            assert!(!tpl.folders.is_empty(), "{} has no folders", tpl.id);
            for f in &tpl.folders {
                crate::scan::build_globs(&f.excludes).unwrap();
            }
        }
    }

    #[test]
    fn expands_install_placeholder() {
        let ctx = Context { install: Some(PathBuf::from("/games/Skyrim")), workshop: None };
        let p = expand("{install}/Data", &ctx).unwrap();
        assert!(p.ends_with("Data"));
        assert!(expand("{workshop}", &ctx).is_none());
    }
}
