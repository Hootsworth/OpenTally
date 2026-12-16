//! Crash-safe SQLite online backup, SHA-256 verification, and restore.

use crate::db::Database;
use chrono::Utc;
use common::{AppError, Result};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::pbkdf2;
use ring::rand::{SecureRandom, SystemRandom};
use rusqlite::{backup::Backup, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::Duration;

const ENC_MAGIC: &[u8; 8] = b"OTENC01\0";
const PBKDF2_ITERATIONS: u32 = 100_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub backup_path: PathBuf,
    pub manifest_path: PathBuf,
    pub sha256: String,
    pub byte_size: u64,
    pub created_at: String,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedBackupManifest {
    pub backup_path: PathBuf,
    pub manifest_path: PathBuf,
    pub encrypted: bool,
    pub kdf: String,
    pub iterations: u32,
    pub cipher: String,
    pub ciphertext_sha256: String,
    pub plaintext_sha256: String,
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

    /// Creates a PBKDF2-HMAC-SHA256 + AES-256-GCM encrypted SQLite hot backup and sidecar manifest.
    pub fn create_encrypted_backup(
        db: &Database,
        dest_path: impl AsRef<Path>,
        passphrase: &str,
    ) -> Result<EncryptedBackupManifest> {
        if passphrase.chars().count() < 8 {
            return Err(AppError::validation(
                "ERR_BACKUP_WEAK_PASSPHRASE",
                "Encryption passphrase must be at least 8 characters",
            ));
        }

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

        let tmp_plain = dest.with_extension("plain-tmp.sqlite");
        let _ = std::fs::remove_file(&tmp_plain);
        let plain_manifest = Self::create_backup(db, &tmp_plain)?;
        let plaintext = std::fs::read(&tmp_plain).map_err(|e| {
            AppError::persistence("ERR_BACKUP_TMP_READ", format!("Read temp backup: {e}"))
        })?;
        let _ = std::fs::remove_file(&tmp_plain);
        let _ = std::fs::remove_file(&plain_manifest.manifest_path);

        let rng = SystemRandom::new();
        let mut salt = [0u8; SALT_LEN];
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rng.fill(&mut salt)
            .map_err(|_| AppError::internal("ERR_RNG_SALT", "Failed generating backup salt"))?;
        rng.fill(&mut nonce_bytes)
            .map_err(|_| AppError::internal("ERR_RNG_NONCE", "Failed generating backup nonce"))?;

        let key_bytes = derive_aes_key(passphrase, &salt);
        let unbound = UnboundKey::new(&AES_256_GCM, &key_bytes).map_err(|_| {
            AppError::internal("ERR_AES_KEY", "Failed constructing AES-256-GCM key")
        })?;
        let key = LessSafeKey::new(unbound);

        let mut aad_bytes = Vec::with_capacity(ENC_MAGIC.len() + SALT_LEN + NONCE_LEN);
        aad_bytes.extend_from_slice(ENC_MAGIC);
        aad_bytes.extend_from_slice(&salt);
        aad_bytes.extend_from_slice(&nonce_bytes);

        let mut sealed = plaintext;
        key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(&aad_bytes),
            &mut sealed,
        )
        .map_err(|_| AppError::internal("ERR_AES_SEAL", "AES-256-GCM encryption failed"))?;

        let mut file_bytes = Vec::with_capacity(aad_bytes.len() + sealed.len());
        file_bytes.extend_from_slice(&aad_bytes);
        file_bytes.extend_from_slice(&sealed);

        std::fs::write(&dest, &file_bytes).map_err(|e| {
            AppError::persistence(
                "ERR_ENC_BACKUP_WRITE",
                format!("Failed writing encrypted backup: {e}"),
            )
        })?;

        let mut hasher = Sha256::new();
        hasher.update(&file_bytes);
        let ciphertext_sha256 = hex::encode(hasher.finalize());
        let byte_size = file_bytes.len() as u64;

        let manifest_path = PathBuf::from(format!("{}.manifest.json", dest.display()));
        let manifest = EncryptedBackupManifest {
            backup_path: dest,
            manifest_path: manifest_path.clone(),
            encrypted: true,
            kdf: "PBKDF2-HMAC-SHA256".to_owned(),
            iterations: PBKDF2_ITERATIONS,
            cipher: "AES-256-GCM".to_owned(),
            ciphertext_sha256,
            plaintext_sha256: plain_manifest.sha256,
            byte_size,
            created_at: Utc::now().to_rfc3339(),
            schema_version: plain_manifest.schema_version,
        };
        let manifest_json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| AppError::persistence("ERR_BACKUP_MANIFEST", e.to_string()))?;
        std::fs::write(&manifest_path, manifest_json)
            .map_err(|e| AppError::persistence("ERR_BACKUP_MANIFEST_WRITE", e.to_string()))?;

        Ok(manifest)
    }

    fn decrypt_to_plaintext(enc_path: &Path, passphrase: &str) -> Result<Vec<u8>> {
        if !enc_path.is_file() {
            return Err(AppError::not_found(
                "ERR_BACKUP_NOT_FOUND",
                "Encrypted backup file does not exist or is not a regular file",
            ));
        }
        let manifest_path = PathBuf::from(format!("{}.manifest.json", enc_path.display()));
        if manifest_path.is_file() {
            let raw = std::fs::read_to_string(&manifest_path)
                .map_err(|e| AppError::persistence("ERR_BACKUP_MANIFEST_READ", e.to_string()))?;
            if let Ok(m) = serde_json::from_str::<EncryptedBackupManifest>(&raw) {
                let actual = compute_file_sha256(enc_path)?;
                if actual != m.ciphertext_sha256 {
                    return Err(AppError::security(
                        "ERR_BACKUP_CHECKSUM_MISMATCH",
                        "Encrypted backup SHA-256 checksum does not match manifest",
                    ));
                }
            }
        }

        let raw_bytes = std::fs::read(enc_path).map_err(|e| {
            AppError::persistence("ERR_ENC_BACKUP_READ", format!("Failed reading backup: {e}"))
        })?;
        let header_len = ENC_MAGIC.len() + SALT_LEN + NONCE_LEN;
        if raw_bytes.len() <= header_len || &raw_bytes[..ENC_MAGIC.len()] != ENC_MAGIC {
            return Err(AppError::security(
                "ERR_BACKUP_INVALID_FORMAT",
                "File is not a valid openTally AES-256-GCM encrypted backup",
            ));
        }

        let salt = &raw_bytes[ENC_MAGIC.len()..ENC_MAGIC.len() + SALT_LEN];
        let nonce_slice = &raw_bytes[ENC_MAGIC.len() + SALT_LEN..header_len];
        let mut nonce_arr = [0u8; NONCE_LEN];
        nonce_arr.copy_from_slice(nonce_slice);

        let key_bytes = derive_aes_key(passphrase, salt);
        let unbound = UnboundKey::new(&AES_256_GCM, &key_bytes).map_err(|_| {
            AppError::internal("ERR_AES_KEY", "Failed constructing AES-256-GCM key")
        })?;
        let key = LessSafeKey::new(unbound);

        let mut ciphertext = raw_bytes[header_len..].to_vec();
        let plaintext = key
            .open_in_place(
                Nonce::assume_unique_for_key(nonce_arr),
                Aad::from(&raw_bytes[..header_len]),
                &mut ciphertext,
            )
            .map_err(|_| {
                AppError::security(
                    "ERR_BACKUP_DECRYPT_FAILED",
                    "Decryption failed: invalid passphrase or tampered backup",
                )
            })?;
        Ok(plaintext.to_vec())
    }

    /// Verifies an AES-256-GCM encrypted SQLite backup's manifest, tag, and SQLite integrity/FKs.
    pub fn verify_encrypted_backup(enc_path: impl AsRef<Path>, passphrase: &str) -> Result<bool> {
        let p = enc_path.as_ref();
        let plaintext = Self::decrypt_to_plaintext(p, passphrase)?;
        let tmp = p.with_extension("verify-tmp.sqlite");
        let _ = std::fs::remove_file(&tmp);
        std::fs::write(&tmp, &plaintext).map_err(|e| {
            AppError::persistence("ERR_BACKUP_TMP_WRITE", format!("Write temp verify: {e}"))
        })?;
        let check = Self::verify_sqlite_integrity(&tmp);
        let _ = std::fs::remove_file(&tmp);
        check?;
        Ok(true)
    }

    /// Decrypts, verifies integrity/FKs, and atomically restores an encrypted SQLite backup.
    pub fn verify_and_restore_encrypted(
        enc_path: impl AsRef<Path>,
        target_db_path: impl AsRef<Path>,
        passphrase: &str,
    ) -> Result<()> {
        let src = enc_path.as_ref();
        let target = target_db_path.as_ref();
        let plaintext = Self::decrypt_to_plaintext(src, passphrase)?;

        let tmp = target.with_extension("decrypt-restore.tmp");
        std::fs::write(&tmp, &plaintext).map_err(|e| {
            AppError::persistence("ERR_RESTORE_TMP_WRITE", format!("Stage decrypted DB: {e}"))
        })?;
        if let Err(e) = Self::verify_sqlite_integrity(&tmp) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }

        let _ = std::fs::remove_file(format!("{}-wal", target.display()));
        let _ = std::fs::remove_file(format!("{}-shm", target.display()));
        std::fs::rename(&tmp, target).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            AppError::persistence(
                "ERR_RESTORE_SWAP",
                format!("Failed to finalize encrypted restore: {e}"),
            )
        })?;
        Ok(())
    }
}

