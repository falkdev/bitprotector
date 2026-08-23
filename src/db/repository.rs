use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::Result;
use std::collections::HashMap;

const DUPLICATE_DRIVE_PATH_ERROR: &str = "Drive path is already registered to another drive pair";

pub type DbPool = Pool<SqliteConnectionManager>;

fn file_connection_manager(db_path: &str) -> SqliteConnectionManager {
    SqliteConnectionManager::file(db_path).with_init(|conn| {
        conn.execute_batch(
            "PRAGMA busy_timeout = 30000; PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;",
        )?;
        Ok(())
    })
}

fn create_file_pool(db_path: &str, max_size: u32, min_idle: Option<u32>) -> anyhow::Result<DbPool> {
    crate::db::backup::apply_pending_restore(db_path)?;
    let manager = file_connection_manager(db_path);

    let mut builder = Pool::builder().max_size(max_size);
    if let Some(min_idle) = min_idle {
        builder = builder.min_idle(Some(min_idle));
    }

    Ok(builder.build(manager)?)
}

/// Create a connection pool for the given database path.
pub fn create_pool(db_path: &str) -> anyhow::Result<DbPool> {
    create_file_pool(db_path, 10, Some(1))
}

/// Create a single-connection pool for CLI commands that share the DB with a running service.
pub fn create_cli_pool(db_path: &str) -> anyhow::Result<DbPool> {
    create_file_pool(db_path, 1, None)
}

/// Whether a process with the given PID is currently running.
///
/// Used to reclaim `sync_settings`'s processing lock immediately when its
/// holder has died. Only checkable on Linux (via `/proc/<pid>`); elsewhere
/// this conservatively assumes the process is alive, leaving the time-based
/// staleness window as the sole reclaim path.
#[cfg(target_os = "linux")]
fn process_is_alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(not(target_os = "linux"))]
fn process_is_alive(_pid: u32) -> bool {
    true
}

/// Create an in-memory pool for testing.
pub fn create_memory_pool() -> anyhow::Result<DbPool> {
    let manager = SqliteConnectionManager::memory().with_init(|conn| {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        Ok(())
    });
    let pool = Pool::builder().max_size(1).build(manager)?;
    Ok(pool)
}

