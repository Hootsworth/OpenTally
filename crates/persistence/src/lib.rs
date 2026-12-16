//! SQLite persistence layer with versioned migrations, WAL mode, foreign keys,
//! append-only audit log enforcement, and verified online backups.

pub mod backup;
pub mod db;
pub mod models;
pub mod repositories;

pub use backup::{BackupManifest, BackupService, EncryptedBackupManifest};
pub use db::Database;
pub use models::*;
pub use repositories::*;