fn derive_aes_key(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(PBKDF2_ITERATIONS).expect("non-zero PBKDF2 iterations"),
        salt,
        passphrase.as_bytes(),
        &mut key,
    );
    key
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorkspaceRepository;
    use tempfile::TempDir;

    #[test]
    fn encrypted_backup_round_trip_and_tamper_detection() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("live.db");
        let db = Database::open(&db_path).unwrap();
        WorkspaceRepository::new(&db)
            .create_workspace("EncryptedWS", "Test workspace")
            .unwrap();

        let enc_path = dir.path().join("backup.otbak");
        assert!(BackupService::create_encrypted_backup(&db, &enc_path, "short").is_err());

        let manifest =
            BackupService::create_encrypted_backup(&db, &enc_path, "correct-horse-99").unwrap();
        assert!(manifest.encrypted);
        assert_eq!(manifest.cipher, "AES-256-GCM");
        assert!(BackupService::verify_encrypted_backup(&enc_path, "correct-horse-99").unwrap());

        // Wrong passphrase fails
        assert!(BackupService::verify_encrypted_backup(&enc_path, "wrong-passphrase").is_err());

        // Restore into a new DB path succeeds
        let restored_path = dir.path().join("restored.db");
        BackupService::verify_and_restore_encrypted(&enc_path, &restored_path, "correct-horse-99")
            .unwrap();
        let restored = Database::open(&restored_path).unwrap();
        let wss = WorkspaceRepository::new(&restored)
            .list_workspaces()
            .unwrap();
        assert_eq!(wss.len(), 1);
        assert_eq!(wss[0].name, "EncryptedWS");

        // Tamper ciphertext
        let mut tampered = std::fs::read(&enc_path).unwrap();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        std::fs::write(&enc_path, tampered).unwrap();
        assert!(BackupService::verify_encrypted_backup(&enc_path, "correct-horse-99").is_err());
    }
}
