use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: i64,
    pub name: String,
    pub steam_app_id: Option<u32>,
    pub template_id: Option<String>,
    pub exe_path: Option<String>,
    pub launch_args: Option<String>,
    /// Process names (e.g. "SkyrimSE.exe") used to detect that the game is running.
    pub process_names: Vec<String>,
    pub active_profile_id: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FolderKind {
    /// Regular mod/config folder: snapshot and restore.
    Normal,
    /// Steam Workshop content: tracked for change detection only, never restored into
    /// (Steam owns and re-downloads these files).
    Workshop,
}

impl FolderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FolderKind::Normal => "normal",
            FolderKind::Workshop => "workshop",
        }
    }
    pub fn parse(s: &str) -> Self {
        if s == "workshop" { FolderKind::Workshop } else { FolderKind::Normal }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    pub game_id: i64,
    pub label: String,
    pub path: String,
    pub kind: FolderKind,
    /// Glob patterns (relative to the folder) that are ignored, e.g. "*.log".
    pub excludes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: i64,
    pub game_id: i64,
    pub name: String,
    pub head_checkpoint_id: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CheckpointKind {
    Manual,
    /// Created automatically right before a restore, so the restore can be undone.
    Safety,
    /// Created automatically before launching the game.
    Launch,
    /// Created when switching profiles.
    ProfileSwitch,
    Import,
}

impl CheckpointKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CheckpointKind::Manual => "manual",
            CheckpointKind::Safety => "safety",
            CheckpointKind::Launch => "launch",
            CheckpointKind::ProfileSwitch => "profileSwitch",
            CheckpointKind::Import => "import",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "safety" => CheckpointKind::Safety,
            "launch" => CheckpointKind::Launch,
            "profileSwitch" => CheckpointKind::ProfileSwitch,
            "import" => CheckpointKind::Import,
            _ => CheckpointKind::Manual,
        }
    }
    /// Automatic checkpoints are suggested for clean-up first.
    pub fn is_automatic(self) -> bool {
        matches!(self, CheckpointKind::Safety | CheckpointKind::Launch | CheckpointKind::ProfileSwitch)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Stability {
    Unmarked,
    Stable,
    Experimental,
    Broken,
}

impl Stability {
    pub fn as_str(self) -> &'static str {
        match self {
            Stability::Unmarked => "unmarked",
            Stability::Stable => "stable",
            Stability::Experimental => "experimental",
            Stability::Broken => "broken",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "stable" => Stability::Stable,
            "experimental" => Stability::Experimental,
            "broken" => Stability::Broken,
            _ => Stability::Unmarked,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub id: i64,
    pub profile_id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub description: String,
    pub kind: CheckpointKind,
    pub status: Stability,
    pub created_at: i64,
    pub file_count: i64,
    pub total_size: i64,
    /// Change counts relative to the parent checkpoint (filled for listings).
    pub added: i64,
    pub modified: i64,
    pub removed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub folder_id: i64,
    pub rel_path: String,
    pub hash: String,
    pub size: i64,
    pub mtime_ms: i64,
    pub readonly: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub folder_id: i64,
    pub folder_label: String,
    pub rel_path: String,
    pub change: ChangeKind,
    pub old_hash: Option<String>,
    pub new_hash: Option<String>,
    pub old_size: Option<i64>,
    pub new_size: Option<i64>,
    pub text_diffable: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub changes: Vec<FileChange>,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub unchanged: usize,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkingStatus {
    pub diff: Diff,
    pub skipped_links: Vec<String>,
    pub missing_folders: Vec<String>,
    pub file_count: usize,
    pub total_size: u64,
}
