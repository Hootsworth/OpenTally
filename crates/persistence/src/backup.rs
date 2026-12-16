//! Crash-safe SQLite online backup, SHA-256 verification, and restore.

use crate::db::Database;
use chrono::Utc;
use common::{AppError, Result};
use rusqlite::{backup::Backup, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub backup_path: PathBuf,
    pub manifest_path: PathBuf,
    pub sha256: String,
    pub byte_size: u64,
    pub created_at: String,
    pub schema_version: i64,
}

pub struct BackupService;

impl BackupService {
    /// Creates an online hot backup using SQLite's native backup API and writes a SHA-256 manifest.
    pub fn create_backup(db: &Database, dest_path: impl AsRef<Path>) -> Result<BackupManifest> {
        let dest = dest_path.as_ref().to_path_buf();
        if dest.as_os_str().to_string_lossy().contains('\0') {
            return Err(AppError::security(
                "ERR_INVALID_BACKUP_PATH",
                "Backup path contains null bytes",
            ));
        }
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    AppError::persistence(
                        "ERR_BACKUP_DIR",
                        format!("Failed to create backup directory: {e}"),
                    )
                })?;
            }
        }

        let schema_version: i64 = {
            let src_conn = db.lock()?;
            let mut dst_conn = Connection::open(&dest).map_err(|e| {
                AppError::persistence(
                    "ERR_BACKUP_OPEN",
                    format!("Failed to open backup file: {e}"),
                )
            })?;
            let backup = Backup::new(&src_conn, &mut dst_conn).map_err(|e| {
                AppError::persistence(
                    "ERR_BACKUP_INIT",
                    format!("Failed to init SQLite backup: {e}"),
                )
            })?;
            backup
                .run_to_completion(64, Duration::from_millis(5), None)
                .map_err(|e| {
                    AppError::persistence("ERR_BACKUP_RUN", format!("SQLite backup failed: {e}"))
                })?;
            src_conn
                .query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0)
        };

        let sha256 = compute_file_sha256(&dest)?;
        let byte_size = dest
            .metadata()
            .map_err(|e| AppError::persistence("ERR_BACKUP_META", e.to_string()))?
            .len();

        let manifest_path = PathBuf::from(format!("{}.manifest.json", dest.display()));
        let manifest = BackupManifest {
            backup_path: dest,
            manifest_path: manifest_path.clone(),
            sha256,
            byte_size,
            created_at: Utc::now().to_rfc3339(),
            schema_version,
        };
        let manifest_json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| AppError::persistence("ERR_BACKUP_MANIFEST", e.to_string()))?;
        std::fs::write(&manifest_path, manifest_json)
            .map_err(|e| AppError::persistence("ERR_BACKUP_MANIFEST_WRITE", e.to_string()))?;

        Ok(manifest)
    }

    /// Verifies backup checksum (if manifest exists) and SQLite integrity/foreign keys, then restores into target path.
    pub fn verify_and_restore(
        backup_path: impl AsRef<Path>,
        target_db_path: impl AsRef<Path>,
    ) -> Result<()> {
        let src = backup_path.as_ref();
        let target = target_db_path.as_ref();
        if !src.is_file() {
            return Err(AppError::not_found(
                "ERR_BACKUP_NOT_FOUND",
                "Backup file does not exist or is not a regular file",
            ));
        }

        let manifest_path = PathBuf::from(format!("{}.manifest.json", src.display()));
        if manifest_path.is_file() {
            let raw = std::fs::read_to_string(&manifest_path)
                .map_err(|e| AppError::persistence("ERR_BACKUP_MANIFEST_READ", e.to_string()))?;
            let manifest: BackupManifest = serde_json::from_str(&raw)
                .map_err(|e| AppError::persistence("ERR_BACKUP_MANIFEST_PARSE", e.to_string()))?;
            let actual_hash = compute_file_sha256(src)?;
            if actual_hash != manifest.sha256 {
                return Err(AppError::security(
                    "ERR_BACKUP_CHECKSUM_MISMATCH",
                    "Backup file SHA-256 checksum does not match manifest",
                ));
            }
        }

        Self::verify_sqlite_integrity(src)?;

        let temp_target = target.with_extension("restore.tmp");
        std::fs::copy(src, &temp_target).map_err(|e| {
            AppError::persistence(
                "ERR_RESTORE_COPY",
                format!("Failed to stage restore file: {e}"),
            )
        })?;
        // Remove stale WAL/SHM files next to target before atomic replace
        let _ = std::fs::remove_file(format!("{}-wal", target.display()));
        let _ = std::fs::remove_file(format!("{}-shm", target.display()));
        std::fs::rename(&temp_target, target).map_err(|e| {
            AppError::persistence(
                "ERR_RESTORE_SWAP",
                format!("Failed to finalize restore: {e}"),
            )
        })?;

        Ok(())
    }

    /// Runs SQLite `PRAGMA integrity_check` and `PRAGMA foreign_key_check` on a backup file.
    pub fn verify_sqlite_integrity(path: impl AsRef<Path>) -> Result<()> {
        let conn = Connection::open(path.as_ref()).map_err(|e| {
            AppError::persistence("ERR_BACKUP_VERIFY_OPEN", format!("Cannot open backup: {e}"))
        })?;
        let integrity: String = conn
            .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
            .map_err(|e| AppError::persistence("ERR_BACKUP_INTEGRITY", e.to_string()))?;
        if integrity != "ok" {
            return Err(AppError::persistence(
                "ERR_BACKUP_CORRUPT",
                format!("SQLite integrity_check failed: {integrity}"),
            ));
        }

        let mut stmt = conn
            .prepare("PRAGMA foreign_key_check;")
            .map_err(|e| AppError::persistence("ERR_BACKUP_FK_PREP", e.to_string()))?;
        let fk_violations = stmt
            .query_map([], |_r| Ok(()))
            .map_err(|e| AppError::persistence("ERR_BACKUP_FK_QUERY", e.to_string()))?
            .count();
        if fk_violations > 0 {
            return Err(AppError::persistence(
                "ERR_BACKUP_FK_VIOLATION",
                format!("Backup has {fk_violations} foreign key violations"),
            ));
        }
        Ok(())
    }
}

pub fn compute_file_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(|e| {
        AppError::persistence(
            "ERR_HASH_OPEN",
            format!("Failed to open file for hashing: {e}"),
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| {
            AppError::persistence(
                "ERR_HASH_READ",
                format!("Failed to read file for hashing: {e}"),
            )
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
