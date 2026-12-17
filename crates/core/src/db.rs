//! SQLite metadata: games, folders, profiles, checkpoints and their file entries.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::error::{Error, Result};
use crate::model::*;

const SCHEMA_VERSION: i64 = 1;

pub struct Db {
    pub conn: Connection,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn json_vec(v: &[String]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

fn parse_vec(s: String) -> Vec<String> {
    serde_json::from_str(&s).unwrap_or_default()
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS games (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                steam_app_id INTEGER,
                template_id TEXT,
                exe_path TEXT,
                launch_args TEXT,
                process_names TEXT NOT NULL DEFAULT '[]',
                active_profile_id INTEGER,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS folders (
                id INTEGER PRIMARY KEY,
                game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
                label TEXT NOT NULL,
                path TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT 'normal',
                excludes TEXT NOT NULL DEFAULT '[]'
            );
            CREATE TABLE IF NOT EXISTS profiles (
                id INTEGER PRIMARY KEY,
                game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                head_checkpoint_id INTEGER,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS checkpoints (
                id INTEGER PRIMARY KEY,
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                parent_id INTEGER,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                kind TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'unmarked',
                created_at INTEGER NOT NULL,
                file_count INTEGER NOT NULL DEFAULT 0,
                total_size INTEGER NOT NULL DEFAULT 0,
                added INTEGER NOT NULL DEFAULT 0,
                modified INTEGER NOT NULL DEFAULT 0,
                removed INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS entries (
                checkpoint_id INTEGER NOT NULL REFERENCES checkpoints(id) ON DELETE CASCADE,
                folder_id INTEGER NOT NULL,
                rel_path TEXT NOT NULL,
                hash TEXT NOT NULL,
                size INTEGER NOT NULL,
                mtime_ms INTEGER NOT NULL,
                readonly INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (checkpoint_id, folder_id, rel_path)
            ) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS entries_hash ON entries(hash);
            CREATE TABLE IF NOT EXISTS objects (
                hash TEXT PRIMARY KEY,
                size INTEGER NOT NULL
            ) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            "#,
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO meta(key, value) VALUES ('schema_version', ?1)",
            params![SCHEMA_VERSION.to_string()],
        )?;
        Ok(Self { conn })
    }

    // ------------------------------------------------------------------ games
    fn row_game(r: &Row) -> rusqlite::Result<Game> {
        Ok(Game {
            id: r.get(0)?,
            name: r.get(1)?,
            steam_app_id: r.get::<_, Option<i64>>(2)?.map(|v| v as u32),
            template_id: r.get(3)?,
            exe_path: r.get(4)?,
            launch_args: r.get(5)?,
            process_names: parse_vec(r.get(6)?),
            active_profile_id: r.get(7)?,
            created_at: r.get(8)?,
        })
    }

    const GAME_COLS: &'static str =
        "id, name, steam_app_id, template_id, exe_path, launch_args, process_names, active_profile_id, created_at";

    pub fn insert_game(&self, g: &Game) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO games(name, steam_app_id, template_id, exe_path, launch_args, process_names, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![g.name, g.steam_app_id, g.template_id, g.exe_path, g.launch_args, json_vec(&g.process_names), now_ms()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_game(&self, g: &Game) -> Result<()> {
        self.conn.execute(
            "UPDATE games SET name=?2, steam_app_id=?3, exe_path=?4, launch_args=?5, process_names=?6 WHERE id=?1",
            params![g.id, g.name, g.steam_app_id, g.exe_path, g.launch_args, json_vec(&g.process_names)],
        )?;
        Ok(())
    }

    pub fn set_active_profile(&self, game_id: i64, profile_id: i64) -> Result<()> {
        self.conn.execute("UPDATE games SET active_profile_id=?2 WHERE id=?1", params![game_id, profile_id])?;
        Ok(())
    }

    pub fn games(&self) -> Result<Vec<Game>> {
        let mut st = self.conn.prepare(&format!("SELECT {} FROM games ORDER BY name COLLATE NOCASE", Self::GAME_COLS))?;
        let rows = st.query_map([], Self::row_game)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn game(&self, id: i64) -> Result<Game> {
        self.conn
            .query_row(&format!("SELECT {} FROM games WHERE id=?1", Self::GAME_COLS), [id], Self::row_game)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("game {id} not found")))
    }

    pub fn delete_game(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM games WHERE id=?1", [id])?;
        Ok(())
    }

    // ---------------------------------------------------------------- folders
    fn row_folder(r: &Row) -> rusqlite::Result<Folder> {
        Ok(Folder {
            id: r.get(0)?,
            game_id: r.get(1)?,
            label: r.get(2)?,
            path: r.get(3)?,
            kind: FolderKind::parse(&r.get::<_, String>(4)?),
            excludes: parse_vec(r.get(5)?),
        })
    }

    pub fn insert_folder(&self, f: &Folder) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO folders(game_id, label, path, kind, excludes) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![f.game_id, f.label, f.path, f.kind.as_str(), json_vec(&f.excludes)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_folder(&self, f: &Folder) -> Result<()> {
        self.conn.execute(
            "UPDATE folders SET label=?2, excludes=?3, kind=?4 WHERE id=?1",
            params![f.id, f.label, json_vec(&f.excludes), f.kind.as_str()],
        )?;
        Ok(())
    }

    pub fn delete_folder(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM folders WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn folders(&self, game_id: i64) -> Result<Vec<Folder>> {
        let mut st = self.conn.prepare(
            "SELECT id, game_id, label, path, kind, excludes FROM folders WHERE game_id=?1 ORDER BY id",
        )?;
        let rows = st.query_map([game_id], Self::row_folder)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn folder(&self, id: i64) -> Result<Folder> {
        self.conn
            .query_row("SELECT id, game_id, label, path, kind, excludes FROM folders WHERE id=?1", [id], Self::row_folder)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("folder {id} not found")))
    }

    // --------------------------------------------------------------- profiles
    fn row_profile(r: &Row) -> rusqlite::Result<Profile> {
        Ok(Profile { id: r.get(0)?, game_id: r.get(1)?, name: r.get(2)?, head_checkpoint_id: r.get(3)?, created_at: r.get(4)? })
    }

    pub fn insert_profile(&self, game_id: i64, name: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO profiles(game_id, name, created_at) VALUES (?1, ?2, ?3)",
            params![game_id, name, now_ms()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn profiles(&self, game_id: i64) -> Result<Vec<Profile>> {
        let mut st = self
            .conn
            .prepare("SELECT id, game_id, name, head_checkpoint_id, created_at FROM profiles WHERE game_id=?1 ORDER BY id")?;
        let rows = st.query_map([game_id], Self::row_profile)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn profile(&self, id: i64) -> Result<Profile> {
        self.conn
            .query_row("SELECT id, game_id, name, head_checkpoint_id, created_at FROM profiles WHERE id=?1", [id], Self::row_profile)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("profile {id} not found")))
    }

    pub fn rename_profile(&self, id: i64, name: &str) -> Result<()> {
        self.conn.execute("UPDATE profiles SET name=?2 WHERE id=?1", params![id, name])?;
        Ok(())
    }

    pub fn delete_profile(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM profiles WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn set_head(&self, profile_id: i64, checkpoint_id: Option<i64>) -> Result<()> {
        self.conn.execute("UPDATE profiles SET head_checkpoint_id=?2 WHERE id=?1", params![profile_id, checkpoint_id])?;
        Ok(())
    }

    // ------------------------------------------------------------ checkpoints
    const CP_COLS: &'static str =
        "id, profile_id, parent_id, name, description, kind, status, created_at, file_count, total_size, added, modified, removed";

    fn row_cp(r: &Row) -> rusqlite::Result<Checkpoint> {
        Ok(Checkpoint {
            id: r.get(0)?,
            profile_id: r.get(1)?,
            parent_id: r.get(2)?,
            name: r.get(3)?,
            description: r.get(4)?,
            kind: CheckpointKind::parse(&r.get::<_, String>(5)?),
            status: Stability::parse(&r.get::<_, String>(6)?),
            created_at: r.get(7)?,
            file_count: r.get(8)?,
            total_size: r.get(9)?,
            added: r.get(10)?,
            modified: r.get(11)?,
            removed: r.get(12)?,
        })
    }

    /// Insert a checkpoint and all its entries atomically. Objects must already be stored.
    pub fn insert_checkpoint(&mut self, cp: &Checkpoint, entries: &[Entry]) -> Result<i64> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO checkpoints(profile_id, parent_id, name, description, kind, status, created_at, file_count, total_size, added, modified, removed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                cp.profile_id, cp.parent_id, cp.name, cp.description, cp.kind.as_str(), cp.status.as_str(),
                cp.created_at, cp.file_count, cp.total_size, cp.added, cp.modified, cp.removed
            ],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut ins = tx.prepare(
                "INSERT INTO entries(checkpoint_id, folder_id, rel_path, hash, size, mtime_ms, readonly) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            let mut obj = tx.prepare("INSERT OR IGNORE INTO objects(hash, size) VALUES (?1, ?2)")?;
            for e in entries {
                ins.execute(params![id, e.folder_id, e.rel_path, e.hash, e.size, e.mtime_ms, e.readonly as i64])?;
                obj.execute(params![e.hash, e.size])?;
            }
        }
        tx.execute("UPDATE profiles SET head_checkpoint_id=?2 WHERE id=?1", params![cp.profile_id, id])?;
        tx.commit()?;
        Ok(id)
    }

    pub fn checkpoints(&self, profile_id: i64) -> Result<Vec<Checkpoint>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {} FROM checkpoints WHERE profile_id=?1 ORDER BY created_at DESC, id DESC",
            Self::CP_COLS
        ))?;
        let rows = st.query_map([profile_id], Self::row_cp)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn checkpoints_for_game(&self, game_id: i64) -> Result<Vec<Checkpoint>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {} FROM checkpoints WHERE profile_id IN (SELECT id FROM profiles WHERE game_id=?1) ORDER BY created_at DESC, id DESC",
            Self::CP_COLS.split(", ").map(|c| format!("checkpoints.{c}")).collect::<Vec<_>>().join(", ")
        ))?;
        let rows = st.query_map([game_id], Self::row_cp)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn checkpoint(&self, id: i64) -> Result<Checkpoint> {
        self.conn
            .query_row(&format!("SELECT {} FROM checkpoints WHERE id=?1", Self::CP_COLS), [id], Self::row_cp)
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("checkpoint {id} not found")))
    }

