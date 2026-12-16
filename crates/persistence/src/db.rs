//! Database connection management, PRAGMA configuration, and forward-only migrations.

use crate::backup::BackupService;
use chrono::Utc;
use common::{AppError, Result};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "0001_initial",
    sql: include_str!("../migrations/0001_initial.sql"),
}];

/// Thread-safe handle to a local SQLite database configured with WAL and FK enforcement.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    path: Option<PathBuf>,
}

impl Database {
    /// Opens or creates a file-backed SQLite database, backing up prior data before schema upgrades.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path_buf = path.as_ref().to_path_buf();
        if let Some(parent) = path_buf.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    AppError::persistence(
                        "ERR_DB_DIR_CREATE",
                        format!("Failed to create database directory: {e}"),
                    )
                })?;
            }
        }

        let existed_non_empty = path_buf.metadata().map(|m| m.len() > 0).unwrap_or(false);

        let conn = Connection::open(&path_buf).map_err(|e| {
            AppError::persistence(
                "ERR_DB_OPEN",
                format!("Failed to open SQLite database: {e}"),
            )
        })?;

        Self::configure_pragmas(&conn)?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: Some(path_buf.clone()),
        };

        db.run_migrations_with_backup(existed_non_empty)?;
        Ok(db)
    }

    /// Opens an isolated in-memory SQLite database (primarily for tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| {
            AppError::persistence(
                "ERR_DB_OPEN_MEM",
                format!("Failed to open in-memory DB: {e}"),
            )
        })?;
        Self::configure_pragmas(&conn)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: None,
        };
        db.run_migrations_with_backup(false)?;
        Ok(db)
    }

    fn configure_pragmas(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(|e| {
            AppError::persistence(
                "ERR_DB_PRAGMA",
                format!("Failed to set SQLite pragmas: {e}"),
            )
        })
    }

    fn run_migrations_with_backup(&self, existed_non_empty: bool) -> Result<()> {
        let pending_exists = {
            let conn = self.lock()?;
            let has_table: bool = conn
                .query_row(
                    "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type='table' AND name='schema_migrations'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::persistence("ERR_DB_MIGRATION_CHECK", e.to_string()))?;

            let current_ver: i64 = if has_table {
                conn.query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::persistence("ERR_DB_MIGRATION_VER", e.to_string()))?
            } else {
                0
            };

            MIGRATIONS.iter().any(|m| m.version > current_ver)
        };

        if existed_non_empty && pending_exists {
            if let Some(path) = &self.path {
                let backup_path = path.with_extension(format!(
                    "pre-migration-{}.sqlite",
                    Utc::now().format("%Y%m%d%H%M%S")
                ));
                BackupService::create_backup(self, &backup_path)?;
            }
        }

        let mut conn = self.lock()?;
        let has_table: bool = conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type='table' AND name='schema_migrations'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| AppError::persistence("ERR_DB_MIGRATION_CHECK", e.to_string()))?;

        let current_ver: i64 = if has_table {
            conn.query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |r| r.get(0),
            )
            .map_err(|e| AppError::persistence("ERR_DB_MIGRATION_VER", e.to_string()))?
        } else {
            0
        };

        for migration in MIGRATIONS {
            if migration.version > current_ver {
                let tx = conn.transaction().map_err(|e| {
                    AppError::persistence("ERR_DB_TX_BEGIN", format!("Begin migration failed: {e}"))
                })?;
                tx.execute_batch(migration.sql).map_err(|e| {
                    AppError::persistence(
                        "ERR_DB_MIGRATION_EXEC",
                        format!("Migration {} failed: {e}", migration.name),
                    )
                })?;
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                    params![migration.version, migration.name, Utc::now().to_rfc3339()],
                )
                .map_err(|e| {
                    AppError::persistence(
                        "ERR_DB_MIGRATION_RECORD",
                        format!("Recording migration {} failed: {e}", migration.name),
                    )
                })?;
                tx.commit().map_err(|e| {
                    AppError::persistence(
                        "ERR_DB_TX_COMMIT",
                        format!("Commit migration failed: {e}"),
                    )
                })?;
            }
        }

        Ok(())
    }

    /// Executes a closure holding the database connection mutex.
    pub fn with_conn<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = self.lock()?;
        f(&conn)
    }

    /// Executes a closure inside an immediate SQLite transaction.
    pub fn with_tx<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&rusqlite::Transaction<'_>) -> Result<T>,
    {
        let mut conn = self.lock()?;
        let tx = conn.transaction().map_err(|e| {
            AppError::persistence(
                "ERR_DB_TX_BEGIN",
                format!("Failed to start transaction: {e}"),
            )
        })?;
        let out = f(&tx)?;
        tx.commit().map_err(|e| {
            AppError::persistence(
                "ERR_DB_TX_COMMIT",
                format!("Failed to commit transaction: {e}"),
            )
        })?;
        Ok(out)
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(crate) fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| {
            AppError::persistence("ERR_DB_LOCK_POISONED", "Database connection lock poisoned")
        })
    }
}
