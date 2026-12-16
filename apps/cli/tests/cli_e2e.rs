use persistence::Database;
use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_opentally")
}

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
        .canonicalize()
        .unwrap()
}

#[test]
fn cli_presets_inspect_validate_export_diff_and_encrypted_backup() {
    // 1. presets --json
    let out = Command::new(bin_path())
        .args(["presets", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let presets: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(presets.as_array().unwrap().len(), 10);

    // 2. inspect sample_bank_hdfc.csv
    let bank_csv = fixture("fixtures/spreadsheets/sample_bank_hdfc.csv");
    let out = Command::new(bin_path())
        .args(["inspect", bank_csv.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());

    // 3. validate sample_bank_hdfc.csv --preset hdfc-bank
    let out = Command::new(bin_path())
        .args([
            "validate",
            bank_csv.to_str().unwrap(),
            "--preset",
            "hdfc-bank",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val_json["vouchers_grouped"], 5);

    // 4. export XML and CA Audit Pack .zip
    let dir = TempDir::new().unwrap();
    let xml_out = dir.path().join("hdfc.xml");
    let out = Command::new(bin_path())
        .args([
            "export",
            bank_csv.to_str().unwrap(),
            "--preset",
            "hdfc-bank",
            "--format",
            "xml",
            "--out",
            xml_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(xml_out.is_file());

    let zip_out = dir.path().join("audit_pack.zip");
    let out = Command::new(bin_path())
        .args([
            "export",
            bank_csv.to_str().unwrap(),
            "--preset",
            "hdfc-bank",
            "--format",
            "audit-pack",
            "--out",
            zip_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(zip_out.is_file());

    // 5. diff inventory CSV using template against sample_daybook_export.xml (exits 2 on ExtraInTally)
    let inv_csv = fixture("fixtures/spreadsheets/sample_inventory_invoice.csv");
    let tpl_path = dir.path().join("inv_template.json");
    let tpl_json = serde_json::json!({
        "worksheet_name": "sample_inventory_invoice.csv",
        "header_row_1based": 1,
        "headerless": false,
        "date_locale": "Dmy",
        "number_locale": "DotDecimal",
        "default_currency": "INR",
        "default_voucher_type": "Sales",
        "voucher_type_rules": [],
        "grouping_strategy": "CompositeKey",
        "grouping_keys": ["VoucherNumber", "VoucherDate"],
        "field_mappings": [
            { "target": "VoucherType", "source": { "Column": { "col_index": 0, "col_name": "VoucherType" } } },
            { "target": "VoucherDate", "source": { "Column": { "col_index": 1, "col_name": "VoucherDate" } } },
            { "target": "VoucherNumber", "source": { "Column": { "col_index": 2, "col_name": "VoucherNumber" } } },
            { "target": "PartyLedger", "source": { "Column": { "col_index": 3, "col_name": "PartyLedger" } } },
            { "target": "LedgerName", "source": { "Column": { "col_index": 4, "col_name": "LedgerName" } } },
            { "target": "DebitAmount", "source": { "Column": { "col_index": 5, "col_name": "DebitAmount" } } },
            { "target": "CreditAmount", "source": { "Column": { "col_index": 6, "col_name": "CreditAmount" } } },
            { "target": "Narration", "source": { "Column": { "col_index": 21, "col_name": "Narration" } } }
        ]
    });
    std::fs::write(&tpl_path, serde_json::to_string_pretty(&tpl_json).unwrap()).unwrap();

    let daybook = fixture("fixtures/tally-xml/sample_daybook_export.xml");
    let out = Command::new(bin_path())
        .args([
            "diff",
            inv_csv.to_str().unwrap(),
            "--template",
            tpl_path.to_str().unwrap(),
            "--tally-xml",
            daybook.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let diff_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(diff_json["matched_count"], 1);
    assert_eq!(diff_json["extra_in_tally_count"], 1);

    // 6. backup create + verify (encrypted)
    let db_path = dir.path().join("cli_test.db");
    let _db = Database::open(&db_path).unwrap();
    let enc_path = dir.path().join("cli_backup.otbak");
    let out = Command::new(bin_path())
        .args([
            "backup",
            "create",
            "--db",
            db_path.to_str().unwrap(),
            "--out",
            enc_path.to_str().unwrap(),
            "--passphrase",
            "cli-passphrase-123",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));

    let out = Command::new(bin_path())
        .args([
            "backup",
            "verify",
            "--file",
            enc_path.to_str().unwrap(),
            "--passphrase",
            "cli-passphrase-123",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
}