    pub fn update_checkpoint_meta(&self, id: i64, name: &str, description: &str, status: Stability) -> Result<()> {
        self.conn.execute(
            "UPDATE checkpoints SET name=?2, description=?3, status=?4 WHERE id=?1",
            params![id, name, description, status.as_str()],
        )?;
        Ok(())
    }

    pub fn delete_checkpoint(&mut self, id: i64) -> Result<()> {
        let cp = self.checkpoint(id)?;
        let tx = self.conn.transaction()?;
        // Children inherit the deleted checkpoint's parent so "changes since previous" stays meaningful.
        tx.execute("UPDATE checkpoints SET parent_id=?2 WHERE parent_id=?1", params![id, cp.parent_id])?;
        tx.execute("DELETE FROM entries WHERE checkpoint_id=?1", [id])?;
        tx.execute("DELETE FROM checkpoints WHERE id=?1", [id])?;
        tx.execute(
            "UPDATE profiles SET head_checkpoint_id=?2 WHERE head_checkpoint_id=?1",
            params![id, cp.parent_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn entries(&self, checkpoint_id: i64) -> Result<Vec<Entry>> {
        let mut st = self.conn.prepare(
            "SELECT folder_id, rel_path, hash, size, mtime_ms, readonly FROM entries WHERE checkpoint_id=?1 ORDER BY folder_id, rel_path",
        )?;
        let rows = st
            .query_map([checkpoint_id], |r| {
                Ok(Entry {
                    folder_id: r.get(0)?,
                    rel_path: r.get(1)?,
                    hash: r.get(2)?,
                    size: r.get(3)?,
                    mtime_ms: r.get(4)?,
                    readonly: r.get::<_, i64>(5)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---------------------------------------------------------------- objects
    pub fn unreferenced_objects(&self) -> Result<Vec<(String, i64)>> {
        let mut st = self.conn.prepare(
            "SELECT hash, size FROM objects WHERE NOT EXISTS (SELECT 1 FROM entries WHERE entries.hash = objects.hash)",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn forget_object(&self, hash: &str) -> Result<()> {
        self.conn.execute("DELETE FROM objects WHERE hash=?1", [hash])?;
        Ok(())
    }

    pub fn known_object(&self, hash: &str) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM objects WHERE hash=?1", [hash], |_| Ok(())).optional()?.is_some())
    }

    pub fn stored_bytes(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COALESCE(SUM(size),0) FROM objects", [], |r| r.get(0))?)
    }

    /// Bytes only referenced by this checkpoint (what deleting it would free).
    pub fn unique_bytes(&self, checkpoint_id: i64) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(o.size),0) FROM objects o
             WHERE o.hash IN (SELECT hash FROM entries WHERE checkpoint_id=?1)
               AND NOT EXISTS (SELECT 1 FROM entries e WHERE e.hash=o.hash AND e.checkpoint_id<>?1)",
            [checkpoint_id],
            |r| r.get(0),
        )?)
    }

    /// Stored bytes referenced by any checkpoint of a game.
    pub fn game_stored_bytes(&self, game_id: i64) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(size),0) FROM objects WHERE hash IN (
                SELECT e.hash FROM entries e JOIN checkpoints c ON c.id=e.checkpoint_id
                JOIN profiles p ON p.id=c.profile_id WHERE p.game_id=?1)",
            [game_id],
            |r| r.get(0),
        )?)
    }

    pub fn game_logical_bytes(&self, game_id: i64) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(c.total_size),0) FROM checkpoints c JOIN profiles p ON p.id=c.profile_id WHERE p.game_id=?1",
            [game_id],
            |r| r.get(0),
        )?)
    }

    // --------------------------------------------------------------- settings
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}