/// Represents a drive pair record.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DrivePair {
    pub id: i64,
    pub name: String,
    pub primary_path: String,
    pub secondary_path: String,
    pub primary_state: String,
    pub secondary_state: String,
    pub active_role: String,
    pub primary_media_type: String,
    pub secondary_media_type: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Represents a tracked file record.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TrackedFile {
    pub id: i64,
    pub drive_pair_id: i64,
    pub relative_path: String,
    pub checksum: String,
    pub file_size: i64,
    pub virtual_path: Option<String>,
    pub is_mirrored: bool,
    pub tracked_direct: bool,
    pub tracked_via_folder: bool,
    pub last_integrity_check_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Represents a tracked folder record.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TrackedFolder {
    pub id: i64,
    pub drive_pair_id: i64,
    pub folder_path: String,
    pub virtual_path: Option<String>,
    pub include_checksum_sidecars: bool,
    pub scanning: bool,
    pub scan_scanned_files: i64,
    pub scan_total_files: i64,
    pub mirroring: bool,
    pub deleting: bool,
    pub mirror_mirrored_files: i64,
    pub mirror_total_files: i64,
    pub last_scanned_at: Option<String>,
    pub last_mirrored_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackingItemKind {
    File,
    Folder,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackingSource {
    Direct,
    Folder,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackingFolderStatus {
    NotScanned,
    Empty,
    Tracked,
    Mirrored,
    Partial,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TrackingItem {
    pub kind: TrackingItemKind,
    pub id: i64,
    pub drive_pair_id: i64,
    pub path: String,
    pub virtual_path: Option<String>,
    pub is_mirrored: Option<bool>,
    pub tracked_direct: Option<bool>,
    pub tracked_via_folder: Option<bool>,
    pub source: TrackingSource,
    pub folder_status: Option<TrackingFolderStatus>,
    pub folder_total_files: Option<i64>,
    pub folder_mirrored_files: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VirtualPathTreeNode {
    pub name: String,
    pub path: String,
    pub item_count: i64,
    pub has_children: bool,
}

/// Represents a sync queue item.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SyncQueueItem {
    pub id: i64,
    pub tracked_file_id: i64,
    pub relative_path: String,
    pub action: String,
    pub status: String,
    pub error_message: Option<String>,
    pub reason: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
}

/// Represents an event log entry.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EventLogEntry {
    pub id: i64,
    pub event_type: String,
    pub tracked_file_id: Option<i64>,
    pub file_path: Option<String>,
    pub message: String,
    pub details: Option<String>,
    pub created_at: String,
}

/// Represents a schedule configuration.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScheduleConfig {
    pub id: i64,
    pub task_type: String,
    pub cron_expr: Option<String>,
    pub interval_seconds: Option<i64>,
    pub max_duration_seconds: Option<i64>,
    pub enabled: bool,
    pub last_run: Option<String>,
    pub next_run: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Represents a database backup configuration.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DbBackupConfig {
    pub id: i64,
    pub backup_path: String,
    pub drive_label: Option<String>,
    pub priority: i64,
    pub enabled: bool,
    pub last_backup: Option<String>,
    pub last_integrity_check: Option<String>,
    pub last_integrity_status: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
}

/// Represents global database backup settings.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DbBackupSettings {
    pub backup_enabled: bool,
    pub backup_interval_seconds: i64,
    pub integrity_enabled: bool,
    pub integrity_interval_seconds: i64,
    pub last_backup_run: Option<String>,
    pub last_integrity_run: Option<String>,
    pub updated_at: String,
}

/// Represents an integrity run summary.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct IntegrityRun {
    pub id: i64,
    pub scope_drive_pair_id: Option<i64>,
    pub recover: bool,
    pub trigger: String,
    pub status: String,
    pub total_files: i64,
    pub processed_files: i64,
    pub attention_files: i64,
    pub recovered_files: i64,
    pub active_workers: i64,
    pub stop_requested: bool,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub error_message: Option<String>,
}

/// Represents a single integrity run file result.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct IntegrityRunResult {
    pub id: i64,
    pub run_id: i64,
    pub file_id: i64,
    pub drive_pair_id: i64,
    pub relative_path: String,
    pub status: String,
    pub recovered: bool,
    pub needs_attention: bool,
    pub checked_at: String,
}

/// Data access repository providing CRUD operations on all entities.
#[derive(Clone)]
pub struct Repository {
    pool: DbPool,
}

impl Repository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    fn conn(&self) -> anyhow::Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        Ok(self.pool.get()?)
    }

    // ─── Drive Pairs ────────────────────────────────────────────────────────────

    pub fn create_drive_pair(
        &self,
        name: &str,
        primary: &str,
        secondary: &str,
    ) -> anyhow::Result<DrivePair> {
        self.create_drive_pair_with_media(name, primary, secondary, "hdd", "hdd")
    }

    pub fn create_drive_pair_with_media(
        &self,
        name: &str,
        primary: &str,
        secondary: &str,
        primary_media_type: &str,
        secondary_media_type: &str,
    ) -> anyhow::Result<DrivePair> {
        let id = {
            let conn = self.conn()?;
            Self::map_drive_pair_create_error(conn.execute(
                "INSERT INTO drive_pairs (
                    name, primary_path, secondary_path,
                    primary_state, secondary_state, active_role,
                    primary_media_type, secondary_media_type
                 ) VALUES (?1, ?2, ?3, 'active', 'active', 'primary', ?4, ?5)",
                rusqlite::params![
                    name,
                    primary,
                    secondary,
                    primary_media_type,
                    secondary_media_type
                ],
            ))?;
            conn.last_insert_rowid()
        };
        self.get_drive_pair(id)
    }

    pub fn is_duplicate_drive_path_error(err: &anyhow::Error) -> bool {
        err.chain()
            .any(|e| e.to_string() == DUPLICATE_DRIVE_PATH_ERROR)
    }

    fn map_drive_pair_create_error(result: rusqlite::Result<usize>) -> anyhow::Result<usize> {
        match result {
            Ok(rows) => Ok(rows),
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error {
                    extended_code: rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER,
                    ..
                },
                Some(ref msg),
            )) if msg.contains("drive path already registered") => {
                anyhow::bail!(DUPLICATE_DRIVE_PATH_ERROR)
            }
            Err(err) => Err(err.into()),
        }
    }

    pub fn get_drive_pair(&self, id: i64) -> anyhow::Result<DrivePair> {
        let conn = self.conn()?;
        let pair = conn.query_row(
            "SELECT id, name, primary_path, secondary_path, primary_state, secondary_state,
                    active_role, primary_media_type, secondary_media_type, created_at, updated_at
             FROM drive_pairs WHERE id = ?1",
            rusqlite::params![id],
            |row| {
                Ok(DrivePair {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    primary_path: row.get(2)?,
                    secondary_path: row.get(3)?,
                    primary_state: row.get(4)?,
                    secondary_state: row.get(5)?,
                    active_role: row.get(6)?,
                    primary_media_type: row.get(7)?,
                    secondary_media_type: row.get(8)?,
                    created_at: row.get(9)?,
                    updated_at: row.get(10)?,
                })
            },
        )?;
        Ok(pair)
    }

    pub fn list_drive_pairs(&self) -> anyhow::Result<Vec<DrivePair>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, primary_path, secondary_path, primary_state, secondary_state,
                    active_role, primary_media_type, secondary_media_type, created_at, updated_at
             FROM drive_pairs ORDER BY id",
        )?;
        let pairs = stmt
            .query_map([], |row| {
                Ok(DrivePair {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    primary_path: row.get(2)?,
                    secondary_path: row.get(3)?,
                    primary_state: row.get(4)?,
                    secondary_state: row.get(5)?,
                    active_role: row.get(6)?,
                    primary_media_type: row.get(7)?,
                    secondary_media_type: row.get(8)?,
                    created_at: row.get(9)?,
                    updated_at: row.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(pairs)
    }

    pub fn update_drive_pair(
        &self,
        id: i64,
        name: Option<&str>,
        primary: Option<&str>,
        secondary: Option<&str>,
    ) -> anyhow::Result<DrivePair> {
        self.update_drive_pair_with_media(id, name, primary, secondary, None, None)
    }

    pub fn update_drive_pair_with_media(
        &self,
        id: i64,
        name: Option<&str>,
        primary: Option<&str>,
        secondary: Option<&str>,
        primary_media_type: Option<&str>,
        secondary_media_type: Option<&str>,
    ) -> anyhow::Result<DrivePair> {
        {
            let conn = self.conn()?;
            if let Some(n) = name {
                conn.execute(
                    "UPDATE drive_pairs SET name=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![n, id],
                )?;
            }
            if let Some(p) = primary {
                conn.execute("UPDATE drive_pairs SET primary_path=?1, updated_at=datetime('now') WHERE id=?2", rusqlite::params![p, id])?;
            }
            if let Some(s) = secondary {
                conn.execute("UPDATE drive_pairs SET secondary_path=?1, updated_at=datetime('now') WHERE id=?2", rusqlite::params![s, id])?;
            }
            if let Some(pmt) = primary_media_type {
                conn.execute("UPDATE drive_pairs SET primary_media_type=?1, updated_at=datetime('now') WHERE id=?2", rusqlite::params![pmt, id])?;
            }
            if let Some(smt) = secondary_media_type {
                conn.execute("UPDATE drive_pairs SET secondary_media_type=?1, updated_at=datetime('now') WHERE id=?2", rusqlite::params![smt, id])?;
            }
        }
        self.get_drive_pair(id)
    }

    pub fn update_drive_pair_runtime(
        &self,
        id: i64,
        primary_path: Option<&str>,
        secondary_path: Option<&str>,
        primary_state: Option<&str>,
        secondary_state: Option<&str>,
        active_role: Option<&str>,
    ) -> anyhow::Result<DrivePair> {
        {
            let conn = self.conn()?;
            if let Some(path) = primary_path {
                conn.execute(
                    "UPDATE drive_pairs SET primary_path=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![path, id],
                )?;
            }
            if let Some(path) = secondary_path {
                conn.execute(
                    "UPDATE drive_pairs SET secondary_path=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![path, id],
                )?;
            }
            if let Some(state) = primary_state {
                conn.execute(
                    "UPDATE drive_pairs SET primary_state=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![state, id],
                )?;
            }
            if let Some(state) = secondary_state {
                conn.execute(
                    "UPDATE drive_pairs SET secondary_state=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![state, id],
                )?;
            }
            if let Some(role) = active_role {
                conn.execute(
                    "UPDATE drive_pairs SET active_role=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![role, id],
                )?;
            }
        }
        self.get_drive_pair(id)
    }

    pub fn delete_drive_pair(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tracked_files WHERE drive_pair_id=?1",
            rusqlite::params![id],
            |r| r.get(0),
        )?;
        if count > 0 {
            anyhow::bail!("Cannot delete drive pair: {count} files are still tracked");
        }
        conn.execute("DELETE FROM drive_pairs WHERE id=?1", rusqlite::params![id])?;
        Ok(())
    }

    pub fn mark_drive_pair_unmirrored(&self, drive_pair_id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_files SET is_mirrored=0, updated_at=datetime('now') WHERE drive_pair_id=?1",
            rusqlite::params![drive_pair_id],
        )?;
        Ok(())
    }

    pub fn count_tracked_files_for_drive_pair(&self, drive_pair_id: i64) -> anyhow::Result<i64> {
        let conn = self.conn()?;
        let count = conn.query_row(
            "SELECT COUNT(*) FROM tracked_files WHERE drive_pair_id=?1",
            rusqlite::params![drive_pair_id],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    // ─── Tracked Files ──────────────────────────────────────────────────────────

    pub fn create_tracked_file(
        &self,
        drive_pair_id: i64,
        relative_path: &str,
        checksum: &str,
        file_size: i64,
        virtual_path: Option<&str>,
    ) -> anyhow::Result<TrackedFile> {
        self.create_tracked_file_with_source(
            drive_pair_id,
            relative_path,
            checksum,
            file_size,
            virtual_path,
            true,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_tracked_file_with_source(
        &self,
        drive_pair_id: i64,
        relative_path: &str,
        checksum: &str,
        file_size: i64,
        virtual_path: Option<&str>,
        tracked_direct: bool,
        tracked_via_folder: bool,
    ) -> anyhow::Result<TrackedFile> {
        let id = {
            let conn = self.conn()?;
            conn.execute(
                "INSERT INTO tracked_files (
                    drive_pair_id, relative_path, checksum, file_size, virtual_path,
                    tracked_direct, tracked_via_folder
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    drive_pair_id,
                    relative_path,
                    checksum,
                    file_size,
                    virtual_path,
                    tracked_direct as i64,
                    tracked_via_folder as i64
                ],
            )?;
            conn.last_insert_rowid()
        };
        self.get_tracked_file(id)
    }

    pub fn get_tracked_file(&self, id: i64) -> anyhow::Result<TrackedFile> {
        let conn = self.conn()?;
        let file = conn.query_row(
            "SELECT id, drive_pair_id, relative_path, checksum, file_size, virtual_path,
                    is_mirrored, tracked_direct, tracked_via_folder,
                    last_integrity_check_at, created_at, updated_at
             FROM tracked_files WHERE id=?1",
            rusqlite::params![id],
            |row| {
                Ok(TrackedFile {
                    id: row.get(0)?,
                    drive_pair_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    checksum: row.get(3)?,
                    file_size: row.get(4)?,
                    virtual_path: row.get(5)?,
                    is_mirrored: row.get::<_, i64>(6)? != 0,
                    tracked_direct: row.get::<_, i64>(7)? != 0,
                    tracked_via_folder: row.get::<_, i64>(8)? != 0,
                    last_integrity_check_at: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            },
        )?;
        Ok(file)
    }

    pub fn get_tracked_file_by_path(
        &self,
        drive_pair_id: i64,
        relative_path: &str,
    ) -> anyhow::Result<TrackedFile> {
        let conn = self.conn()?;
        let file = conn.query_row(
            "SELECT id, drive_pair_id, relative_path, checksum, file_size, virtual_path,
                    is_mirrored, tracked_direct, tracked_via_folder,
                    last_integrity_check_at, created_at, updated_at
             FROM tracked_files WHERE drive_pair_id=?1 AND relative_path=?2",
            rusqlite::params![drive_pair_id, relative_path],
            |row| {
                Ok(TrackedFile {
                    id: row.get(0)?,
                    drive_pair_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    checksum: row.get(3)?,
                    file_size: row.get(4)?,
                    virtual_path: row.get(5)?,
                    is_mirrored: row.get::<_, i64>(6)? != 0,
                    tracked_direct: row.get::<_, i64>(7)? != 0,
                    tracked_via_folder: row.get::<_, i64>(8)? != 0,
                    last_integrity_check_at: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            },
        )?;
        Ok(file)
    }

    pub fn list_tracked_files(
        &self,
        drive_pair_id: Option<i64>,
        virtual_path_prefix: Option<&str>,
        is_mirrored: Option<bool>,
        page: i64,
        per_page: i64,
    ) -> anyhow::Result<(Vec<TrackedFile>, i64)> {
        use rusqlite::types::Value;
        let conn = self.conn()?;
        let offset = (page - 1) * per_page;

        let mut params: Vec<Value> = Vec::new();
        let mut conditions = Vec::new();
        if let Some(id) = drive_pair_id {
            conditions.push(format!("drive_pair_id = ?{}", params.len() + 1));
            params.push(Value::Integer(id));
        }
        if let Some(prefix) = virtual_path_prefix {
            conditions.push(format!("virtual_path LIKE ?{} || '%'", params.len() + 1));
            params.push(Value::Text(prefix.to_string()));
        }
        if let Some(mirrored) = is_mirrored {
            conditions.push(format!("is_mirrored = ?{}", params.len() + 1));
            params.push(Value::Integer(mirrored as i64));
        }
        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        let query = format!(
            "SELECT id, drive_pair_id, relative_path, checksum, file_size, virtual_path,
                    is_mirrored, tracked_direct, tracked_via_folder,
                    last_integrity_check_at, created_at, updated_at
             FROM tracked_files {where_clause} ORDER BY id LIMIT {per_page} OFFSET {offset}"
        );
        let count_query = format!("SELECT COUNT(*) FROM tracked_files {where_clause}");

        let files = conn
            .prepare(&query)?
            .query_map(rusqlite::params_from_iter(params.iter()), |row| {
                Ok(TrackedFile {
                    id: row.get(0)?,
                    drive_pair_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    checksum: row.get(3)?,
                    file_size: row.get(4)?,
                    virtual_path: row.get(5)?,
                    is_mirrored: row.get::<_, i64>(6)? != 0,
                    tracked_direct: row.get::<_, i64>(7)? != 0,
                    tracked_via_folder: row.get::<_, i64>(8)? != 0,
                    last_integrity_check_at: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let total: i64 = conn.query_row(
            &count_query,
            rusqlite::params_from_iter(params.iter()),
            |r| r.get(0),
        )?;
        Ok((files, total))
    }

    pub fn update_tracked_file_checksum(
        &self,
        id: i64,
        checksum: &str,
        file_size: i64,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_files SET checksum=?1, file_size=?2, updated_at=datetime('now') WHERE id=?3",
            rusqlite::params![checksum, file_size, id],
        )?;
        Ok(())
    }

    pub fn update_tracked_file_mirror_status(
        &self,
        id: i64,
        is_mirrored: bool,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_files SET is_mirrored=?1, updated_at=datetime('now') WHERE id=?2",
            rusqlite::params![is_mirrored as i64, id],
        )?;
        Ok(())
    }

    pub fn update_tracked_file_last_integrity_check_at(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_files SET last_integrity_check_at=datetime('now'), updated_at=datetime('now') WHERE id=?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub fn update_tracked_file_virtual_path(
        &self,
        id: i64,
        virtual_path: Option<&str>,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_files SET virtual_path=?1, updated_at=datetime('now') WHERE id=?2",
            rusqlite::params![virtual_path, id],
        )?;
        Ok(())
    }

    pub fn update_tracked_file_sources(
        &self,
        id: i64,
        tracked_direct: bool,
        tracked_via_folder: bool,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_files
             SET tracked_direct=?1, tracked_via_folder=?2, updated_at=datetime('now')
             WHERE id=?3",
            rusqlite::params![tracked_direct as i64, tracked_via_folder as i64, id],
        )?;
        Ok(())
    }

    pub fn recompute_folder_provenance_for_drive(&self, drive_pair_id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        // Direct tracking wins over folder provenance. Keep tracked_via_folder only for rows
        // that are currently not directly tracked.
        conn.execute(
            "UPDATE tracked_files
             SET tracked_via_folder=0, updated_at=datetime('now')
             WHERE drive_pair_id=?1",
            rusqlite::params![drive_pair_id],
        )?;
        conn.execute(
            "UPDATE tracked_files
             SET tracked_via_folder=1, updated_at=datetime('now')
             WHERE drive_pair_id=?1
               AND tracked_direct=0
               AND EXISTS (
                    SELECT 1
                    FROM tracked_folders
                    WHERE tracked_folders.drive_pair_id = tracked_files.drive_pair_id
                      AND (
                            tracked_files.relative_path = rtrim(tracked_folders.folder_path, '/')
                            OR tracked_files.relative_path LIKE rtrim(tracked_folders.folder_path, '/') || '/%'
                      )
               )",
            rusqlite::params![drive_pair_id],
        )?;
        conn.execute(
            "UPDATE tracked_files
             SET tracked_direct=1, updated_at=datetime('now')
             WHERE drive_pair_id=?1
               AND tracked_direct=0
               AND tracked_via_folder=0",
            rusqlite::params![drive_pair_id],
        )?;
        Ok(())
    }

    pub fn delete_tracked_file(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "DELETE FROM sync_queue WHERE tracked_file_id=?1",
            rusqlite::params![id],
        )?;
        conn.execute(
            "DELETE FROM tracked_files WHERE id=?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub fn count_tracked_files(&self, drive_pair_id: Option<i64>) -> anyhow::Result<i64> {
        let conn = self.conn()?;
        let count = if let Some(id) = drive_pair_id {
            conn.query_row(
                "SELECT COUNT(*) FROM tracked_files WHERE drive_pair_id=?1",
                rusqlite::params![id],
                |row| row.get(0),
            )?
        } else {
            conn.query_row("SELECT COUNT(*) FROM tracked_files", [], |row| row.get(0))?
        };
        Ok(count)
    }

    // ─── Integrity Runs ──────────────────────────────────────────────────────────

    pub fn create_integrity_run(
        &self,
        scope_drive_pair_id: Option<i64>,
        recover: bool,
        trigger: &str,
        total_files: i64,
    ) -> anyhow::Result<IntegrityRun> {
        let id = {
            let conn = self.conn()?;
            conn.execute(
                "INSERT INTO integrity_runs (
                    scope_drive_pair_id, recover, trigger, status, total_files
                 ) VALUES (?1, ?2, ?3, 'running', ?4)",
                rusqlite::params![scope_drive_pair_id, recover as i64, trigger, total_files],
            )?;
            conn.last_insert_rowid()
        };
        self.get_integrity_run(id)
    }

    pub fn get_integrity_run(&self, id: i64) -> anyhow::Result<IntegrityRun> {
        let conn = self.conn()?;
        let run = conn.query_row(
            "SELECT id, scope_drive_pair_id, recover, trigger, status,
                    total_files, processed_files, attention_files, recovered_files, active_workers,
                    stop_requested, started_at, ended_at, error_message
             FROM integrity_runs
             WHERE id=?1",
            rusqlite::params![id],
            |row| {
                Ok(IntegrityRun {
                    id: row.get(0)?,
                    scope_drive_pair_id: row.get(1)?,
                    recover: row.get::<_, i64>(2)? != 0,
                    trigger: row.get(3)?,
                    status: row.get(4)?,
                    total_files: row.get(5)?,
                    processed_files: row.get(6)?,
                    attention_files: row.get(7)?,
                    recovered_files: row.get(8)?,
                    active_workers: row.get(9)?,
                    stop_requested: row.get::<_, i64>(10)? != 0,
                    started_at: row.get(11)?,
                    ended_at: row.get(12)?,
                    error_message: row.get(13)?,
                })
            },
        )?;
        Ok(run)
    }

    pub fn get_active_integrity_run(&self) -> anyhow::Result<Option<IntegrityRun>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, scope_drive_pair_id, recover, trigger, status,
                    total_files, processed_files, attention_files, recovered_files, active_workers,
                    stop_requested, started_at, ended_at, error_message
             FROM integrity_runs
             WHERE status IN ('running', 'stopping')
             ORDER BY started_at DESC, id DESC
             LIMIT 1",
        )?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(IntegrityRun {
                id: row.get(0)?,
                scope_drive_pair_id: row.get(1)?,
                recover: row.get::<_, i64>(2)? != 0,
                trigger: row.get(3)?,
                status: row.get(4)?,
                total_files: row.get(5)?,
                processed_files: row.get(6)?,
                attention_files: row.get(7)?,
                recovered_files: row.get(8)?,
                active_workers: row.get(9)?,
                stop_requested: row.get::<_, i64>(10)? != 0,
                started_at: row.get(11)?,
                ended_at: row.get(12)?,
                error_message: row.get(13)?,
            }));
        }
        Ok(None)
    }

    pub fn get_latest_integrity_run(&self) -> anyhow::Result<Option<IntegrityRun>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, scope_drive_pair_id, recover, trigger, status,
                    total_files, processed_files, attention_files, recovered_files, active_workers,
                    stop_requested, started_at, ended_at, error_message
             FROM integrity_runs
             ORDER BY started_at DESC, id DESC
             LIMIT 1",
        )?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(IntegrityRun {
                id: row.get(0)?,
                scope_drive_pair_id: row.get(1)?,
                recover: row.get::<_, i64>(2)? != 0,
                trigger: row.get(3)?,
                status: row.get(4)?,
                total_files: row.get(5)?,
                processed_files: row.get(6)?,
                attention_files: row.get(7)?,
                recovered_files: row.get(8)?,
                active_workers: row.get(9)?,
                stop_requested: row.get::<_, i64>(10)? != 0,
                started_at: row.get(11)?,
                ended_at: row.get(12)?,
                error_message: row.get(13)?,
            }));
        }
        Ok(None)
    }

    pub fn set_integrity_run_active_workers(&self, run_id: i64, count: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE integrity_runs SET active_workers=?1 WHERE id=?2",
            rusqlite::params![count, run_id],
        )?;
        Ok(())
    }

    pub fn request_integrity_run_stop(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE integrity_runs
             SET stop_requested=1,
                 status=CASE WHEN status='running' THEN 'stopping' ELSE status END
             WHERE id=?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub fn finish_integrity_run(
        &self,
        id: i64,
        status: &str,
        error_message: Option<&str>,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE integrity_runs
             SET status=?1, ended_at=datetime('now'), error_message=?2, active_workers=0
             WHERE id=?3",
            rusqlite::params![status, error_message, id],
        )?;
        Ok(())
    }

    /// Mark any integrity runs that are still in `running` or `stopping` state as `failed`.
    /// Called on service startup to clean up stale runs left by a previous crash or restart.
    pub fn cleanup_stale_integrity_runs(&self) -> anyhow::Result<usize> {
        let conn = self.conn()?;
        let count = conn.execute(
            "UPDATE integrity_runs
             SET status='failed', ended_at=datetime('now'), active_workers=0,
                 error_message='Interrupted by service restart'
             WHERE status IN ('running', 'stopping')",
            [],
        )?;
        Ok(count)
    }

    /// Reset stale tracked-folder operation flags left active by a prior crash/restart.
    pub fn reset_stale_folder_flags(&self) -> anyhow::Result<usize> {
        let conn = self.conn()?;
        let count = conn.execute(
            "UPDATE tracked_folders
             SET scanning = 0,
                 mirroring = 0,
                 deleting = 0
             WHERE scanning = 1 OR mirroring = 1 OR deleting = 1",
            [],
        )?;
        Ok(count)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_integrity_run_result(
        &self,
        run_id: i64,
        file_id: i64,
        drive_pair_id: i64,
        relative_path: &str,
        status: &str,
        recovered: bool,
        needs_attention: bool,
    ) -> anyhow::Result<IntegrityRunResult> {
        let id = {
            let conn = self.conn()?;
            conn.execute(
                "INSERT INTO integrity_run_results (
                    run_id, file_id, drive_pair_id, relative_path, status,
                    recovered, needs_attention
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    run_id,
                    file_id,
                    drive_pair_id,
                    relative_path,
                    status,
                    recovered as i64,
                    needs_attention as i64
                ],
            )?;
            conn.last_insert_rowid()
        };

        let conn = self.conn()?;
        let result = conn.query_row(
            "SELECT id, run_id, file_id, drive_pair_id, relative_path, status,
                    recovered, needs_attention, checked_at
             FROM integrity_run_results
             WHERE id=?1",
            rusqlite::params![id],
            |row| {
                Ok(IntegrityRunResult {
                    id: row.get(0)?,
                    run_id: row.get(1)?,
                    file_id: row.get(2)?,
                    drive_pair_id: row.get(3)?,
                    relative_path: row.get(4)?,
                    status: row.get(5)?,
                    recovered: row.get::<_, i64>(6)? != 0,
                    needs_attention: row.get::<_, i64>(7)? != 0,
                    checked_at: row.get(8)?,
                })
            },
        )?;
        Ok(result)
    }

    pub fn increment_integrity_run_progress(
        &self,
        run_id: i64,
        attention_delta: i64,
        recovered_delta: i64,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE integrity_runs
             SET processed_files=processed_files + 1,
                 attention_files=attention_files + ?1,
                 recovered_files=recovered_files + ?2
             WHERE id=?3",
            rusqlite::params![attention_delta, recovered_delta, run_id],
        )?;
        Ok(())
    }

    pub fn list_integrity_run_results(
        &self,
        run_id: i64,
        issues_only: bool,
        page: i64,
        per_page: i64,
    ) -> anyhow::Result<(Vec<IntegrityRunResult>, i64)> {
        let conn = self.conn()?;
        let page = page.max(1);
        let per_page = per_page.clamp(1, 200);
        let offset = (page - 1) * per_page;

        let where_clause = if issues_only {
            "WHERE run_id=?1 AND needs_attention=1"
        } else {
            "WHERE run_id=?1"
        };

        let query = format!(
            "SELECT id, run_id, file_id, drive_pair_id, relative_path, status,
                    recovered, needs_attention, checked_at
             FROM integrity_run_results
             {where_clause}
             ORDER BY id
             LIMIT ?2 OFFSET ?3"
        );
        let count_query = format!("SELECT COUNT(*) FROM integrity_run_results {where_clause}");

        let results = conn
            .prepare(&query)?
            .query_map(rusqlite::params![run_id, per_page, offset], |row| {
                Ok(IntegrityRunResult {
                    id: row.get(0)?,
                    run_id: row.get(1)?,
                    file_id: row.get(2)?,
                    drive_pair_id: row.get(3)?,
                    relative_path: row.get(4)?,
                    status: row.get(5)?,
                    recovered: row.get::<_, i64>(6)? != 0,
                    needs_attention: row.get::<_, i64>(7)? != 0,
                    checked_at: row.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let total = conn.query_row(&count_query, rusqlite::params![run_id], |row| row.get(0))?;
        Ok((results, total))
    }

    // ─── Tracked Folders ─────────────────────────────────────────────────────────

    pub fn create_tracked_folder(
        &self,
        drive_pair_id: i64,
        folder_path: &str,
        virtual_path: Option<&str>,
    ) -> anyhow::Result<TrackedFolder> {
        self.create_tracked_folder_with_sidecars(drive_pair_id, folder_path, virtual_path, false)
    }

    pub fn create_tracked_folder_with_sidecars(
        &self,
        drive_pair_id: i64,
        folder_path: &str,
        virtual_path: Option<&str>,
        include_checksum_sidecars: bool,
    ) -> anyhow::Result<TrackedFolder> {
        let id = {
            let conn = self.conn()?;
            conn.execute(
                "INSERT INTO tracked_folders (
                    drive_pair_id, folder_path, virtual_path, include_checksum_sidecars
                 ) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    drive_pair_id,
                    folder_path,
                    virtual_path,
                    include_checksum_sidecars as i64
                ],
            )?;
            conn.last_insert_rowid()
        };
        self.get_tracked_folder(id)
    }

    pub fn get_tracked_folder(&self, id: i64) -> anyhow::Result<TrackedFolder> {
        let conn = self.conn()?;
        let folder = conn.query_row(
            "SELECT id, drive_pair_id, folder_path, virtual_path,
                    include_checksum_sidecars,
                    scanning, scan_scanned_files, scan_total_files,
                    mirroring, deleting, mirror_mirrored_files, mirror_total_files,
                    last_scanned_at, last_mirrored_at, created_at
             FROM tracked_folders WHERE id=?1",
            rusqlite::params![id],
            |row| {
                Ok(TrackedFolder {
                    id: row.get(0)?,
                    drive_pair_id: row.get(1)?,
                    folder_path: row.get(2)?,
                    virtual_path: row.get(3)?,
                    include_checksum_sidecars: row.get::<_, i64>(4)? != 0,
                    scanning: row.get::<_, i64>(5)? != 0,
                    scan_scanned_files: row.get(6)?,
                    scan_total_files: row.get(7)?,
                    mirroring: row.get::<_, i64>(8)? != 0,
                    deleting: row.get::<_, i64>(9)? != 0,
                    mirror_mirrored_files: row.get(10)?,
                    mirror_total_files: row.get(11)?,
                    last_scanned_at: row.get(12)?,
                    last_mirrored_at: row.get(13)?,
                    created_at: row.get(14)?,
                })
            },
        )?;
        Ok(folder)
    }

    pub fn list_tracked_folders(&self) -> anyhow::Result<Vec<TrackedFolder>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, drive_pair_id, folder_path, virtual_path,
                    include_checksum_sidecars,
                    scanning, scan_scanned_files, scan_total_files,
                    mirroring, deleting, mirror_mirrored_files, mirror_total_files,
                    last_scanned_at, last_mirrored_at, created_at
             FROM tracked_folders ORDER BY id",
        )?;
        let folders = stmt
            .query_map([], |row| {
                Ok(TrackedFolder {
                    id: row.get(0)?,
                    drive_pair_id: row.get(1)?,
                    folder_path: row.get(2)?,
                    virtual_path: row.get(3)?,
                    include_checksum_sidecars: row.get::<_, i64>(4)? != 0,
                    scanning: row.get::<_, i64>(5)? != 0,
                    scan_scanned_files: row.get(6)?,
                    scan_total_files: row.get(7)?,
                    mirroring: row.get::<_, i64>(8)? != 0,
                    deleting: row.get::<_, i64>(9)? != 0,
                    mirror_mirrored_files: row.get(10)?,
                    mirror_total_files: row.get(11)?,
                    last_scanned_at: row.get(12)?,
                    last_mirrored_at: row.get(13)?,
                    created_at: row.get(14)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(folders)
    }

    pub fn start_folder_scan(&self, id: i64, total_files: i64) -> anyhow::Result<TrackedFolder> {
        let updated = {
            let conn = self.conn()?;
            conn.execute(
                "UPDATE tracked_folders
                 SET scanning = 1,
                     scan_scanned_files = 0,
                     scan_total_files = ?1
                 WHERE id = ?2 AND scanning = 0 AND mirroring = 0 AND deleting = 0",
                rusqlite::params![total_files.max(0), id],
            )?
        };

        if updated == 0 {
            anyhow::bail!("Folder scan already active");
        }

        self.get_tracked_folder(id)
    }

    pub fn update_scan_progress(&self, id: i64, scanned_files: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_folders
             SET scan_scanned_files = ?1
             WHERE id = ?2",
            rusqlite::params![scanned_files.max(0), id],
        )?;
        Ok(())
    }

    pub fn finish_folder_scan(&self, id: i64) -> anyhow::Result<TrackedFolder> {
        {
            let conn = self.conn()?;
            conn.execute(
                "UPDATE tracked_folders SET scanning = 0 WHERE id = ?1",
                rusqlite::params![id],
            )?;
        }
        self.get_tracked_folder(id)
    }

    pub fn start_folder_mirror(&self, id: i64, total_files: i64) -> anyhow::Result<TrackedFolder> {
        let updated = {
            let conn = self.conn()?;
            conn.execute(
                "UPDATE tracked_folders
                 SET mirroring = 1,
                     mirror_mirrored_files = 0,
                     mirror_total_files = ?1
                 WHERE id = ?2 AND mirroring = 0 AND scanning = 0 AND deleting = 0",
                rusqlite::params![total_files.max(0), id],
            )?
        };

        if updated == 0 {
            anyhow::bail!("Folder mirror already active");
        }

        self.get_tracked_folder(id)
    }

    pub fn start_folder_delete(&self, id: i64) -> anyhow::Result<TrackedFolder> {
        let updated = {
            let conn = self.conn()?;
            conn.execute(
                "UPDATE tracked_folders
                 SET deleting = 1
                 WHERE id = ?1 AND scanning = 0 AND mirroring = 0 AND deleting = 0",
                rusqlite::params![id],
            )?
        };

        if updated == 0 {
            anyhow::bail!("Folder operation already active");
        }

        self.get_tracked_folder(id)
    }

    pub fn clear_folder_delete(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_folders SET deleting = 0 WHERE id = ?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub fn update_mirror_progress(&self, id: i64, mirrored_files: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_folders
             SET mirror_mirrored_files = ?1
             WHERE id = ?2",
            rusqlite::params![mirrored_files.max(0), id],
        )?;
        Ok(())
    }

    pub fn finish_folder_mirror(&self, id: i64) -> anyhow::Result<TrackedFolder> {
        {
            let conn = self.conn()?;
            conn.execute(
                "UPDATE tracked_folders
                 SET mirroring = 0,
                     last_mirrored_at = datetime('now')
                 WHERE id = ?1",
                rusqlite::params![id],
            )?;
        }
        self.get_tracked_folder(id)
    }

    pub fn mark_tracked_folder_scanned(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tracked_folders
             SET last_scanned_at = datetime('now'),
                 scan_scanned_files = scan_total_files
             WHERE id = ?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub fn list_tracked_files_under_folder(
        &self,
        drive_pair_id: i64,
        folder_path: &str,
    ) -> anyhow::Result<Vec<TrackedFile>> {
        let conn = self.conn()?;
        let stripped = folder_path.trim_end_matches('/');
        let escaped = stripped
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let mut stmt = conn.prepare(
            "SELECT id, drive_pair_id, relative_path, checksum, file_size, virtual_path,
                    is_mirrored, tracked_direct, tracked_via_folder,
                    last_integrity_check_at, created_at, updated_at
             FROM tracked_files
             WHERE drive_pair_id = ?1
               AND (
                    relative_path = ?2
                    OR relative_path LIKE ?3 || '/%' ESCAPE '\\'
               )
             ORDER BY id",
        )?;
        let files = stmt
            .query_map(rusqlite::params![drive_pair_id, stripped, escaped], |row| {
                Ok(TrackedFile {
                    id: row.get(0)?,
                    drive_pair_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    checksum: row.get(3)?,
                    file_size: row.get(4)?,
                    virtual_path: row.get(5)?,
                    is_mirrored: row.get::<_, i64>(6)? != 0,
                    tracked_direct: row.get::<_, i64>(7)? != 0,
                    tracked_via_folder: row.get::<_, i64>(8)? != 0,
                    last_integrity_check_at: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(files)
    }

    pub fn list_folder_origin_descendant_files(
        &self,
        drive_pair_id: i64,
        folder_path: &str,
        excluding_folder_id: i64,
    ) -> anyhow::Result<Vec<TrackedFile>> {
        let conn = self.conn()?;
        let stripped = folder_path.trim_end_matches('/');
        let escaped = stripped
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let mut stmt = conn.prepare(
            "SELECT id, drive_pair_id, relative_path, checksum, file_size, virtual_path,
                    is_mirrored, tracked_direct, tracked_via_folder,
                    last_integrity_check_at, created_at, updated_at
             FROM tracked_files
             WHERE drive_pair_id = ?1
               AND tracked_direct = 0
               AND tracked_via_folder = 1
               AND (
                    relative_path = ?2
                    OR relative_path LIKE ?3 || '/%' ESCAPE '\\'
               )
               AND NOT EXISTS (
                    SELECT 1 FROM tracked_folders other
                    WHERE other.drive_pair_id = ?1
                      AND other.id != ?4
                      AND (
                           tracked_files.relative_path = rtrim(other.folder_path, '/')
                      OR tracked_files.relative_path LIKE replace(replace(replace(rtrim(other.folder_path, '/'), '\\', '\\\\'), '%', '\\%'), '_', '\\_') || '/%' ESCAPE '\\'
                      )
               )
             ORDER BY id",
        )?;
        let files = stmt
            .query_map(
                rusqlite::params![drive_pair_id, stripped, escaped, excluding_folder_id],
                |row| {
                    Ok(TrackedFile {
                        id: row.get(0)?,
                        drive_pair_id: row.get(1)?,
                        relative_path: row.get(2)?,
                        checksum: row.get(3)?,
                        file_size: row.get(4)?,
                        virtual_path: row.get(5)?,
                        is_mirrored: row.get::<_, i64>(6)? != 0,
                        tracked_direct: row.get::<_, i64>(7)? != 0,
                        tracked_via_folder: row.get::<_, i64>(8)? != 0,
                        last_integrity_check_at: row.get(9)?,
                        created_at: row.get(10)?,
                        updated_at: row.get(11)?,
                    })
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(files)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn list_tracking_items(
        &self,
        drive_pair_id: Option<i64>,
        query: Option<&str>,
        virtual_prefix: Option<&str>,
        has_virtual_path: Option<bool>,
        item_kind: Option<&str>,
        source: Option<&str>,
        page: i64,
        per_page: i64,
    ) -> anyhow::Result<(Vec<TrackingItem>, i64)> {
        use rusqlite::types::Value;

        let conn = self.conn()?;
        let page = page.max(1);
        let per_page = per_page.clamp(1, 200);
        let offset = (page - 1) * per_page;

        let item_kind = item_kind.unwrap_or("all");
        let source = source.unwrap_or("all");

        let include_files = item_kind != "folder";
        let include_folders = item_kind != "file" && matches!(source, "all" | "folder");

        if !include_files && !include_folders {
            return Ok((Vec::new(), 0));
        }

        let mut params: Vec<Value> = Vec::new();
        let mut branches = Vec::new();

        if include_files {
            let effective_virtual_expr = "COALESCE(
                tf.virtual_path,
                (
                    SELECT CASE
                        WHEN tf.relative_path = rtrim(f.folder_path, '/') THEN f.virtual_path
                        ELSE f.virtual_path || '/' || substr(
                            tf.relative_path,
                            length(rtrim(f.folder_path, '/')) + 2
                        )
                    END
                    FROM tracked_folders f
                    WHERE f.drive_pair_id = tf.drive_pair_id
                      AND f.virtual_path IS NOT NULL
                      AND (
                            tf.relative_path = rtrim(f.folder_path, '/')
                            OR tf.relative_path LIKE rtrim(f.folder_path, '/') || '/%'
                      )
                    ORDER BY length(rtrim(f.folder_path, '/')) DESC
                    LIMIT 1
                )
            )";
            let mut conditions = Vec::new();
            if let Some(id) = drive_pair_id {
                conditions.push(format!("tf.drive_pair_id = ?{}", params.len() + 1));
                params.push(Value::Integer(id));
            }
            if let Some(raw_q) = query.map(str::trim).filter(|q| !q.is_empty()) {
                conditions.push(format!(
                    "(tf.relative_path LIKE ?{0} OR COALESCE({1}, '') LIKE ?{0})",
                    params.len() + 1,
                    effective_virtual_expr
                ));
                params.push(Value::Text(format!("%{raw_q}%")));
            }
            if let Some(prefix) = virtual_prefix.map(str::trim).filter(|p| !p.is_empty()) {
                conditions.push(format!(
                    "{effective_virtual_expr} LIKE ?{} || '%'",
                    params.len() + 1
                ));
                params.push(Value::Text(prefix.to_string()));
            }
            if let Some(has_path) = has_virtual_path {
                conditions.push(if has_path {
                    format!("{effective_virtual_expr} IS NOT NULL")
                } else {
                    format!("{effective_virtual_expr} IS NULL")
                });
            }
            match source {
                "direct" => conditions.push("tf.tracked_direct = 1".to_string()),
                "folder" => conditions
                    .push("tf.tracked_direct = 0 AND tf.tracked_via_folder = 1".to_string()),
                _ => {}
            }

            let where_clause = if conditions.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", conditions.join(" AND "))
            };

            branches.push(format!(
                "SELECT
                    'file' AS kind,
                    tf.id,
                    tf.drive_pair_id,
                    tf.relative_path AS path,
                    {effective_virtual_expr} AS virtual_path,
                    tf.is_mirrored,
                    tf.tracked_direct,
                    tf.tracked_via_folder,
                    CASE
                        WHEN tf.tracked_via_folder = 1 THEN 'folder'
                        ELSE 'direct'
                    END AS source,
                    NULL AS folder_status,
                    NULL AS folder_total_files,
                    NULL AS folder_mirrored_files,
                    tf.created_at,
                    tf.updated_at
                 FROM tracked_files tf {where_clause}"
            ));
        }

        if include_folders {
            let mut conditions = Vec::new();
            if let Some(id) = drive_pair_id {
                conditions.push(format!("tfolder.drive_pair_id = ?{}", params.len() + 1));
                params.push(Value::Integer(id));
            }
            if let Some(raw_q) = query.map(str::trim).filter(|q| !q.is_empty()) {
                conditions.push(format!(
                    "(tfolder.folder_path LIKE ?{0} OR COALESCE(tfolder.virtual_path, '') LIKE ?{0})",
                    params.len() + 1
                ));
                params.push(Value::Text(format!("%{raw_q}%")));
            }
            if let Some(prefix) = virtual_prefix.map(str::trim).filter(|p| !p.is_empty()) {
                conditions.push(format!(
                    "tfolder.virtual_path LIKE ?{} || '%'",
                    params.len() + 1
                ));
                params.push(Value::Text(prefix.to_string()));
            }
            if let Some(has_path) = has_virtual_path {
                conditions.push(if has_path {
                    "tfolder.virtual_path IS NOT NULL".to_string()
                } else {
                    "tfolder.virtual_path IS NULL".to_string()
                });
            }

            let where_clause = if conditions.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", conditions.join(" AND "))
            };

            branches.push(format!(
                "SELECT
                    'folder' AS kind,
                    tfolder.id,
                    tfolder.drive_pair_id,
                    tfolder.folder_path AS path,
                    tfolder.virtual_path,
                    NULL AS is_mirrored,
                    NULL AS tracked_direct,
                    NULL AS tracked_via_folder,
                    'folder' AS source,
                    CASE
                        WHEN COALESCE(stats.total_files, 0) = 0 AND tfolder.last_scanned_at IS NULL THEN 'not_scanned'
                        WHEN COALESCE(stats.total_files, 0) = 0 THEN 'empty'
                        WHEN COALESCE(stats.mirrored_files, 0) = COALESCE(stats.total_files, 0) THEN 'mirrored'
                        WHEN COALESCE(stats.mirrored_files, 0) = 0 THEN 'tracked'
                        ELSE 'partial'
                    END AS folder_status,
                    COALESCE(stats.total_files, 0) AS folder_total_files,
                    COALESCE(stats.mirrored_files, 0) AS folder_mirrored_files,
                    tfolder.created_at,
                    tfolder.created_at AS updated_at
                 FROM tracked_folders tfolder
                 LEFT JOIN (
                    SELECT
                        f.id AS folder_id,
                        COUNT(t.id) AS total_files,
                        COALESCE(SUM(CASE WHEN t.is_mirrored = 1 THEN 1 ELSE 0 END), 0) AS mirrored_files
                    FROM tracked_folders f
                    LEFT JOIN tracked_files t
                      ON t.drive_pair_id = f.drive_pair_id
                     AND (
                            t.relative_path = rtrim(f.folder_path, '/')
                            OR t.relative_path LIKE rtrim(f.folder_path, '/') || '/%'
                         )
                    GROUP BY f.id
                 ) stats ON stats.folder_id = tfolder.id
                 {where_clause}"
            ));
        }

        let union = branches.join(" UNION ALL ");
        let query_sql = format!(
            "SELECT kind, id, drive_pair_id, path, virtual_path, is_mirrored,
                    tracked_direct, tracked_via_folder, source,
                    folder_status, folder_total_files, folder_mirrored_files,
                    created_at, updated_at
             FROM ({union})
             ORDER BY kind, id
             LIMIT {per_page} OFFSET {offset}"
        );
        let count_sql = format!("SELECT COUNT(*) FROM ({union})");

        let items = conn
            .prepare(&query_sql)?
            .query_map(rusqlite::params_from_iter(params.iter()), |row| {
                let kind_text: String = row.get(0)?;
                let source_text: String = row.get(8)?;

                let kind = match kind_text.as_str() {
                    "folder" => TrackingItemKind::Folder,
                    _ => TrackingItemKind::File,
                };
                let source = match source_text.as_str() {
                    "folder" => TrackingSource::Folder,
                    _ => TrackingSource::Direct,
                };
                let folder_status =
                    row.get::<_, Option<String>>(9)?
                        .map(|status| match status.as_str() {
                            "not_scanned" => TrackingFolderStatus::NotScanned,
                            "empty" => TrackingFolderStatus::Empty,
                            "mirrored" => TrackingFolderStatus::Mirrored,
                            "partial" => TrackingFolderStatus::Partial,
                            _ => TrackingFolderStatus::Tracked,
                        });

                Ok(TrackingItem {
                    kind,
                    id: row.get(1)?,
                    drive_pair_id: row.get(2)?,
                    path: row.get(3)?,
                    virtual_path: row.get(4)?,
                    is_mirrored: row.get::<_, Option<i64>>(5)?.map(|value| value != 0),
                    tracked_direct: row.get::<_, Option<i64>>(6)?.map(|value| value != 0),
                    tracked_via_folder: row.get::<_, Option<i64>>(7)?.map(|value| value != 0),
                    source,
                    folder_status,
                    folder_total_files: row.get(10)?,
                    folder_mirrored_files: row.get(11)?,
                    created_at: row.get(12)?,
                    updated_at: row.get(13)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let total: i64 = conn.query_row(
            &count_sql,
            rusqlite::params_from_iter(params.iter()),
            |row| row.get(0),
        )?;

        Ok((items, total))
    }

    pub fn list_virtual_path_tree_nodes(
        &self,
        parent: &str,
    ) -> anyhow::Result<Vec<VirtualPathTreeNode>> {
        let conn = self.conn()?;
        let parent = if parent.trim().is_empty() {
            "/".to_string()
        } else {
            let mut normalized = parent.trim().to_string();
            if !normalized.starts_with('/') {
                normalized = format!("/{normalized}");
            }
            if normalized.len() > 1 {
                normalized = normalized.trim_end_matches('/').to_string();
            }
            normalized
        };

        let search_prefix = if parent == "/" {
            "/".to_string()
        } else {
            format!("{parent}/")
        };
        let pattern = format!("{search_prefix}%");
        let segment_start = search_prefix.len() as i64 + 1;

        let mut stmt = conn.prepare(
            "WITH file_paths AS (
                SELECT COALESCE(
                    tf.virtual_path,
                    (
                        SELECT CASE
                            WHEN tf.relative_path = rtrim(f.folder_path, '/') THEN f.virtual_path
                            ELSE f.virtual_path || '/' || substr(
                                tf.relative_path,
                                length(rtrim(f.folder_path, '/')) + 2
                            )
                        END
                        FROM tracked_folders f
                        WHERE f.drive_pair_id = tf.drive_pair_id
                          AND f.virtual_path IS NOT NULL
                          AND (
                                tf.relative_path = rtrim(f.folder_path, '/')
                                OR tf.relative_path LIKE rtrim(f.folder_path, '/') || '/%'
                          )
                        ORDER BY length(rtrim(f.folder_path, '/')) DESC
                        LIMIT 1
                    )
                ) AS virtual_path
                FROM tracked_files tf
            ),
            paths AS (
                SELECT virtual_path
                FROM file_paths
                WHERE virtual_path IS NOT NULL
                  AND virtual_path LIKE ?1
                UNION ALL
                SELECT virtual_path
                FROM tracked_folders
                WHERE virtual_path IS NOT NULL
                  AND virtual_path LIKE ?1
            ),
            suffixes AS (
                SELECT substr(virtual_path, ?2) AS suffix
                FROM paths
                WHERE length(virtual_path) >= (?2 - 1)
            ),
            segments AS (
                SELECT
                    CASE
                        WHEN instr(suffix, '/') = 0 THEN suffix
                        ELSE substr(suffix, 1, instr(suffix, '/') - 1)
                    END AS name,
                    CASE WHEN instr(suffix, '/') > 0 THEN 1 ELSE 0 END AS has_children
                FROM suffixes
                WHERE suffix <> ''
            )
            SELECT
                name,
                CASE WHEN ?3 = '/' THEN '/' || name ELSE ?3 || '/' || name END AS path,
                COUNT(*) AS item_count,
                MAX(has_children) AS has_children
            FROM segments
            WHERE name <> ''
            GROUP BY name
            ORDER BY name",
        )?;

        let nodes = stmt
            .query_map(rusqlite::params![&pattern, segment_start, &parent], |row| {
                Ok(VirtualPathTreeNode {
                    name: row.get(0)?,
                    path: row.get(1)?,
                    item_count: row.get(2)?,
                    has_children: row.get::<_, i64>(3)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(nodes)
    }

    pub fn update_tracked_folder(
        &self,
        id: i64,
        virtual_path: Option<Option<&str>>,
    ) -> anyhow::Result<TrackedFolder> {
        {
            let conn = self.conn()?;
            if let Some(dvb) = virtual_path {
                conn.execute(
                    "UPDATE tracked_folders SET virtual_path=?1 WHERE id=?2",
                    rusqlite::params![dvb, id],
                )?;
            }
        }
        self.get_tracked_folder(id)
    }

    pub fn delete_tracked_folder(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "DELETE FROM tracked_folders WHERE id=?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    /// Atomically delete sync_queue rows and tracked_files rows for the given file IDs,
    /// then delete the tracked_folder row, all within a single transaction.
    /// Either all deletions succeed or none do.
    pub fn delete_folder_cascade_tx(&self, folder_id: i64, file_ids: &[i64]) -> anyhow::Result<()> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        for &file_id in file_ids {
            tx.execute(
                "DELETE FROM sync_queue WHERE tracked_file_id = ?1",
                rusqlite::params![file_id],
            )?;
            tx.execute(
                "DELETE FROM tracked_files WHERE id = ?1",
                rusqlite::params![file_id],
            )?;
        }
        tx.execute(
            "DELETE FROM tracked_folders WHERE id = ?1",
            rusqlite::params![folder_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    // ─── Sync Queue ───────────────────────────────────────────────────────────────

    pub fn create_sync_queue_item(
        &self,
        tracked_file_id: i64,
        action: &str,
    ) -> anyhow::Result<SyncQueueItem> {
        self.create_sync_queue_item_with_reason_and_error(tracked_file_id, action, None, None)
    }

    pub fn create_sync_queue_item_with_reason(
        &self,
        tracked_file_id: i64,
        action: &str,
        reason: Option<&str>,
    ) -> anyhow::Result<SyncQueueItem> {
        self.create_sync_queue_item_with_reason_and_error(tracked_file_id, action, reason, None)
    }

    pub fn create_sync_queue_item_with_reason_and_error(
        &self,
        tracked_file_id: i64,
        action: &str,
        reason: Option<&str>,
        error_message: Option<&str>,
    ) -> anyhow::Result<SyncQueueItem> {
        let id = {
            let conn = self.conn()?;
            conn.execute(
                "INSERT INTO sync_queue (tracked_file_id, action, reason, error_message)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![tracked_file_id, action, reason, error_message],
            )?;
            conn.last_insert_rowid()
        };
        self.get_sync_queue_item(id)
    }

    pub fn create_sync_queue_item_dedup(
        &self,
        tracked_file_id: i64,
        action: &str,
    ) -> anyhow::Result<Option<SyncQueueItem>> {
        self.create_sync_queue_item_dedup_with_reason_and_error_with_created(
            tracked_file_id,
            action,
            None,
            None,
        )
        .map(|(item, _created)| Some(item))
    }

    pub fn create_sync_queue_item_dedup_with_reason(
        &self,
        tracked_file_id: i64,
        action: &str,
        reason: Option<&str>,
    ) -> anyhow::Result<(SyncQueueItem, bool)> {
        self.create_sync_queue_item_dedup_with_reason_and_error_with_created(
            tracked_file_id,
            action,
            reason,
            None,
        )
    }

    pub fn create_sync_queue_item_dedup_with_created(
        &self,
        tracked_file_id: i64,
        action: &str,
    ) -> anyhow::Result<(SyncQueueItem, bool)> {
        self.create_sync_queue_item_dedup_with_reason_and_error_with_created(
            tracked_file_id,
            action,
            None,
            None,
        )
    }

    pub fn create_sync_queue_item_dedup_with_reason_and_error_with_created(
        &self,
        tracked_file_id: i64,
        action: &str,
        reason: Option<&str>,
        error_message: Option<&str>,
    ) -> anyhow::Result<(SyncQueueItem, bool)> {
        let conn = self.conn()?;
        let existing: Result<i64, _> = conn.query_row(
            "SELECT id FROM sync_queue
             WHERE tracked_file_id=?1
               AND action=?2
               AND status IN ('pending', 'in_progress')
               AND ((?3 IS NULL AND reason IS NULL) OR reason=?4)
             ORDER BY id LIMIT 1",
            rusqlite::params![tracked_file_id, action, reason, reason],
            |row| row.get(0),
        );
        match existing {
            Ok(id) => Ok((self.get_sync_queue_item(id)?, false)),
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                drop(conn);
                self.create_sync_queue_item_with_reason_and_error(
                    tracked_file_id,
                    action,
                    reason,
                    error_message,
                )
                .map(|item| (item, true))
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn has_pending_sync_queue_item_with_reason(
        &self,
        tracked_file_id: i64,
        action: &str,
        reason: &str,
    ) -> anyhow::Result<bool> {
        let conn = self.conn()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*)
             FROM sync_queue
             WHERE tracked_file_id=?1
               AND action=?2
               AND reason=?3
               AND status IN ('pending', 'in_progress')",
            rusqlite::params![tracked_file_id, action, reason],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn get_sync_queue_item(&self, id: i64) -> anyhow::Result<SyncQueueItem> {
        let conn = self.conn()?;
        let item = conn.query_row(
            "SELECT sq.id, sq.tracked_file_id, COALESCE(tf.relative_path, ''), sq.action,
                    sq.status, sq.error_message, sq.reason, sq.created_at, sq.completed_at
             FROM sync_queue sq
             LEFT JOIN tracked_files tf ON sq.tracked_file_id = tf.id
             WHERE sq.id=?1",
            rusqlite::params![id],
            |row| {
                Ok(SyncQueueItem {
                    id: row.get(0)?,
                    tracked_file_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    action: row.get(3)?,
                    status: row.get(4)?,
                    error_message: row.get(5)?,
                    reason: row.get(6)?,
                    created_at: row.get(7)?,
                    completed_at: row.get(8)?,
                })
            },
        )?;
        Ok(item)
    }

    /// Fetch up to `limit` pending sync queue items paired with the
    /// `drive_pair_id` of their tracked file, ordered fairly across drive
    /// pairs (round-robin) while preserving per-pair queue order.
    ///
    /// Used by `sync_queue::process_all_pending` to group work by physical
    /// drive pair so items on different drive pairs can be processed
    /// concurrently while items on the same drive pair stay sequential. A
    /// plain `ORDER BY sq.id LIMIT ?1` would let one drive pair with a deep
    /// backlog monopolize the whole page, starving every other pair until
    /// it's drained. Instead, rank each pair's own items by id and take the
    /// lowest ranks first across all pairs, so every pending pair gets a
    /// share of each fetched batch. Orphaned queue items (tracked file no
    /// longer exists) are grouped under drive_pair_id `0` so they don't get
    /// lost from the fetch.
    pub fn list_pending_sync_queue_with_drive_pair(
        &self,
        limit: i64,
    ) -> anyhow::Result<Vec<(i64, SyncQueueItem)>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "WITH ranked AS (
                 SELECT sq.id, sq.tracked_file_id, COALESCE(tf.relative_path, '') AS relative_path,
                        sq.action, sq.status, sq.error_message, sq.reason, sq.created_at,
                        sq.completed_at, COALESCE(tf.drive_pair_id, 0) AS drive_pair_id,
                        ROW_NUMBER() OVER (
                            PARTITION BY COALESCE(tf.drive_pair_id, 0)
                            ORDER BY sq.id
                        ) AS pair_rank
                 FROM sync_queue sq
                 LEFT JOIN tracked_files tf ON sq.tracked_file_id = tf.id
                 WHERE sq.status = 'pending'
             )
             SELECT id, tracked_file_id, relative_path, action, status, error_message,
                    reason, created_at, completed_at, drive_pair_id
             FROM ranked
             ORDER BY pair_rank, id
             LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(rusqlite::params![limit], |row| {
                let drive_pair_id: i64 = row.get(9)?;
                Ok((
                    drive_pair_id,
                    SyncQueueItem {
                        id: row.get(0)?,
                        tracked_file_id: row.get(1)?,
                        relative_path: row.get(2)?,
                        action: row.get(3)?,
                        status: row.get(4)?,
                        error_message: row.get(5)?,
                        reason: row.get(6)?,
                        created_at: row.get(7)?,
                        completed_at: row.get(8)?,
                    },
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_sync_queue(
        &self,
        status: Option<&str>,
        page: i64,
        per_page: i64,
    ) -> anyhow::Result<(Vec<SyncQueueItem>, i64)> {
        let conn = self.conn()?;
        let page = page.max(1);
        let per_page = per_page.clamp(1, 200);
        let offset = (page - 1) * per_page;
        let (where_clause, params_status) = if let Some(s) = status {
            (format!("WHERE sq.status='{}'", s.replace('\'', "''")), true)
        } else {
            (String::new(), false)
        };
        let query = format!(
            "SELECT sq.id, sq.tracked_file_id, COALESCE(tf.relative_path, ''), sq.action,
                    sq.status, sq.error_message, sq.reason, sq.created_at, sq.completed_at
             FROM sync_queue sq
             LEFT JOIN tracked_files tf ON sq.tracked_file_id = tf.id
             {where_clause}
             ORDER BY sq.id LIMIT {per_page} OFFSET {offset}"
        );
        let count_query = format!("SELECT COUNT(*) FROM sync_queue sq {where_clause}");

        let items = conn
            .prepare(&query)?
            .query_map([], |row| {
                Ok(SyncQueueItem {
                    id: row.get(0)?,
                    tracked_file_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    action: row.get(3)?,
                    status: row.get(4)?,
                    error_message: row.get(5)?,
                    reason: row.get(6)?,
                    created_at: row.get(7)?,
                    completed_at: row.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let _ = params_status; // suppress unused warning

        let total: i64 = conn.query_row(&count_query, [], |r| r.get(0))?;
        Ok((items, total))
    }

    pub fn clear_completed_sync_queue(&self) -> anyhow::Result<u64> {
        let conn = self.conn()?;
        let deleted = conn.execute("DELETE FROM sync_queue WHERE status='completed'", [])?;
        Ok(deleted as u64)
    }

    pub fn requeue_in_progress_sync_queue(&self) -> anyhow::Result<u64> {
        let conn = self.conn()?;
        let affected = conn.execute(
            "UPDATE sync_queue
             SET status='pending',
                 error_message=NULL,
                 completed_at=NULL
             WHERE status='in_progress'",
            [],
        )?;
        Ok(affected as u64)
    }

    pub fn update_sync_queue_status(
        &self,
        id: i64,
        status: &str,
        error_message: Option<&str>,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        let completed_at = if status == "completed" || status == "failed" {
            "datetime('now')"
        } else {
            "NULL"
        };
        conn.execute(
            &format!(
                "UPDATE sync_queue SET status=?1, error_message=?2, completed_at={completed_at} WHERE id=?3"
            ),
            rusqlite::params![status, error_message, id],
        )?;
        Ok(())
    }

    pub fn complete_pending_mirror_queue_for_file(
        &self,
        tracked_file_id: i64,
    ) -> anyhow::Result<u64> {
        let conn = self.conn()?;
        let affected = conn.execute(
            "UPDATE sync_queue
             SET status='completed',
                 error_message=NULL,
                 completed_at=datetime('now')
             WHERE tracked_file_id=?1
               AND action IN ('mirror', 'adopt_mirror')
               AND status IN ('pending', 'in_progress')",
            rusqlite::params![tracked_file_id],
        )?;
        Ok(affected as u64)
    }

    pub fn start_pending_mirror_queue_for_file(&self, tracked_file_id: i64) -> anyhow::Result<u64> {
        let conn = self.conn()?;
        let affected = conn.execute(
            "UPDATE sync_queue
             SET status='in_progress',
                 error_message=NULL,
                 completed_at=NULL
             WHERE tracked_file_id=?1
               AND action IN ('mirror', 'adopt_mirror')
               AND status='pending'",
            rusqlite::params![tracked_file_id],
        )?;
        Ok(affected as u64)
    }

    pub fn fail_pending_mirror_queue_for_file(
        &self,
        tracked_file_id: i64,
        error_message: &str,
    ) -> anyhow::Result<u64> {
        let conn = self.conn()?;
        let affected = conn.execute(
            "UPDATE sync_queue
             SET status='failed',
                 error_message=?2,
                 completed_at=datetime('now')
             WHERE tracked_file_id=?1
               AND action IN ('mirror', 'adopt_mirror')
               AND status IN ('pending', 'in_progress')",
            rusqlite::params![tracked_file_id, error_message],
        )?;
        Ok(affected as u64)
    }

    pub fn fail_pending_sync_queue_for_drive_pair(
        &self,
        drive_pair_id: i64,
        error_message: &str,
    ) -> anyhow::Result<u64> {
        let conn = self.conn()?;
        let affected = conn.execute(
            "UPDATE sync_queue
             SET status='failed', error_message=?1, completed_at=datetime('now')
             WHERE status IN ('pending', 'in_progress')
               AND tracked_file_id IN (
                   SELECT id FROM tracked_files WHERE drive_pair_id=?2
               )",
            rusqlite::params![error_message, drive_pair_id],
        )?;
        Ok(affected as u64)
    }

    pub fn count_sync_queue_items_for_drive_pair_action(
        &self,
        drive_pair_id: i64,
        action: &str,
        statuses: &[&str],
    ) -> anyhow::Result<i64> {
        let conn = self.conn()?;
        let mut sql = format!(
            "SELECT COUNT(*) FROM sync_queue
             WHERE action='{}'
               AND tracked_file_id IN (
                   SELECT id FROM tracked_files WHERE drive_pair_id={}
               )",
            action.replace('\'', "''"),
            drive_pair_id
        );
        if !statuses.is_empty() {
            let joined = statuses
                .iter()
                .map(|status| format!("'{}'", status.replace('\'', "''")))
                .collect::<Vec<_>>()
                .join(", ");
            sql.push_str(&format!(" AND status IN ({joined})"));
        }
        let count = conn.query_row(&sql, [], |row| row.get(0))?;
        Ok(count)
    }

    // ─── Event Log ────────────────────────────────────────────────────────────────

    pub fn create_event_log(
        &self,
        event_type: &str,
        tracked_file_id: Option<i64>,
        message: &str,
        details: Option<&str>,
    ) -> anyhow::Result<EventLogEntry> {
        let id = {
            let conn = self.conn()?;
            conn.execute(
                "INSERT INTO event_log (event_type, tracked_file_id, message, details)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![event_type, tracked_file_id, message, details],
            )?;
            conn.last_insert_rowid()
        };
        self.get_event_log(id)
    }

    pub fn get_event_log(&self, id: i64) -> anyhow::Result<EventLogEntry> {
        let conn = self.conn()?;
        let entry = conn.query_row(
            "SELECT e.id, e.event_type, e.tracked_file_id,
                    CASE WHEN tf.id IS NOT NULL THEN dp.primary_path || '/' || tf.relative_path ELSE NULL END,
                    e.message, e.details, e.created_at
             FROM event_log e
             LEFT JOIN tracked_files tf ON e.tracked_file_id = tf.id
             LEFT JOIN drive_pairs dp ON tf.drive_pair_id = dp.id
             WHERE e.id=?1",
            rusqlite::params![id],
            |row| {
                Ok(EventLogEntry {
                    id: row.get(0)?,
                    event_type: row.get(1)?,
                    tracked_file_id: row.get(2)?,
                    file_path: row.get(3)?,
                    message: row.get(4)?,
                    details: row.get(5)?,
                    created_at: row.get(6)?,
                })
            },
        )?;
        Ok(entry)
    }

    pub fn list_event_logs(
        &self,
        event_type: Option<&str>,
        tracked_file_id: Option<i64>,
        from: Option<&str>,
        to: Option<&str>,
        page: i64,
        per_page: i64,
    ) -> anyhow::Result<(Vec<EventLogEntry>, i64)> {
        let conn = self.conn()?;
        let offset = (page - 1) * per_page;
        let mut conditions = Vec::new();
        if let Some(et) = event_type {
            conditions.push(format!("e.event_type='{}'", et.replace('\'', "''")));
        }
        if let Some(fid) = tracked_file_id {
            conditions.push(format!("e.tracked_file_id={fid}"));
        }
        if let Some(f) = from {
            conditions.push(format!("e.created_at>='{}'", f.replace('\'', "''")));
        }
        if let Some(t) = to {
            conditions.push(format!("e.created_at<='{}'", t.replace('\'', "''")));
        }
        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        let query = format!(
            "SELECT e.id, e.event_type, e.tracked_file_id,
                    CASE WHEN tf.id IS NOT NULL THEN dp.primary_path || '/' || tf.relative_path ELSE NULL END,
                    e.message, e.details, e.created_at
             FROM event_log e
             LEFT JOIN tracked_files tf ON e.tracked_file_id = tf.id
             LEFT JOIN drive_pairs dp ON tf.drive_pair_id = dp.id
             {where_clause} ORDER BY e.id DESC LIMIT {per_page} OFFSET {offset}"
        );
        let count_query = format!("SELECT COUNT(*) FROM event_log e {where_clause}");

        let entries = conn
            .prepare(&query)?
            .query_map([], |row| {
                Ok(EventLogEntry {
                    id: row.get(0)?,
                    event_type: row.get(1)?,
                    tracked_file_id: row.get(2)?,
                    file_path: row.get(3)?,
                    message: row.get(4)?,
                    details: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let total: i64 = conn.query_row(&count_query, [], |r| r.get(0))?;
        Ok((entries, total))
    }

    // ─── Schedule Config ──────────────────────────────────────────────────────────

    pub fn create_schedule_config(
        &self,
        task_type: &str,
        cron_expr: Option<&str>,
        interval_seconds: Option<i64>,
        enabled: bool,
        max_duration_seconds: Option<i64>,
    ) -> anyhow::Result<ScheduleConfig> {
        let id = {
            let conn = self.conn()?;
            conn.execute(
                "INSERT INTO schedule_config (task_type, cron_expr, interval_seconds, enabled, max_duration_seconds)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![task_type, cron_expr, interval_seconds, enabled as i64, max_duration_seconds],
            )?;
            conn.last_insert_rowid()
        };
        self.get_schedule_config(id)
    }

    pub fn get_schedule_config(&self, id: i64) -> anyhow::Result<ScheduleConfig> {
        let conn = self.conn()?;
        let cfg = conn.query_row(
            "SELECT id, task_type, cron_expr, interval_seconds, max_duration_seconds, enabled, last_run, next_run, created_at, updated_at
             FROM schedule_config WHERE id=?1",
            rusqlite::params![id],
            |row| {
                Ok(ScheduleConfig {
                    id: row.get(0)?,
                    task_type: row.get(1)?,
                    cron_expr: row.get(2)?,
                    interval_seconds: row.get(3)?,
                    max_duration_seconds: row.get(4)?,
                    enabled: row.get::<_, i64>(5)? != 0,
                    last_run: row.get(6)?,
                    next_run: row.get(7)?,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                })
            },
        )?;
        Ok(cfg)
    }

    pub fn list_schedule_configs(&self) -> anyhow::Result<Vec<ScheduleConfig>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, task_type, cron_expr, interval_seconds, max_duration_seconds, enabled, last_run, next_run, created_at, updated_at
             FROM schedule_config ORDER BY id",
        )?;
        let cfgs = stmt
            .query_map([], |row| {
                Ok(ScheduleConfig {
                    id: row.get(0)?,
                    task_type: row.get(1)?,
                    cron_expr: row.get(2)?,
                    interval_seconds: row.get(3)?,
                    max_duration_seconds: row.get(4)?,
                    enabled: row.get::<_, i64>(5)? != 0,
                    last_run: row.get(6)?,
                    next_run: row.get(7)?,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(cfgs)
    }

    pub fn update_schedule_config(
        &self,
        id: i64,
        cron_expr: Option<Option<&str>>,
        interval_seconds: Option<Option<i64>>,
        enabled: Option<bool>,
        max_duration_seconds: Option<Option<i64>>,
    ) -> anyhow::Result<ScheduleConfig> {
        {
            let conn = self.conn()?;
            if let Some(ce) = cron_expr {
                conn.execute("UPDATE schedule_config SET cron_expr=?1, updated_at=datetime('now') WHERE id=?2", rusqlite::params![ce, id])?;
            }
            if let Some(is) = interval_seconds {
                conn.execute("UPDATE schedule_config SET interval_seconds=?1, updated_at=datetime('now') WHERE id=?2", rusqlite::params![is, id])?;
            }
            if let Some(en) = enabled {
                conn.execute(
                    "UPDATE schedule_config SET enabled=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![en as i64, id],
                )?;
            }
            if let Some(mds) = max_duration_seconds {
                conn.execute(
                    "UPDATE schedule_config SET max_duration_seconds=?1, updated_at=datetime('now') WHERE id=?2",
                    rusqlite::params![mds, id],
                )?;
            }
        }
        self.get_schedule_config(id)
    }

    pub fn delete_schedule_config(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "DELETE FROM schedule_config WHERE id=?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    /// Record that a scheduled task just ran.
    /// Sets `last_run` to the current UTC time and computes `next_run` from
    /// `interval_seconds` (cron-based schedules leave `next_run` as NULL).
    pub fn update_schedule_last_run(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE schedule_config
             SET last_run = datetime('now'),
                 next_run = CASE
                     WHEN cron_expr IS NOT NULL THEN NULL
                     WHEN interval_seconds IS NOT NULL
                          THEN datetime('now', '+' || interval_seconds || ' seconds')
                     ELSE NULL
                 END,
                 updated_at = datetime('now')
             WHERE id = ?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    // ─── Sync Settings ────────────────────────────────────────────────────────────

    /// Returns the number of sync queue items that are actively pending or in progress.
    pub fn count_active_sync_queue(&self) -> anyhow::Result<i64> {
        let conn = self.conn()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_queue WHERE status IN ('pending', 'in_progress')",
            [],
            |r| r.get(0),
        )?;
        Ok(count)
    }

    pub fn count_in_progress_sync_queue(&self) -> anyhow::Result<i64> {
        let conn = self.conn()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_queue WHERE status='in_progress'",
            [],
            |r| r.get(0),
        )?;
        Ok(count)
    }

    pub fn has_active_sync_for_file(&self, tracked_file_id: i64) -> anyhow::Result<bool> {
        let conn = self.conn()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_queue WHERE tracked_file_id=?1 AND status='in_progress'",
            rusqlite::params![tracked_file_id],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn count_sync_queue_by_status(&self) -> anyhow::Result<HashMap<String, i64>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM sync_queue GROUP BY status")?;
        let rows = stmt.query_map([], |row| {
            let status: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            Ok((status, count))
        })?;

        let mut counts = HashMap::new();
        for row in rows {
            let (status, count) = row?;
            counts.insert(status, count);
        }
        Ok(counts)
    }

    /// Returns `true` when the sync queue processing is globally paused.
    pub fn get_sync_queue_paused(&self) -> anyhow::Result<bool> {
        let conn = self.conn()?;
        let paused: i64 = conn.query_row(
            "SELECT queue_paused FROM sync_settings WHERE id=1",
            [],
            |r| r.get(0),
        )?;
        Ok(paused != 0)
    }

    /// Set the global sync queue pause flag.
    pub fn set_sync_queue_paused(&self, paused: bool) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE sync_settings SET queue_paused=?1 WHERE id=1",
            rusqlite::params![paused as i64],
        )?;
        Ok(())
    }

    /// Attempt to acquire the exclusive sync-processing lock.
    ///
    /// Backed by a single row in `sync_settings`, so this is exclusive across
    /// threads *and* across separate OS processes (CLI, scheduler, API
    /// worker) sharing the same database file — SQLite serializes the
    /// underlying `UPDATE`, so only one caller can ever observe `affected > 0`
    /// for a given lock window. A lock older than `stale_after_secs` is
    /// treated as abandoned (e.g. a crashed process) and can be reclaimed.
    /// A lock whose recorded holder PID is no longer a running process (e.g.
    /// it was killed with `SIGKILL` and never released it) is reclaimed
    /// immediately regardless of age; the time-based window remains the
    /// fallback for holders whose liveness can't be checked (e.g. a
    /// different host sharing the database).
    pub fn try_acquire_sync_processing_lock(&self, stale_after_secs: i64) -> anyhow::Result<bool> {
        let conn = self.conn()?;
        let pid = std::process::id() as i64;
        let held_by: Option<i64> = conn.query_row(
            "SELECT processing_locked_by_pid FROM sync_settings WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let held_by_dead_process = held_by.is_some_and(|p| !process_is_alive(p as u32));

        let affected = conn.execute(
            "UPDATE sync_settings
             SET processing_locked_at = datetime('now'), processing_locked_by_pid = ?1
             WHERE id = 1
               AND (processing_locked_at IS NULL
                    OR processing_locked_at <= datetime('now', ?2)
                    OR (?3 AND processing_locked_by_pid = ?4))",
            rusqlite::params![
                pid,
                format!("-{stale_after_secs} seconds"),
                held_by_dead_process,
                held_by
            ],
        )?;
        Ok(affected > 0)
    }

    /// Refresh the sync-processing lock's timestamp so a long-running run
    /// isn't reclaimed as stale/abandoned by another invocation.
    ///
    /// Scoped to the current process's PID: if another process has since
    /// reclaimed the lock (e.g. after a stale window elapsed), this is a
    /// no-op and returns `false` so the caller can stop instead of
    /// refreshing — and later releasing — the *new* holder's lock.
    pub fn heartbeat_sync_processing_lock(&self) -> anyhow::Result<bool> {
        let conn = self.conn()?;
        let pid = std::process::id() as i64;
        let affected = conn.execute(
            "UPDATE sync_settings SET processing_locked_at = datetime('now')
             WHERE id = 1 AND processing_locked_by_pid = ?1",
            rusqlite::params![pid],
        )?;
        Ok(affected > 0)
    }

    /// Release the exclusive sync-processing lock.
    ///
    /// Scoped to the current process's PID so this only clears a lock this
    /// process still owns; if it was already reclaimed by another
    /// invocation, this is a no-op rather than clearing the new holder's lock.
    pub fn release_sync_processing_lock(&self) -> anyhow::Result<()> {
        let conn = self.conn()?;
        let pid = std::process::id() as i64;
        conn.execute(
            "UPDATE sync_settings SET processing_locked_at = NULL, processing_locked_by_pid = NULL
             WHERE id = 1 AND processing_locked_by_pid = ?1",
            rusqlite::params![pid],
        )?;
        Ok(())
    }

    // ─── Tracked Files (oldest-integrity-first) ───────────────────────────────────

    /// Paginate tracked files ordered by `last_integrity_check_at ASC`.
    ///
    /// Files with `NULL` timestamps sort first (never-checked files take
    /// priority), so successive partial integrity runs cover the full file
    /// set over time.
    pub fn list_tracked_files_oldest_integrity_first(
        &self,
        drive_pair_id: Option<i64>,
        page: i64,
        per_page: i64,
    ) -> anyhow::Result<(Vec<TrackedFile>, i64)> {
        use rusqlite::types::Value;
        let conn = self.conn()?;
        let offset = (page - 1) * per_page;

        let mut params: Vec<Value> = Vec::new();
        let where_clause = if let Some(id) = drive_pair_id {
            params.push(Value::Integer(id));
            "WHERE drive_pair_id = ?1".to_string()
        } else {
            String::new()
        };

        let query = format!(
            "SELECT id, drive_pair_id, relative_path, checksum, file_size, virtual_path,
                    is_mirrored, tracked_direct, tracked_via_folder,
                    last_integrity_check_at, created_at, updated_at
             FROM tracked_files {where_clause}
             ORDER BY last_integrity_check_at ASC
             LIMIT {per_page} OFFSET {offset}"
        );
        let count_query = format!("SELECT COUNT(*) FROM tracked_files {where_clause}");

        let files = conn
            .prepare(&query)?
            .query_map(rusqlite::params_from_iter(params.iter()), |row| {
                Ok(TrackedFile {
                    id: row.get(0)?,
                    drive_pair_id: row.get(1)?,
                    relative_path: row.get(2)?,
                    checksum: row.get(3)?,
                    file_size: row.get(4)?,
                    virtual_path: row.get(5)?,
                    is_mirrored: row.get::<_, i64>(6)? != 0,
                    tracked_direct: row.get::<_, i64>(7)? != 0,
                    tracked_via_folder: row.get::<_, i64>(8)? != 0,
                    last_integrity_check_at: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let total: i64 = conn.query_row(
            &count_query,
            rusqlite::params_from_iter(params.iter()),
            |r| r.get(0),
        )?;
        Ok((files, total))
    }

    // ─── DB Backup Config ─────────────────────────────────────────────────────────

    pub fn create_db_backup_config(
        &self,
        backup_path: &str,
        drive_label: Option<&str>,
        enabled: bool,
    ) -> anyhow::Result<DbBackupConfig> {
        let id = {
            let conn = self.conn()?;
            let priority: i64 = conn.query_row(
                "SELECT COALESCE(MAX(priority) + 1, 0) FROM db_backup_config",
                [],
                |row| row.get(0),
            )?;
            conn.execute(
                "INSERT INTO db_backup_config (backup_path, drive_label, priority, enabled)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![backup_path, drive_label, priority, enabled as i64],
            )?;
            conn.last_insert_rowid()
        };
        self.get_db_backup_config(id)
    }

    pub fn get_db_backup_config(&self, id: i64) -> anyhow::Result<DbBackupConfig> {
        let conn = self.conn()?;
        let cfg = conn.query_row(
            "SELECT id, backup_path, drive_label, priority, enabled, last_backup,
                    last_integrity_check, last_integrity_status, last_error, created_at
             FROM db_backup_config WHERE id=?1",
            rusqlite::params![id],
            |row| {
                Ok(DbBackupConfig {
                    id: row.get(0)?,
                    backup_path: row.get(1)?,
                    drive_label: row.get(2)?,
                    priority: row.get(3)?,
                    enabled: row.get::<_, i64>(4)? != 0,
                    last_backup: row.get(5)?,
                    last_integrity_check: row.get(6)?,
                    last_integrity_status: row.get(7)?,
                    last_error: row.get(8)?,
                    created_at: row.get(9)?,
                })
            },
        )?;
        Ok(cfg)
    }

    pub fn list_db_backup_configs(&self) -> anyhow::Result<Vec<DbBackupConfig>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, backup_path, drive_label, priority, enabled, last_backup,
                    last_integrity_check, last_integrity_status, last_error, created_at
             FROM db_backup_config ORDER BY priority, id",
        )?;
        let cfgs = stmt
            .query_map([], |row| {
                Ok(DbBackupConfig {
                    id: row.get(0)?,
                    backup_path: row.get(1)?,
                    drive_label: row.get(2)?,
                    priority: row.get(3)?,
                    enabled: row.get::<_, i64>(4)? != 0,
                    last_backup: row.get(5)?,
                    last_integrity_check: row.get(6)?,
                    last_integrity_status: row.get(7)?,
                    last_error: row.get(8)?,
                    created_at: row.get(9)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(cfgs)
    }

    pub fn update_db_backup_config(
        &self,
        id: i64,
        backup_path: Option<&str>,
        drive_label: Option<Option<&str>>,
        enabled: Option<bool>,
    ) -> anyhow::Result<DbBackupConfig> {
        {
            let conn = self.conn()?;
            if let Some(path) = backup_path {
                conn.execute(
                    "UPDATE db_backup_config SET backup_path=?1 WHERE id=?2",
                    rusqlite::params![path, id],
                )?;
            }
            if let Some(label) = drive_label {
                conn.execute(
                    "UPDATE db_backup_config SET drive_label=?1 WHERE id=?2",
                    rusqlite::params![label, id],
                )?;
            }
            if let Some(en) = enabled {
                conn.execute(
                    "UPDATE db_backup_config SET enabled=?1 WHERE id=?2",
                    rusqlite::params![en as i64, id],
                )?;
            }
        }
        self.get_db_backup_config(id)
    }

    pub fn delete_db_backup_config(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "DELETE FROM db_backup_config WHERE id=?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub fn update_db_backup_last_backup(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE db_backup_config SET last_backup=datetime('now'), last_error=NULL WHERE id=?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub fn update_db_backup_error(&self, id: i64, error: Option<&str>) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE db_backup_config SET last_error=?1 WHERE id=?2",
            rusqlite::params![error, id],
        )?;
        Ok(())
    }

    pub fn update_db_backup_integrity_status(
        &self,
        id: i64,
        status: &str,
        error: Option<&str>,
    ) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE db_backup_config
             SET last_integrity_check=datetime('now'), last_integrity_status=?1, last_error=?2
             WHERE id=?3",
            rusqlite::params![status, error, id],
        )?;
        Ok(())
    }

    pub fn get_db_backup_settings(&self) -> anyhow::Result<DbBackupSettings> {
        let conn = self.conn()?;
        let settings = conn.query_row(
            "SELECT backup_enabled, backup_interval_seconds, integrity_enabled,
                    integrity_interval_seconds, last_backup_run, last_integrity_run, updated_at
             FROM db_backup_settings WHERE id=1",
            [],
            |row| {
                Ok(DbBackupSettings {
                    backup_enabled: row.get::<_, i64>(0)? != 0,
                    backup_interval_seconds: row.get(1)?,
                    integrity_enabled: row.get::<_, i64>(2)? != 0,
                    integrity_interval_seconds: row.get(3)?,
                    last_backup_run: row.get(4)?,
                    last_integrity_run: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            },
        )?;
        Ok(settings)
    }

    pub fn update_db_backup_settings(
        &self,
        backup_enabled: Option<bool>,
        backup_interval_seconds: Option<i64>,
        integrity_enabled: Option<bool>,
        integrity_interval_seconds: Option<i64>,
    ) -> anyhow::Result<DbBackupSettings> {
        {
            let conn = self.conn()?;
            if let Some(enabled) = backup_enabled {
                conn.execute(
                    "UPDATE db_backup_settings
                     SET backup_enabled=?1, updated_at=datetime('now') WHERE id=1",
                    rusqlite::params![enabled as i64],
                )?;
            }
            if let Some(interval) = backup_interval_seconds {
                conn.execute(
                    "UPDATE db_backup_settings
                     SET backup_interval_seconds=?1, updated_at=datetime('now') WHERE id=1",
                    rusqlite::params![interval],
                )?;
            }
            if let Some(enabled) = integrity_enabled {
                conn.execute(
                    "UPDATE db_backup_settings
                     SET integrity_enabled=?1, updated_at=datetime('now') WHERE id=1",
                    rusqlite::params![enabled as i64],
                )?;
            }
            if let Some(interval) = integrity_interval_seconds {
                conn.execute(
                    "UPDATE db_backup_settings
                     SET integrity_interval_seconds=?1, updated_at=datetime('now') WHERE id=1",
                    rusqlite::params![interval],
                )?;
            }
        }
        self.get_db_backup_settings()
    }

    pub fn mark_db_backup_settings_backup_run(&self) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE db_backup_settings
             SET last_backup_run=datetime('now'), updated_at=datetime('now') WHERE id=1",
            [],
        )?;
        Ok(())
    }

    pub fn mark_db_backup_settings_integrity_run(&self) -> anyhow::Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE db_backup_settings
             SET last_integrity_run=datetime('now'), updated_at=datetime('now') WHERE id=1",
            [],
        )?;
        Ok(())
    }

    // ─── System Status ────────────────────────────────────────────────────────────

    pub fn get_system_status(&self) -> anyhow::Result<SystemStatus> {
        let conn = self.conn()?;
        let files_tracked: i64 =
            conn.query_row("SELECT COUNT(*) FROM tracked_files", [], |r| r.get(0))?;
        let files_mirrored: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tracked_files WHERE is_mirrored=1",
            [],
            |r| r.get(0),
        )?;
        let pending_sync: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_queue WHERE status='pending'",
            [],
            |r| r.get(0),
        )?;
        let integrity_issues: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_queue WHERE action IN ('user_action_required') AND status='pending'",
            [], |r| r.get(0)
        )?;
        let drive_pairs: i64 =
            conn.query_row("SELECT COUNT(*) FROM drive_pairs", [], |r| r.get(0))?;
        Ok(SystemStatus {
            files_tracked,
            files_mirrored,
            pending_sync,
            integrity_issues,
            drive_pairs,
        })
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct SystemStatus {
    pub files_tracked: i64,
    pub files_mirrored: i64,
    pub pending_sync: i64,
    pub integrity_issues: i64,
    pub drive_pairs: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::backup::{pending_restore_path, stage_restore};
    use crate::db::schema::initialize_schema;
    use std::{fs, thread};
    use tempfile::NamedTempFile;

    fn make_repo() -> Repository {
        let pool = create_memory_pool().expect("Failed to create pool");
        {
            let conn = pool.get().expect("Failed to get connection");
            initialize_schema(&conn).expect("Schema init failed");
        }
        Repository::new(pool)
    }

    // ─── Drive Pairs ────────────────────────────────────────────────────────────

    #[test]
    fn test_drive_pair_crud() {
        let repo = make_repo();

        // Create
        let pair = repo
            .create_drive_pair("test-pair", "/primary", "/secondary")
            .unwrap();
        assert_eq!(pair.name, "test-pair");
        assert_eq!(pair.primary_path, "/primary");
        assert_eq!(pair.secondary_path, "/secondary");

        // List
        let pairs = repo.list_drive_pairs().unwrap();
        assert_eq!(pairs.len(), 1);

        // Get
        let fetched = repo.get_drive_pair(pair.id).unwrap();
        assert_eq!(fetched.id, pair.id);

        // Update
        let updated = repo
            .update_drive_pair(pair.id, Some("new-name"), None, None)
            .unwrap();
        assert_eq!(updated.name, "new-name");

        // Delete (no files tracked)
        repo.delete_drive_pair(pair.id).unwrap();
        let pairs_after = repo.list_drive_pairs().unwrap();
        assert!(pairs_after.is_empty());
    }

    #[test]
    fn test_create_drive_pair_rejects_reused_path_with_stable_message() {
        let repo = make_repo();

        repo.create_drive_pair("pair-a", "/a", "/b").unwrap();

        let err = repo
            .create_drive_pair("pair-b", "/c", "/a")
            .expect_err("create should reject reused path");
        assert_eq!(err.to_string(), DUPLICATE_DRIVE_PATH_ERROR);
        assert!(Repository::is_duplicate_drive_path_error(&err));
    }

    #[test]
    fn test_create_drive_pair_allows_distinct_paths() {
        let repo = make_repo();

        repo.create_drive_pair("pair-a", "/a", "/b").unwrap();
        let pair = repo.create_drive_pair("pair-b", "/c", "/d").unwrap();

        assert_eq!(pair.name, "pair-b");
    }

    #[test]
    fn test_delete_drive_pair_with_files_fails() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        repo.create_tracked_file(pair.id, "file.txt", "abc123", 100, None)
            .unwrap();
        let result = repo.delete_drive_pair(pair.id);
        assert!(result.is_err(), "Delete should fail when files are tracked");
    }

    // ─── Tracked Files ──────────────────────────────────────────────────────────

    #[test]
    fn test_tracked_file_crud() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();

        let file = repo
            .create_tracked_file(
                pair.id,
                "docs/report.pdf",
                "blake3hex",
                1024,
                Some("/docs/report.pdf"),
            )
            .unwrap();
        assert_eq!(file.relative_path, "docs/report.pdf");
        assert_eq!(file.checksum, "blake3hex");
        assert_eq!(file.file_size, 1024);
        assert!(file.virtual_path.is_some());
        assert!(!file.is_mirrored);

        repo.update_tracked_file_mirror_status(file.id, true)
            .unwrap();
        let updated = repo.get_tracked_file(file.id).unwrap();
        assert!(updated.is_mirrored);

        repo.update_tracked_file_checksum(file.id, "newhash", 2048)
            .unwrap();
        let updated2 = repo.get_tracked_file(file.id).unwrap();
        assert_eq!(updated2.checksum, "newhash");
        assert_eq!(updated2.file_size, 2048);

        repo.delete_tracked_file(file.id).unwrap();
        assert!(repo.get_tracked_file(file.id).is_err());
    }

    #[test]
    fn test_tracked_file_list_pagination() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        for i in 0..5 {
            repo.create_tracked_file(pair.id, &format!("file{i}.txt"), "hash", 100, None)
                .unwrap();
        }
        let (files, total) = repo.list_tracked_files(None, None, None, 1, 3).unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(total, 5);

        let (files2, _) = repo.list_tracked_files(None, None, None, 2, 3).unwrap();
        assert_eq!(files2.len(), 2);
    }

    // ─── Tracked Folders ─────────────────────────────────────────────────────────

    #[test]
    fn test_tracked_folder_crud() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();

        let folder = repo
            .create_tracked_folder(pair.id, "documents/", Some("/docs"))
            .unwrap();
        assert_eq!(folder.folder_path, "documents/");
        assert_eq!(folder.virtual_path.as_deref(), Some("/docs"));
        assert!(!folder.scanning);
        assert_eq!(folder.scan_scanned_files, 0);
        assert_eq!(folder.scan_total_files, 0);
        assert!(folder.last_scanned_at.is_none());

        repo.mark_tracked_folder_scanned(folder.id).unwrap();
        let scanned = repo.get_tracked_folder(folder.id).unwrap();
        assert!(scanned.last_scanned_at.is_some());

        let updated = repo.update_tracked_folder(folder.id, Some(None)).unwrap();
        assert!(updated.virtual_path.is_none());

        repo.delete_tracked_folder(folder.id).unwrap();
        assert!(repo.get_tracked_folder(folder.id).is_err());
    }

    #[test]
    fn test_list_folder_origin_descendant_files_filters_direct_descendants() {
        let repo = make_repo();
        let pair = repo
            .create_drive_pair("pair", "/primary", "/secondary")
            .unwrap();

        let folder_origin = repo
            .create_tracked_file_with_source(
                pair.id,
                "docs/folder-only.txt",
                "hash-folder",
                10,
                None,
                false,
                true,
            )
            .unwrap();
        let _direct = repo
            .create_tracked_file_with_source(
                pair.id,
                "docs/direct.txt",
                "hash-direct",
                10,
                None,
                true,
                false,
            )
            .unwrap();
        let _outside = repo
            .create_tracked_file_with_source(
                pair.id,
                "images/elsewhere.txt",
                "hash-outside",
                10,
                None,
                false,
                true,
            )
            .unwrap();
        let docs_folder = repo.create_tracked_folder(pair.id, "docs", None).unwrap();

        let files = repo
            .list_folder_origin_descendant_files(pair.id, "docs", docs_folder.id)
            .unwrap();

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].id, folder_origin.id);
        assert_eq!(files[0].relative_path, "docs/folder-only.txt");
        assert!(!files[0].tracked_direct);
        assert!(files[0].tracked_via_folder);
    }

    #[test]
    fn test_list_folder_origin_descendant_files_excludes_nested_folder_files() {
        let repo = make_repo();
        let pair = repo
            .create_drive_pair("pair2", "/primary", "/secondary")
            .unwrap();

        // Parent folder "docs" being deleted
        let docs_folder = repo.create_tracked_folder(pair.id, "docs", None).unwrap();
        // Nested subfolder "docs/sub" that is still tracked
        let sub_folder = repo
            .create_tracked_folder(pair.id, "docs/sub", None)
            .unwrap();

        // File under docs but NOT under docs/sub — should be included
        let parent_file = repo
            .create_tracked_file_with_source(
                pair.id,
                "docs/parent-only.txt",
                "hash-parent",
                10,
                None,
                false,
                true,
            )
            .unwrap();
        // File under docs/sub — must NOT appear when excluding docs_folder
        let _sub_file = repo
            .create_tracked_file_with_source(
                pair.id,
                "docs/sub/file.txt",
                "hash-sub",
                10,
                None,
                false,
                true,
            )
            .unwrap();

        let files = repo
            .list_folder_origin_descendant_files(pair.id, "docs", docs_folder.id)
            .unwrap();

        assert_eq!(
            files.len(),
            1,
            "docs/sub/file.txt must be excluded because docs/sub is still tracked"
        );
        assert_eq!(files[0].id, parent_file.id);
        assert_eq!(files[0].relative_path, "docs/parent-only.txt");
        let _ = sub_folder; // suppress unused warning
    }

    #[test]
    fn test_tracked_folder_scan_state_lifecycle() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let folder = repo
            .create_tracked_folder(pair.id, "documents/", None)
            .unwrap();

        let started = repo.start_folder_scan(folder.id, 4).unwrap();
        assert!(started.scanning);
        assert_eq!(started.scan_scanned_files, 0);
        assert_eq!(started.scan_total_files, 4);
        assert!(repo.start_folder_scan(folder.id, 4).is_err());

        repo.update_scan_progress(folder.id, 3).unwrap();
        let in_progress = repo.get_tracked_folder(folder.id).unwrap();
        assert!(in_progress.scanning);
        assert_eq!(in_progress.scan_scanned_files, 3);
        assert_eq!(in_progress.scan_total_files, 4);

        repo.mark_tracked_folder_scanned(folder.id).unwrap();
        let scanned = repo.get_tracked_folder(folder.id).unwrap();
        assert_eq!(scanned.scan_scanned_files, 4);
        assert!(scanned.last_scanned_at.is_some());

        let finished = repo.finish_folder_scan(folder.id).unwrap();
        assert!(!finished.scanning);
        assert_eq!(finished.scan_scanned_files, 4);
        assert_eq!(finished.scan_total_files, 4);
    }

    #[test]
    fn test_update_scan_progress_does_not_change_scan_total_files() {
        // Regression test: update_scan_progress must only update scan_scanned_files.
        // Previously it also overwrote scan_total_files, which could cause scanned > total
        // when files were created between the count and the directory walk.
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let folder = repo.create_tracked_folder(pair.id, "docs", None).unwrap();

        repo.start_folder_scan(folder.id, 10).unwrap();

        // Simulate: progress callback passes a smaller count (as if new files appeared
        // mid-walk pushing scanned past the original total).
        repo.update_scan_progress(folder.id, 7).unwrap();
        let mid = repo.get_tracked_folder(folder.id).unwrap();
        assert_eq!(mid.scan_scanned_files, 7);
        assert_eq!(
            mid.scan_total_files, 10,
            "update_scan_progress must never change scan_total_files"
        );

        // Calling it again with a higher scanned value also must not touch the total.
        repo.update_scan_progress(folder.id, 12).unwrap();
        let over = repo.get_tracked_folder(folder.id).unwrap();
        assert_eq!(over.scan_scanned_files, 12);
        assert_eq!(
            over.scan_total_files, 10,
            "scan_total_files must remain stable even when scanned surpasses it"
        );
    }

    #[test]
    fn test_start_folder_mirror_blocks_double_start() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let folder = repo.create_tracked_folder(pair.id, "docs", None).unwrap();

        let started = repo.start_folder_mirror(folder.id, 4).unwrap();
        assert!(started.mirroring);
        assert_eq!(started.mirror_mirrored_files, 0);
        assert_eq!(started.mirror_total_files, 4);

        assert!(repo.start_folder_mirror(folder.id, 4).is_err());
    }

    #[test]
    fn test_folder_operation_mutual_exclusion_with_deleting_flag() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let folder = repo.create_tracked_folder(pair.id, "docs", None).unwrap();

        let deleting = repo.start_folder_delete(folder.id).unwrap();
        assert!(deleting.deleting);
        assert!(repo.start_folder_scan(folder.id, 1).is_err());
        assert!(repo.start_folder_mirror(folder.id, 1).is_err());

        repo.clear_folder_delete(folder.id).unwrap();
        assert!(repo.start_folder_scan(folder.id, 1).is_ok());
    }

    #[test]
    fn test_reset_stale_folder_flags_clears_active_folder_operations() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();

        let scan_folder = repo.create_tracked_folder(pair.id, "scan", None).unwrap();
        let mirror_folder = repo.create_tracked_folder(pair.id, "mirror", None).unwrap();
        let delete_folder = repo.create_tracked_folder(pair.id, "delete", None).unwrap();

        repo.start_folder_scan(scan_folder.id, 2).unwrap();
        repo.start_folder_mirror(mirror_folder.id, 2).unwrap();
        repo.start_folder_delete(delete_folder.id).unwrap();

        let reset_count = repo.reset_stale_folder_flags().unwrap();
        assert_eq!(reset_count, 3);

        assert!(!repo.get_tracked_folder(scan_folder.id).unwrap().scanning);
        assert!(!repo.get_tracked_folder(mirror_folder.id).unwrap().mirroring);
        assert!(!repo.get_tracked_folder(delete_folder.id).unwrap().deleting);
    }

    #[test]
    fn test_folder_delete_blocked_while_scan_or_mirror_active() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();

        let scan_folder = repo.create_tracked_folder(pair.id, "scan", None).unwrap();
        repo.start_folder_scan(scan_folder.id, 2).unwrap();
        assert!(repo.start_folder_delete(scan_folder.id).is_err());
        repo.finish_folder_scan(scan_folder.id).unwrap();

        let mirror_folder = repo.create_tracked_folder(pair.id, "mirror", None).unwrap();
        repo.start_folder_mirror(mirror_folder.id, 2).unwrap();
        assert!(repo.start_folder_delete(mirror_folder.id).is_err());
    }

    #[test]
    fn test_update_mirror_progress_persists_value() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let folder = repo.create_tracked_folder(pair.id, "docs", None).unwrap();

        repo.start_folder_mirror(folder.id, 5).unwrap();
        repo.update_mirror_progress(folder.id, 3).unwrap();

        let updated = repo.get_tracked_folder(folder.id).unwrap();
        assert!(updated.mirroring);
        assert_eq!(updated.mirror_mirrored_files, 3);
        assert_eq!(updated.mirror_total_files, 5);
    }

    #[test]
    fn test_finish_folder_mirror_clears_flag_and_stamps_last_mirrored_at() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let folder = repo.create_tracked_folder(pair.id, "docs", None).unwrap();

        repo.start_folder_mirror(folder.id, 2).unwrap();
        repo.update_mirror_progress(folder.id, 2).unwrap();

        let finished = repo.finish_folder_mirror(folder.id).unwrap();
        assert!(!finished.mirroring);
        assert_eq!(finished.mirror_mirrored_files, 2);
        assert_eq!(finished.mirror_total_files, 2);
        assert!(finished.last_mirrored_at.is_some());
    }

    // ─── Sync Queue ───────────────────────────────────────────────────────────────

    #[test]
    fn test_sync_queue_crud() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let file = repo
            .create_tracked_file(pair.id, "f.txt", "h", 1, None)
            .unwrap();

        let item = repo.create_sync_queue_item(file.id, "mirror").unwrap();
        assert_eq!(item.action, "mirror");
        assert_eq!(item.status, "pending");
        assert_eq!(item.relative_path, "f.txt");

        repo.update_sync_queue_status(item.id, "completed", None)
            .unwrap();
        let updated = repo.get_sync_queue_item(item.id).unwrap();
        assert_eq!(updated.status, "completed");
        assert!(updated.completed_at.is_some());
    }

    #[test]
    fn test_count_sync_queue_by_status_empty_table() {
        let repo = make_repo();
        let counts = repo.count_sync_queue_by_status().unwrap();
        assert!(counts.is_empty());
    }

    #[test]
    fn test_list_pending_sync_queue_with_drive_pair_is_fair_across_pairs() {
        let repo = make_repo();
        let pair_a = repo.create_drive_pair("a", "/a1", "/a2").unwrap();
        let pair_b = repo.create_drive_pair("b", "/b1", "/b2").unwrap();

        // Pair A gets a deep backlog queued first; pair B gets a single item
        // queued after all of pair A's items.
        for i in 0..10 {
            let file = repo
                .create_tracked_file(pair_a.id, &format!("a-{i}.txt"), "h", 1, None)
                .unwrap();
            repo.create_sync_queue_item(file.id, "mirror").unwrap();
        }
        let file_b = repo
            .create_tracked_file(pair_b.id, "b-0.txt", "h", 1, None)
            .unwrap();
        repo.create_sync_queue_item(file_b.id, "mirror").unwrap();

        // A small page should still surface pair B's item instead of only
        // returning pair A's backlog (which would starve pair B).
        let page = repo.list_pending_sync_queue_with_drive_pair(3).unwrap();
        assert!(
            page.iter()
                .any(|(drive_pair_id, _)| *drive_pair_id == pair_b.id),
            "pair B's item should be included in a fair first page, got: {page:?}"
        );

        // Per-pair order is still preserved: pair A's fetched items must be
        // its earliest-queued ones, in ascending id order.
        let pair_a_ids: Vec<i64> = page
            .iter()
            .filter(|(drive_pair_id, _)| *drive_pair_id == pair_a.id)
            .map(|(_, item)| item.id)
            .collect();
        let mut sorted = pair_a_ids.clone();
        sorted.sort();
        assert_eq!(
            pair_a_ids, sorted,
            "pair A's items must stay in queue order"
        );
    }

    #[test]
    fn test_sync_processing_lock_is_exclusive_and_reclaims_stale() {
        let repo = make_repo();

        assert!(repo.try_acquire_sync_processing_lock(300).unwrap());
        // A second attempt must fail while the lock is fresh.
        assert!(!repo.try_acquire_sync_processing_lock(300).unwrap());

        // A lock older than the given staleness window can be reclaimed
        // (simulating recovery after a crashed process left it held).
        assert!(repo.try_acquire_sync_processing_lock(0).unwrap());

        repo.release_sync_processing_lock().unwrap();
        assert!(repo.try_acquire_sync_processing_lock(300).unwrap());
    }

    #[test]
    fn test_heartbeat_and_release_scoped_to_owning_pid() {
        let repo = make_repo();

        // Acquire the lock as ourselves, then simulate another process
        // reclaiming it (e.g. after a stale window elapsed) by overwriting
        // the holder PID directly.
        assert!(repo.try_acquire_sync_processing_lock(300).unwrap());
        let conn = repo.conn().unwrap();
        let other_pid = std::process::id() as i64 + 1;
        conn.execute(
            "UPDATE sync_settings SET processing_locked_by_pid = ?1 WHERE id = 1",
            rusqlite::params![other_pid],
        )
        .unwrap();
        drop(conn);

        // Our heartbeat must not refresh a lock we no longer own, and must
        // report that the lock is lost.
        assert!(!repo.heartbeat_sync_processing_lock().unwrap());

        // Our release must not clear the new holder's lock either.
        repo.release_sync_processing_lock().unwrap();
        let conn = repo.conn().unwrap();
        let held_by: Option<i64> = conn
            .query_row(
                "SELECT processing_locked_by_pid FROM sync_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            held_by,
            Some(other_pid),
            "release must not clear a lock owned by another pid"
        );
    }

    #[test]
    fn test_sync_processing_lock_reclaims_dead_holder_immediately() {
        let repo = make_repo();

        // A PID that cannot possibly be a live process (SIGKILL'd holder
        // that never released the lock via its Drop guard).
        let conn = repo.conn().unwrap();
        conn.execute(
            "UPDATE sync_settings SET processing_locked_at = datetime('now'), processing_locked_by_pid = 999999999 WHERE id = 1",
            [],
        )
        .unwrap();
        drop(conn);

        // Even with a large staleness window, a dead holder's lock is
        // reclaimed immediately instead of waiting out the time window.
        assert!(repo.try_acquire_sync_processing_lock(300).unwrap());
    }

    #[test]
    fn test_has_active_sync_for_file_checks_in_progress_only() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let file = repo
            .create_tracked_file(pair.id, "busy.txt", "h", 1, None)
            .unwrap();
        let queue = repo.create_sync_queue_item(file.id, "mirror").unwrap();

        assert!(!repo.has_active_sync_for_file(file.id).unwrap());
        repo.update_sync_queue_status(queue.id, "in_progress", None)
            .unwrap();
        assert!(repo.has_active_sync_for_file(file.id).unwrap());

        repo.update_sync_queue_status(queue.id, "completed", None)
            .unwrap();
        assert!(!repo.has_active_sync_for_file(file.id).unwrap());
    }

    #[test]
    fn test_count_sync_queue_by_status_returns_all_buckets() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let file_pending = repo
            .create_tracked_file(pair.id, "pending.txt", "h1", 1, None)
            .unwrap();
        let file_in_progress = repo
            .create_tracked_file(pair.id, "progress.txt", "h2", 1, None)
            .unwrap();
        let file_completed = repo
            .create_tracked_file(pair.id, "done.txt", "h3", 1, None)
            .unwrap();
        let file_failed = repo
            .create_tracked_file(pair.id, "failed.txt", "h4", 1, None)
            .unwrap();

        let _pending = repo
            .create_sync_queue_item(file_pending.id, "mirror")
            .unwrap();
        let in_progress = repo
            .create_sync_queue_item(file_in_progress.id, "mirror")
            .unwrap();
        repo.update_sync_queue_status(in_progress.id, "in_progress", None)
            .unwrap();

        let completed = repo
            .create_sync_queue_item(file_completed.id, "mirror")
            .unwrap();
        repo.update_sync_queue_status(completed.id, "completed", None)
            .unwrap();

        let failed = repo
            .create_sync_queue_item(file_failed.id, "mirror")
            .unwrap();
        repo.update_sync_queue_status(failed.id, "failed", Some("forced"))
            .unwrap();

        let counts = repo.count_sync_queue_by_status().unwrap();
        assert_eq!(counts.get("pending"), Some(&1));
        assert_eq!(counts.get("in_progress"), Some(&1));
        assert_eq!(counts.get("completed"), Some(&1));
        assert_eq!(counts.get("failed"), Some(&1));
    }

    #[test]
    fn test_clear_completed_sync_queue_only_removes_completed() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let file1 = repo
            .create_tracked_file(pair.id, "f1.txt", "h1", 1, None)
            .unwrap();
        let file2 = repo
            .create_tracked_file(pair.id, "f2.txt", "h2", 1, None)
            .unwrap();
        let file3 = repo
            .create_tracked_file(pair.id, "f3.txt", "h3", 1, None)
            .unwrap();

        let completed = repo.create_sync_queue_item(file1.id, "mirror").unwrap();
        repo.update_sync_queue_status(completed.id, "completed", None)
            .unwrap();

        let pending = repo.create_sync_queue_item(file2.id, "verify").unwrap();

        let failed = repo
            .create_sync_queue_item(file3.id, "restore_master")
            .unwrap();
        repo.update_sync_queue_status(failed.id, "failed", Some("forced failure"))
            .unwrap();

        let deleted = repo.clear_completed_sync_queue().unwrap();
        assert_eq!(deleted, 1);

        let (items, total) = repo.list_sync_queue(None, 1, 50).unwrap();
        assert_eq!(total, 2);
        assert!(items.iter().all(|item| item.status != "completed"));
        assert!(items.iter().any(|item| item.id == pending.id));
        assert!(items.iter().any(|item| item.id == failed.id));
    }

    #[test]
    fn test_clear_completed_sync_queue_preserves_in_flight() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let file1 = repo
            .create_tracked_file(pair.id, "f1.txt", "h1", 1, None)
            .unwrap();
        let file2 = repo
            .create_tracked_file(pair.id, "f2.txt", "h2", 1, None)
            .unwrap();
        let file3 = repo
            .create_tracked_file(pair.id, "f3.txt", "h3", 1, None)
            .unwrap();

        let completed = repo.create_sync_queue_item(file1.id, "mirror").unwrap();
        repo.update_sync_queue_status(completed.id, "completed", None)
            .unwrap();
        let in_progress = repo.create_sync_queue_item(file2.id, "verify").unwrap();
        repo.update_sync_queue_status(in_progress.id, "in_progress", None)
            .unwrap();
        let pending = repo
            .create_sync_queue_item(file3.id, "restore_master")
            .unwrap();

        let deleted = repo.clear_completed_sync_queue().unwrap();
        assert_eq!(deleted, 1);

        let (remaining, total) = repo.list_sync_queue(None, 1, 50).unwrap();
        assert_eq!(total, 2);
        assert_eq!(repo.count_in_progress_sync_queue().unwrap(), 1);
        assert!(remaining.iter().any(|item| item.id == in_progress.id));
        assert!(remaining.iter().any(|item| item.id == pending.id));
        assert!(remaining.iter().all(|item| item.status != "completed"));
    }

    #[test]
    fn test_list_sync_queue_clamps_pagination_values() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();

        for i in 0..3 {
            let file = repo
                .create_tracked_file(pair.id, &format!("f{i}.txt"), "h", 1, None)
                .unwrap();
            repo.create_sync_queue_item(file.id, "mirror").unwrap();
        }

        let (items, total) = repo.list_sync_queue(None, 0, 0).unwrap();
        assert_eq!(total, 3);
        assert_eq!(items.len(), 1);

        let (items_large_page, total_large_page) = repo.list_sync_queue(None, 1, 999).unwrap();
        assert_eq!(total_large_page, 3);
        assert_eq!(items_large_page.len(), 3);
    }

    #[test]
    fn test_list_tracking_items_filter_combinations() {
        let repo = make_repo();
        let pair_a = repo.create_drive_pair("pair-a", "/pa", "/sa").unwrap();
        let pair_b = repo.create_drive_pair("pair-b", "/pb", "/sb").unwrap();

        let direct_with_virtual = repo
            .create_tracked_file_with_source(
                pair_a.id,
                "docs/direct.txt",
                "hash-direct",
                10,
                Some("/virtual/docs/direct.txt"),
                true,
                false,
            )
            .unwrap();
        repo.update_tracked_file_mirror_status(direct_with_virtual.id, true)
            .unwrap();

        let folder_based_no_virtual = repo
            .create_tracked_file_with_source(
                pair_a.id,
                "docs/folder.txt",
                "hash-folder",
                20,
                None,
                false,
                true,
            )
            .unwrap();
        let _folder = repo
            .create_tracked_folder(pair_a.id, "docs", Some("/virtual/docs"))
            .unwrap();

        let _pair_b_file = repo
            .create_tracked_file_with_source(
                pair_b.id,
                "other/ignore.txt",
                "hash-b",
                30,
                Some("/virtual/other/ignore.txt"),
                true,
                false,
            )
            .unwrap();

        let (filtered, total) = repo
            .list_tracking_items(
                Some(pair_a.id),
                None,
                Some("/virtual/docs"),
                Some(true),
                Some("file"),
                Some("direct"),
                1,
                50,
            )
            .unwrap();
        assert_eq!(total, 1);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, direct_with_virtual.id);

        let (folder_source_items, total_folder_source) = repo
            .list_tracking_items(
                Some(pair_a.id),
                None,
                None,
                Some(true),
                Some("file"),
                Some("folder"),
                1,
                50,
            )
            .unwrap();
        assert_eq!(total_folder_source, 1);
        assert_eq!(folder_source_items[0].id, folder_based_no_virtual.id);

        let (paged, total_paged) = repo
            .list_tracking_items(
                Some(pair_a.id),
                None,
                None,
                None,
                Some("all"),
                Some("all"),
                2,
                1,
            )
            .unwrap();
        assert_eq!(total_paged, 3);
        assert_eq!(paged.len(), 1);
    }

    #[test]
    fn test_transaction_rollback_on_fk_violation() {
        let repo = make_repo();
        let mut conn = repo.conn().unwrap();
        let tx = conn.transaction().unwrap();
        let result = tx.execute(
            "INSERT INTO tracked_files (drive_pair_id, relative_path, checksum, file_size)
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![9999i64, "ghost.txt", "hash", 1i64],
        );
        assert!(result.is_err());
        tx.rollback().unwrap();
        drop(conn);
        assert_eq!(repo.count_tracked_files(None).unwrap(), 0);
    }

    #[test]
    fn test_connection_pool_behaviour_under_concurrent_use() {
        let db_file = NamedTempFile::new().unwrap();
        let pool = create_pool(db_file.path().to_str().unwrap()).unwrap();
        {
            let conn = pool.get().unwrap();
            initialize_schema(&conn).unwrap();
        }
        let repo = Repository::new(pool);
        repo.create_drive_pair("concurrency", "/p", "/s").unwrap();

        let mut handles = Vec::new();
        for _ in 0..8 {
            let repo_clone = repo.clone();
            handles.push(thread::spawn(move || {
                for _ in 0..50 {
                    let _ = repo_clone.list_drive_pairs().unwrap();
                    let _ = repo_clone.get_system_status().unwrap();
                }
            }));
        }

        for handle in handles {
            handle.join().unwrap();
        }
    }

    #[test]
    fn test_cli_pool_applies_staged_restore_before_open() {
        let db_file = NamedTempFile::new().unwrap();
        let db_path = db_file.path().to_str().unwrap();
        let snapshot_file = NamedTempFile::new().unwrap();
        let snapshot_path = snapshot_file.path().to_str().unwrap();

        let pair_id = {
            let pool = create_pool(db_path).unwrap();
            {
                let conn = pool.get().unwrap();
                initialize_schema(&conn).unwrap();
            }

            let repo = Repository::new(pool.clone());
            let pair = repo
                .create_drive_pair("restore-test", "/primary", "/secondary")
                .unwrap();
            repo.create_tracked_file(pair.id, "file-before-snapshot.txt", "hash-before", 10, None)
                .unwrap();

            {
                let conn = pool.get().unwrap();
                conn.execute_batch("PRAGMA wal_checkpoint(FULL)").unwrap();
            }
            fs::copy(db_path, snapshot_path).unwrap();

            repo.create_tracked_file(pair.id, "file-after-snapshot.txt", "hash-after", 20, None)
                .unwrap();

            pair.id
        };

        stage_restore(db_path, snapshot_path).unwrap();
        let pending_path = pending_restore_path(db_path);
        assert!(pending_path.exists());

        let cli_pool = create_cli_pool(db_path).unwrap();
        let cli_repo = Repository::new(cli_pool);

        assert!(cli_repo
            .get_tracked_file_by_path(pair_id, "file-before-snapshot.txt")
            .is_ok());
        assert!(cli_repo
            .get_tracked_file_by_path(pair_id, "file-after-snapshot.txt")
            .is_err());
        assert!(!pending_path.exists());
    }

    // ─── Event Log ────────────────────────────────────────────────────────────────

    #[test]
    fn test_event_log_crud() {
        let repo = make_repo();
        let entry = repo
            .create_event_log("integrity_pass", None, "Check passed", Some("details"))
            .unwrap();
        assert_eq!(entry.event_type, "integrity_pass");
        assert_eq!(entry.message, "Check passed");

        let (logs, total) = repo.list_event_logs(None, None, None, None, 1, 50).unwrap();
        assert_eq!(total, 1);
        assert_eq!(logs[0].id, entry.id);
    }

    // ─── Schedule Config ──────────────────────────────────────────────────────────

    #[test]
    fn test_schedule_config_crud() {
        let repo = make_repo();
        let cfg = repo
            .create_schedule_config("sync", Some("0 2 * * *"), None, true, None)
            .unwrap();
        assert_eq!(cfg.task_type, "sync");
        assert_eq!(cfg.cron_expr, Some("0 2 * * *".to_string()));
        assert_eq!(cfg.max_duration_seconds, None);

        let updated = repo
            .update_schedule_config(
                cfg.id,
                None,
                Some(Some(3600)),
                Some(false),
                Some(Some(7200)),
            )
            .unwrap();
        assert!(!updated.enabled);
        assert_eq!(updated.interval_seconds, Some(3600));
        assert_eq!(updated.max_duration_seconds, Some(7200));

        repo.delete_schedule_config(cfg.id).unwrap();
        assert!(repo.get_schedule_config(cfg.id).is_err());
    }

    // ─── DB Backup Config ─────────────────────────────────────────────────────────

    #[test]
    fn test_db_backup_config_crud() {
        let repo = make_repo();
        let cfg = repo
            .create_db_backup_config("/mnt/backup/", Some("backup-1"), true)
            .unwrap();
        assert_eq!(cfg.backup_path, "/mnt/backup/");
        assert_eq!(cfg.priority, 0);
        assert!(cfg.enabled);

        let updated = repo
            .update_db_backup_config(
                cfg.id,
                Some("/mnt/new-backup/"),
                Some(Some("backup-2")),
                Some(false),
            )
            .unwrap();
        assert_eq!(updated.backup_path, "/mnt/new-backup/");
        assert_eq!(updated.drive_label.as_deref(), Some("backup-2"));
        assert!(!updated.enabled);

        repo.update_db_backup_integrity_status(cfg.id, "ok", None)
            .unwrap();
        let checked = repo.get_db_backup_config(cfg.id).unwrap();
        assert_eq!(checked.last_integrity_status.as_deref(), Some("ok"));

        repo.delete_db_backup_config(cfg.id).unwrap();
        assert!(repo.get_db_backup_config(cfg.id).is_err());
    }

    #[test]
    fn test_db_backup_settings_crud() {
        let repo = make_repo();
        let defaults = repo.get_db_backup_settings().unwrap();
        assert!(!defaults.backup_enabled);
        assert!(!defaults.integrity_enabled);

        let updated = repo
            .update_db_backup_settings(Some(true), Some(3600), Some(true), Some(7200))
            .unwrap();
        assert!(updated.backup_enabled);
        assert_eq!(updated.backup_interval_seconds, 3600);
        assert!(updated.integrity_enabled);
        assert_eq!(updated.integrity_interval_seconds, 7200);

        repo.mark_db_backup_settings_backup_run().unwrap();
        repo.mark_db_backup_settings_integrity_run().unwrap();
        let marked = repo.get_db_backup_settings().unwrap();
        assert!(marked.last_backup_run.is_some());
        assert!(marked.last_integrity_run.is_some());
    }

    // ─── System Status ────────────────────────────────────────────────────────────

    #[test]
    fn test_system_status() {
        let repo = make_repo();
        let pair = repo.create_drive_pair("p", "/a", "/b").unwrap();
        let file = repo
            .create_tracked_file(pair.id, "f.txt", "h", 1, None)
            .unwrap();
        repo.update_tracked_file_mirror_status(file.id, true)
            .unwrap();

        let status = repo.get_system_status().unwrap();
        assert_eq!(status.files_tracked, 1);
        assert_eq!(status.files_mirrored, 1);
        assert_eq!(status.drive_pairs, 1);
    }
}
