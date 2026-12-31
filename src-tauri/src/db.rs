use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRecord {
    pub id: String,
    pub name: String,
    pub install_dir: String,
    pub exe_path: Option<String>,
    pub engine: String,
    pub engine_detail: String,
    pub save_dir: Option<String>,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub notes: String,
    pub launch_args: String,
    pub use_locale_emulator: bool,
    pub locale_profile: String,
    pub playtime_seconds: i64,
    pub last_played: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub id: String,
    pub game_id: Option<String>,
    pub original_path: String,
    pub backup_path: String,
    pub label: String,
    pub kind: String, // "auto" | "snapshot"
    pub size_bytes: i64,
    pub sha256: String,
    pub created_at: String,
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let conn = Connection::open(db_path)
            .map_err(|e| format!("Gagal membuka database SQLite: {e}"))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS games (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                install_dir TEXT NOT NULL UNIQUE,
                exe_path TEXT,
                engine TEXT NOT NULL,
                engine_detail TEXT NOT NULL DEFAULT '',
                save_dir TEXT,
                tags_json TEXT NOT NULL DEFAULT '[]',
                favorite INTEGER NOT NULL DEFAULT 0,
                notes TEXT NOT NULL DEFAULT '',
                launch_args TEXT NOT NULL DEFAULT '',
                use_locale_emulator INTEGER NOT NULL DEFAULT 0,
                locale_profile TEXT NOT NULL DEFAULT '',
                playtime_seconds INTEGER NOT NULL DEFAULT 0,
                last_played TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS save_backups (
                id TEXT PRIMARY KEY,
                game_id TEXT,
                original_path TEXT NOT NULL,
                backup_path TEXT NOT NULL,
                label TEXT NOT NULL DEFAULT '',
                kind TEXT NOT NULL DEFAULT 'auto',
                size_bytes INTEGER NOT NULL DEFAULT 0,
                sha256 TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| format!("Gagal inisialisasi skema database: {e}"))?;

        // Non-destructive migrations for existing Phase 1/2 databases
        let _ = conn.execute(
            "ALTER TABLE games ADD COLUMN launch_args TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE games ADD COLUMN use_locale_emulator INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE games ADD COLUMN locale_profile TEXT NOT NULL DEFAULT ''",
            [],
        );

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let val = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .ok();
        Ok(val)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_game(&self, id: &str) -> Result<Option<GameRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let rec = conn
            .query_row(
                "SELECT id, name, install_dir, exe_path, engine, engine_detail, save_dir,
                        tags_json, favorite, notes, launch_args, use_locale_emulator, locale_profile,
                        playtime_seconds, last_played, created_at, updated_at
                 FROM games WHERE id = ?1",
                params![id],
                Self::map_game_row,
            )
            .ok();
        Ok(rec)
    }

    pub fn list_games(&self) -> Result<Vec<GameRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, install_dir, exe_path, engine, engine_detail, save_dir,
                        tags_json, favorite, notes, launch_args, use_locale_emulator, locale_profile,
                        playtime_seconds, last_played, created_at, updated_at
                 FROM games
                 ORDER BY favorite DESC, updated_at DESC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], Self::map_game_row)
            .map_err(|e| e.to_string())?;

        let mut games = Vec::new();
        for r in rows {
            games.push(r.map_err(|e| e.to_string())?);
        }
        Ok(games)
    }

    fn map_game_row(row: &rusqlite::Row) -> rusqlite::Result<GameRecord> {
        let tags_json: String = row.get(7)?;
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        let fav_int: i64 = row.get(8)?;
        let le_int: i64 = row.get(11)?;
        Ok(GameRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            install_dir: row.get(2)?,
            exe_path: row.get(3)?,
            engine: row.get(4)?,
            engine_detail: row.get(5)?,
            save_dir: row.get(6)?,
            tags,
            favorite: fav_int != 0,
            notes: row.get(9)?,
            launch_args: row.get(10)?,
            use_locale_emulator: le_int != 0,
            locale_profile: row.get(12)?,
            playtime_seconds: row.get(13)?,
            last_played: row.get(14)?,
            created_at: row.get(15)?,
            updated_at: row.get(16)?,
        })
    }

    pub fn upsert_game(&self, game: &GameRecord) -> Result<GameRecord, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let tags_json = serde_json::to_string(&game.tags).unwrap_or_else(|_| "[]".to_string());
        let now = Utc::now().to_rfc3339();

        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM games WHERE install_dir = ?1",
                params![game.install_dir],
                |row| row.get(0),
            )
            .ok();

        let id = existing_id.unwrap_or_else(|| game.id.clone());

        conn.execute(
            "INSERT INTO games (
                id, name, install_dir, exe_path, engine, engine_detail, save_dir,
                tags_json, favorite, notes, launch_args, use_locale_emulator, locale_profile,
                playtime_seconds, last_played, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
             ON CONFLICT(install_dir) DO UPDATE SET
                name = excluded.name,
                exe_path = excluded.exe_path,
                engine = excluded.engine,
                engine_detail = excluded.engine_detail,
                save_dir = COALESCE(excluded.save_dir, games.save_dir),
                updated_at = excluded.updated_at",
            params![
                id,
                game.name,
                game.install_dir,
                game.exe_path,
                game.engine,
                game.engine_detail,
                game.save_dir,
                tags_json,
                if game.favorite { 1 } else { 0 },
                game.notes,
                game.launch_args,
                if game.use_locale_emulator { 1 } else { 0 },
                game.locale_profile,
                game.playtime_seconds,
                game.last_played,
                game.created_at,
                now
            ],
        )
        .map_err(|e| format!("Gagal menyimpan game ke database: {e}"))?;

        let saved = conn
            .query_row(
                "SELECT id, name, install_dir, exe_path, engine, engine_detail, save_dir,
                        tags_json, favorite, notes, launch_args, use_locale_emulator, locale_profile,
                        playtime_seconds, last_played, created_at, updated_at
                 FROM games WHERE id = ?1",
                params![id],
                Self::map_game_row,
            )
            .map_err(|e| format!("Gagal membaca ulang game dari database: {e}"))?;
        Ok(saved)
    }

    pub fn update_game_meta(
        &self,
        id: &str,
        name: Option<String>,
        tags: Option<Vec<String>>,
        favorite: Option<bool>,
        notes: Option<String>,
        save_dir: Option<String>,
        launch_args: Option<String>,
        use_locale_emulator: Option<bool>,
        locale_profile: Option<String>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let now = Utc::now().to_rfc3339();

        if let Some(n) = name {
            conn.execute(
                "UPDATE games SET name = ?1, updated_at = ?2 WHERE id = ?3",
                params![n, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(t) = tags {
            let tags_json = serde_json::to_string(&t).unwrap_or_else(|_| "[]".to_string());
            conn.execute(
                "UPDATE games SET tags_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![tags_json, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(f) = favorite {
            conn.execute(
                "UPDATE games SET favorite = ?1, updated_at = ?2 WHERE id = ?3",
                params![if f { 1 } else { 0 }, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(nt) = notes {
            conn.execute(
                "UPDATE games SET notes = ?1, updated_at = ?2 WHERE id = ?3",
                params![nt, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(sd) = save_dir {
            conn.execute(
                "UPDATE games SET save_dir = ?1, updated_at = ?2 WHERE id = ?3",
                params![sd, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(args) = launch_args {
            conn.execute(
                "UPDATE games SET launch_args = ?1, updated_at = ?2 WHERE id = ?3",
                params![args, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(use_le) = use_locale_emulator {
            conn.execute(
                "UPDATE games SET use_locale_emulator = ?1, updated_at = ?2 WHERE id = ?3",
                params![if use_le { 1 } else { 0 }, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(prof) = locale_profile {
            conn.execute(
                "UPDATE games SET locale_profile = ?1, updated_at = ?2 WHERE id = ?3",
                params![prof, now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn mark_last_played(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE games SET last_played = ?1, updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_game(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        conn.execute("DELETE FROM games WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn insert_backup(&self, backup: &BackupRecord) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        conn.execute(
            "INSERT INTO save_backups (
                id, game_id, original_path, backup_path, label, kind, size_bytes, sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                backup.id,
                backup.game_id,
                backup.original_path,
                backup.backup_path,
                backup.label,
                backup.kind,
                backup.size_bytes,
                backup.sha256,
                backup.created_at
            ],
        )
        .map_err(|e| format!("Gagal mencatat backup: {e}"))?;
        Ok(())
    }

    pub fn list_backups(&self, original_path: Option<&str>) -> Result<Vec<BackupRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let mut out = Vec::new();

        if let Some(orig) = original_path {
            let mut stmt = conn
                .prepare(
                    "SELECT id, game_id, original_path, backup_path, label, kind, size_bytes, sha256, created_at
                     FROM save_backups WHERE original_path = ?1 ORDER BY created_at DESC LIMIT 100",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![orig], Self::map_backup_row)
                .map_err(|e| e.to_string())?;
            for r in rows {
                out.push(r.map_err(|e| e.to_string())?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, game_id, original_path, backup_path, label, kind, size_bytes, sha256, created_at
                     FROM save_backups ORDER BY created_at DESC LIMIT 200",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], Self::map_backup_row)
                .map_err(|e| e.to_string())?;
            for r in rows {
                out.push(r.map_err(|e| e.to_string())?);
            }
        }

        Ok(out)
    }

    pub fn get_backup(&self, id: &str) -> Result<Option<BackupRecord>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        let res = conn
            .query_row(
                "SELECT id, game_id, original_path, backup_path, label, kind, size_bytes, sha256, created_at
                 FROM save_backups WHERE id = ?1",
                params![id],
                Self::map_backup_row,
            )
            .ok();
        Ok(res)
    }

    pub fn delete_backup(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock error".to_string())?;
        conn.execute("DELETE FROM save_backups WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn map_backup_row(row: &rusqlite::Row) -> rusqlite::Result<BackupRecord> {
        Ok(BackupRecord {
            id: row.get(0)?,
            game_id: row.get(1)?,
            original_path: row.get(2)?,
            backup_path: row.get(3)?,
            label: row.get(4)?,
            kind: row.get(5)?,
            size_bytes: row.get(6)?,
            sha256: row.get(7)?,
            created_at: row.get(8)?,
        })
    }
}
