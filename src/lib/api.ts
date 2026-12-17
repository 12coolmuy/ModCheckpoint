import { invoke } from "@tauri-apps/api/core";

export type FolderKind = "normal" | "workshop";
export type CheckpointKind = "manual" | "safety" | "launch" | "profileSwitch" | "import";
export type Stability = "unmarked" | "stable" | "experimental" | "broken";
export type ChangeKind = "added" | "removed" | "modified";

export interface Game {
  id: number;
  name: string;
  steamAppId: number | null;
  templateId: string | null;
  exePath: string | null;
  launchArgs: string | null;
  processNames: string[];
  activeProfileId: number | null;
  createdAt: number;
}
export interface Folder { id: number; gameId: number; label: string; path: string; kind: FolderKind; excludes: string[] }
export interface Profile { id: number; gameId: number; name: string; headCheckpointId: number | null; createdAt: number }
export interface Checkpoint {
  id: number; profileId: number; parentId: number | null; name: string; description: string;
  kind: CheckpointKind; status: Stability; createdAt: number; fileCount: number; totalSize: number;
  added: number; modified: number; removed: number;
}
export interface FileChange {
  folderId: number; folderLabel: string; relPath: string; change: ChangeKind;
  oldHash: string | null; newHash: string | null; oldSize: number | null; newSize: number | null; textDiffable: boolean;
}
export interface Diff { changes: FileChange[]; added: number; removed: number; modified: number; unchanged: number }
export interface WorkingStatus { diff: Diff; skippedLinks: string[]; missingFolders: string[]; fileCount: number; totalSize: number }
export interface GameSummary { game: Game; folders: Folder[]; profiles: Profile[]; checkpointCount: number; lastCheckpointAt: number | null; storedBytes: number }
export interface NewFolder { label: string; path: string; kind: FolderKind; excludes: string[] }
export interface NewGame {
  name: string; steamAppId: number | null; templateId: string | null; exePath: string | null; launchArgs: string | null;
  processNames: string[]; folders: NewFolder[];
}
export interface SteamGame { appId: number; name: string; installDir: string; library: string; workshopDir: string | null }
export interface TemplateFolder { label: string; path: string; kind: FolderKind; excludes: string[] }
export interface Template { id: string; name: string; steamAppId: number | null; processNames: string[]; folders: TemplateFolder[]; notes: string; builtin: boolean }
export interface ResolvedFolder { label: string; path: string; kind: FolderKind; excludes: string[]; exists: boolean }
export interface DetectedGame { steam: SteamGame; template: Template | null; folders: ResolvedFolder[]; alreadyAdded: boolean }
export interface RestoreOptions { files: [number, string][] | null; removeExtra: boolean }
export interface PlannedOp { folderId: number; folderLabel: string; relPath: string; size: number }
export interface RestorePlan {
  checkpointId: number; checkpointName: string; writes: PlannedOp[]; deletes: PlannedOp[]; unchanged: number;
  workshopSkipped: number; bytesToWrite: number; runningProcesses: string[]; hasUnsavedChanges: boolean;
}
export interface RestoreReport { safetyCheckpointId: number | null; written: number; deleted: number; verified: number }
export interface Journal { gameId: number; targetCheckpointId: number; safetyCheckpointId: number | null; startedAt: number }
export interface AppInfo { version: string; dataDir: string; platform: string; steamFound: boolean; pendingJournal: Journal | null; startView: string | null }
export interface GcReport { objectsRemoved: number; bytesFreed: number }
export interface GameStorage { gameId: number; name: string; storedBytes: number; logicalBytes: number; checkpoints: number }
export interface CleanupCandidate { checkpoint: Checkpoint; gameName: string; profileName: string; uniqueBytes: number }
export interface StorageReport {
  dataDir: string; storedBytes: number; logicalBytes: number; objectCount: number; freeBytes: number | null;
  games: GameStorage[]; cleanup: CleanupCandidate[];
}
export interface VerifyReport { checked: number; corrupted: string[]; missing: string[] }
export interface ImportReport { gameId: number; gameName: string; checkpoints: number; objects: number; missingFolders: string[] }
export interface Settings { autoCheckpointOnLaunch: boolean; watchFolders: boolean; closeToTray: boolean }
export type TextSource = { type: "none" } | { type: "object"; hash: string } | { type: "working"; folderId: number; relPath: string };
export interface DiffLine { kind: "equal" | "insert" | "delete"; oldNo: number | null; newNo: number | null; text: string }
export interface Hunk { oldStart: number; newStart: number; lines: DiffLine[] }
export interface TextDiff { hunks: Hunk[]; insertions: number; deletions: number; identical: boolean }
export interface LaunchResult { checkpoint: Checkpoint | null; method: string }
export interface ProgressEvent { phase: string; done: number; total: number }
export interface CmdError { kind: string; message: string }

