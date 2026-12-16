use persistence::{BackupService, Database, WorkspaceRepository};
use tempfile::TempDir;

#[test]
fn migrations_enable_fk_and_block_audit_mutations() {
    let db = Database::open_in_memory().expect("open in-memory db");
    let ws_repo = WorkspaceRepository::new(&db);
    let ws = ws_repo
        .create_workspace("Test Workspace", "Unit test workspace")
        .expect("create workspace");

    // Verify foreign keys are ON
    let fk_enabled: i64 = db
        .with_conn(|c| {
            Ok(c.query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    assert_eq!(fk_enabled, 1);

    // Verify audit_events cannot be updated or deleted
    let update_err = db.with_conn(|c| {
        c.execute(
            "UPDATE audit_events SET summary = 'tampered' WHERE workspace_id = ?1",
            [ws.id.to_string()],
        )
        .map_err(|e| common::AppError::persistence("TEST", e.to_string()))
    });
    assert!(update_err.is_err());

    let delete_err = db.with_conn(|c| {
        c.execute(
            "DELETE FROM audit_events WHERE workspace_id = ?1",
            [ws.id.to_string()],
        )
        .map_err(|e| common::AppError::persistence("TEST", e.to_string()))
    });
    assert!(delete_err.is_err());
}

#[test]
fn schema_has_zero_real_columns_for_monetary_values() {
    let db = Database::open_in_memory().expect("open db");
    let real_cols: Vec<(String, String)> = db
        .with_conn(|c| {
            let mut stmt = c
                .prepare(
                    "SELECT m.name, p.name
                     FROM sqlite_master m
                     JOIN pragma_table_info(m.name) p
                     WHERE m.type = 'table' AND UPPER(p.type) = 'REAL'",
                )
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            Ok(rows)
        })
        .unwrap();
    assert!(
        real_cols.is_empty(),
        "Found prohibited REAL columns: {real_cols:?}"
    );
}

#[test]
fn backup_and_restore_preserves_data_and_verifies_checksum() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("opentally.db");
    let backup_path = dir.path().join("backup.db");

    {
        let db = Database::open(&db_path).unwrap();
        let ws_repo = WorkspaceRepository::new(&db);
        ws_repo
            .create_workspace("FY26 Client", "Restore test")
            .unwrap();
        let manifest = BackupService::create_backup(&db, &backup_path).unwrap();
        assert!(manifest.byte_size > 0);
        assert_eq!(manifest.schema_version, 1);
    }

    let restored_path = dir.path().join("restored.db");
    BackupService::verify_and_restore(&backup_path, &restored_path).unwrap();

    let restored_db = Database::open(&restored_path).unwrap();
    let workspaces = WorkspaceRepository::new(&restored_db)
        .list_workspaces()
        .unwrap();
    assert_eq!(workspaces.len(), 1);
    assert_eq!(workspaces[0].name, "FY26 Client");
}

#[test]
fn opening_a_pre_v1_database_creates_a_pre_migration_backup_and_preserves_existing_tables() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("legacy-opentally.db");

    {
        let legacy = rusqlite::Connection::open(&db_path).unwrap();
        legacy
            .execute_batch(
                "CREATE TABLE legacy_operator_notes (note TEXT NOT NULL);
                 INSERT INTO legacy_operator_notes VALUES ('retain this evidence');",
            )
            .unwrap();
    }

    let migrated = Database::open(&db_path).unwrap();
    let version: i64 = migrated
        .with_conn(|c| {
            Ok(
                c.query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                    r.get(0)
                })
                .unwrap(),
            )
        })
        .unwrap();
    assert_eq!(version, 1);
    let preserved: String = migrated
        .with_conn(|c| {
            Ok(
                c.query_row("SELECT note FROM legacy_operator_notes", [], |r| r.get(0))
                    .unwrap(),
            )
        })
        .unwrap();
    assert_eq!(preserved, "retain this evidence");

    let backups = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            name.starts_with("legacy-opentally.pre-migration-") && name.ends_with(".sqlite")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        backups.len(),
        1,
        "expected a pre-migration backup, found {backups:?}"
    );
}