export function errorMessage(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String((e as CmdError).message);
  return String(e);
}
export function errorKind(e: unknown): string {
  if (e && typeof e === "object" && "kind" in e) return String((e as CmdError).kind);
  return "error";
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listGames: () => invoke<GameSummary[]>("list_games"),
  detectSteamGames: () => invoke<DetectedGame[]>("detect_steam_games"),
  listTemplates: () => invoke<Template[]>("list_templates"),
  resolveTemplate: (templateId: string, installDir: string | null) => invoke<ResolvedFolder[]>("resolve_template", { templateId, installDir }),
  addGame: (game: NewGame) => invoke<Game>("add_game", { game }),
  updateGame: (game: Game) => invoke<Game>("update_game", { game }),
  removeGame: (gameId: number) => invoke<GcReport>("remove_game", { gameId }),
  addFolder: (gameId: number, folder: NewFolder) => invoke<Folder>("add_folder", { gameId, folder }),
  removeFolder: (folderId: number) => invoke<void>("remove_folder", { folderId }),
  updateFolder: (folder: Folder) => invoke<Folder>("update_folder", { folder }),
  relocateFolder: (folderId: number, path: string) => invoke<Folder>("relocate_folder", { folderId, path }),
  status: (gameId: number) => invoke<WorkingStatus>("get_status", { gameId }),
  listCheckpoints: (profileId: number) => invoke<Checkpoint[]>("list_checkpoints", { profileId }),
  createCheckpoint: (gameId: number, name: string, description: string) => invoke<Checkpoint>("create_checkpoint", { gameId, name, description }),
  updateCheckpoint: (id: number, name: string, description: string, status: Stability) => invoke<Checkpoint>("update_checkpoint", { id, name, description, status }),
  deleteCheckpoint: (id: number, allowStable: boolean) => invoke<GcReport>("delete_checkpoint", { id, allowStable }),
  checkpointChanges: (id: number) => invoke<Diff>("checkpoint_changes", { id }),
  compare: (from: number, to: number) => invoke<Diff>("compare", { from, to }),
  textDiff: (oldSrc: TextSource, newSrc: TextSource) => invoke<TextDiff>("text_diff", { old: oldSrc, new: newSrc }),
  planRestore: (id: number, options: RestoreOptions) => invoke<RestorePlan>("plan_restore", { id, options }),
  restore: (id: number, options: RestoreOptions, allowRunning: boolean) => invoke<RestoreReport>("restore", { id, options, allowRunning }),
  undoInterrupted: () => invoke<RestoreReport>("undo_interrupted"),
  dismissInterrupted: () => invoke<void>("dismiss_interrupted"),
  createProfile: (gameId: number, name: string, copyCurrent: boolean) => invoke<Profile>("create_profile", { gameId, name, copyCurrent }),
  switchProfile: (gameId: number, profileId: number, allowRunning: boolean) => invoke<RestoreReport | null>("switch_profile", { gameId, profileId, allowRunning }),
  renameProfile: (profileId: number, name: string) => invoke<void>("rename_profile", { profileId, name }),
  deleteProfile: (profileId: number) => invoke<GcReport>("delete_profile", { profileId }),
  launchGame: (gameId: number) => invoke<LaunchResult>("launch_game", { gameId }),
  runningProcesses: (gameId: number) => invoke<string[]>("running_processes", { gameId }),
  storageReport: () => invoke<StorageReport>("storage_report"),
  uniqueBytes: (id: number) => invoke<number>("unique_bytes", { id }),
  runGc: () => invoke<GcReport>("run_gc"),
  verifyAll: () => invoke<VerifyReport>("verify_all"),
  exportGame: (gameId: number, path: string) => invoke<number>("export_game", { gameId, path }),
  importBackup: (path: string) => invoke<ImportReport>("import_backup", { path }),
  getSettings: () => invoke<Settings>("get_settings"),
  setSetting: (key: string, value: boolean) => invoke<void>("set_setting", { key, value }),
  cancel: () => invoke<void>("cancel_operation"),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
};
