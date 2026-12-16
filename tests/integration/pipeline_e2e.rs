//! End-to-end integration, crash-recovery, mock-Tally posting, and security verification suite.
//! Note: Mock HTTP transport tests validate openTally's XML serialization, chunking, and
//! reconciliation state machine deterministically — they do NOT constitute live Tally verification.

use batch::BatchState;
use chrono::NaiveDate;
use common::{CompanyId, ConnectionId, ImportJobId, MasterId, Redacted, SourceRowId, WorksheetId};
use file_export::{export_to_file, ExportFormat, ExportScope};
use grouping::{group_normalized_records, GroupingStrategy};
use ingestion::{inspect_workbook, read_worksheet_in_chunks};
use mapping::MappingSpec;
use master_data::{MasterEntity, MasterKind, MasterSource};
use normalization::normalize_rows;
use opentally_core::{CancellationToken, OpenTallyEngine};
use persistence::{
    BatchPostingRepository, Database, ImportJobRecord, ImportRepository, PostingChunkRecord,
    PostingPlanRecord, TallyConnectionRecord, WorkspaceRepository,
};
use reconciliation::{build_manual_reconciliation, ReconciliationOutcome};
use std::io::Write;
use tally_adapter::{EndpointConfig, TallyReleaseProfile};
use tally_xml::parse_import_response_xml;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use validation::{validate_vouchers, ValidationContext};

fn all_sample_masters(co: CompanyId) -> Vec<MasterEntity> {
    let items = [
        ("Acme Retail Ltd", Some("Sundry Debtors")),
        ("Sales A/c", Some("Sales Accounts")),
        ("Output CGST", Some("Duties & Taxes")),
        ("Output SGST", Some("Duties & Taxes")),
        ("Nimbus Office Supplies", Some("Sundry Creditors")),
        ("Printing & Stationery", Some("Indirect Expenses")),
        ("Input CGST", Some("Duties & Taxes")),
        ("Input SGST", Some("Duties & Taxes")),
        ("HDFC Bank Current A/c", Some("Bank Accounts")),
        ("Cash", Some("Cash-in-Hand")),
        ("Depreciation Expense", Some("Indirect Expenses")),
        ("Accumulated Depreciation", Some("Provisions")),
    ];
    items
        .into_iter()
        .map(|(name, parent)| MasterEntity {
            id: MasterId::new(),
            company_id: co,
            kind: MasterKind::Ledger,
            name: name.to_owned(),
            parent_name: parent.map(ToOwned::to_owned),
            source: MasterSource::TallySnapshot,
        })
        .collect()
}

#[tokio::test]
async fn end_to_end_v1_pipeline_mock_http_posting_reconciliation_and_restart_persistence() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("opentally.db");
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let sample_csv = repo_root.join("fixtures/spreadsheets/sample_vouchers.csv");
    let template_json =
        std::fs::read_to_string(repo_root.join("fixtures/vouchers/sample_mapping_template.json"))
            .unwrap();
    let spec: MappingSpec = serde_json::from_str(&template_json).unwrap();

    let (ws_id, batch_id, vouchers_count) = {
        let db = Database::open(&db_path).unwrap();
        let engine = OpenTallyEngine::new(db.clone());
        let ws_repo = WorkspaceRepository::new(&db);

        // 1-2. Create workspace & company
        let ws = ws_repo
            .create_workspace("Integration WS", "E2E test")
            .unwrap();
        let co = ws_repo
            .create_company_profile(
                ws.id,
                "Acme Demo",
                "Acme Demo Pvt Ltd",
                "INR",
                2,
                Some("2025-04-01"),
                Some("2026-03-31"),
            )
            .unwrap();

        // Load company masters
        let masters = all_sample_masters(co.id);
        engine.store_master_list(co.id, &masters).unwrap();

        // 3-4. Inspect & ingest file
        let (file_rec, sheets, _) = engine
            .inspect_and_register_file(ws.id, &sample_csv)
            .unwrap();
        let cancel = CancellationToken::new();
        let (mut job, report) = engine
            .ingest_worksheet(
                ws.id,
                co.id,
                &file_rec,
                &sheets[0],
                Some(1),
                &cancel,
                |_| {},
            )
            .unwrap();
        assert_eq!(report.data_rows, 16);

        // 5-12. Save template, normalize, group, validate
        let (_tpl, ver) = ImportRepository::new(&db)
            .create_mapping_template(ws.id, "Sample Sales+All", "", &template_json)
            .unwrap();
        let val_ctx = ValidationContext {
            target_company_name: co.tally_company_name.clone(),
            fiscal_year_start: NaiveDate::parse_from_str("2025-04-01", "%Y-%m-%d").ok(),
            fiscal_year_end: NaiveDate::parse_from_str("2026-03-31", "%Y-%m-%d").ok(),
            masters: masters.clone(),
            historical_vouchers: vec![],
            target_supports_inventory: false,
        };
        let (snap, val_report) = engine
            .normalize_group_and_validate(
                &mut job,
                Some(ver.id),
                &spec,
                &GroupingStrategy::default(),
                &val_ctx,
            )
            .unwrap();
        assert_eq!(snap.vouchers.len(), 6);
        assert_eq!(val_report.open_blocking_errors, 0);

        // 13-15. Create batch, approve, and export XML
        let batch = engine
            .create_and_prepare_batch(
                ws.id,
                co.id,
                Some(job.id),
                "April-2025-Batch",
                &GroupingStrategy::default(),
                &snap.vouchers,
                &val_report,
            )
            .unwrap();
        assert_eq!(batch.state, "Ready");

        let approved = engine
            .approve_batch(
                ws.id,
                batch.id,
                &val_report,
                false,
                "qa-auditor",
                "Approved",
            )
            .unwrap();
        assert_eq!(approved.state, "Approved");

        let export_path = dir.path().join("batch_export.xml");
        let exp = engine
            .export_approved_batch(
                ws.id,
                batch.id,
                &export_path,
                &co.tally_company_name,
                &[],
                &snap.vouchers,
                ExportFormat::TallyXml,
                &ExportScope::VouchersOnly,
                TallyReleaseProfile::TallyPrime1To6,
            )
            .unwrap();
        assert!(exp.byte_size > 100);
        assert_eq!(exp.record_count, 6);

        // Mock local HTTP server returning TallyPrime IMPORTRESULT
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept().await {
                    let mut req_bytes = Vec::new();
                    let mut chunk_buf = [0u8; 4096];
                    loop {
                        match stream.read(&mut chunk_buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                req_bytes.extend_from_slice(&chunk_buf[..n]);
                                if req_bytes.windows(11).any(|w| w == b"</ENVELOPE>") {
                                    break;
                                }
                            }
                        }
                    }
                    let body = "<ENVELOPE><BODY><DATA><IMPORTRESULT><CREATED>3</CREATED><ALTERED>0</ALTERED><IGNORED>0</IGNORED><ERRORS>0</ERRORS></IMPORTRESULT></DATA></BODY></ENVELOPE>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                }
            }
        });

        let conn_rec = TallyConnectionRecord {
            id: ConnectionId::new(),
            workspace_id: ws.id,
            name: "Mock Loopback".to_owned(),
            host: "127.0.0.1".to_owned(),
            port,
            use_tls: false,
            allow_lan: false,
            lan_warning_acknowledged: false,
            release_profile: "TallyPrime_1_to_6".to_owned(),
            connect_timeout_ms: 3000,
            request_timeout_ms: 5000,
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        };
        ws_repo.save_connection_profile(&conn_rec).unwrap();

        // Approve again? No, batch transitioned to Exported; create a second direct-post batch or verify Exported->Posting?
        // Wait: ARCHITECTURE.md §11 allows Approved -> Exported or Approved -> Posting.
        // Let's create a fresh Approved batch for direct posting test!
        let batch2 = engine
            .create_and_prepare_batch(
                ws.id,
                co.id,
                Some(job.id),
                "April-2025-DirectPost",
                &GroupingStrategy::default(),
                &snap.vouchers,
                &val_report,
            )
            .unwrap();
        engine
            .approve_batch(
                ws.id,
                batch2.id,
                &val_report,
                false,
                "qa-auditor",
                "Direct post",
            )
            .unwrap();

        let ep = EndpointConfig {
            host: "127.0.0.1".to_owned(),
            port,
            ..Default::default()
        };
        let (plan_id, final_state) = engine
            .post_approved_batch_xml(
                ws.id,
                batch2.id,
                conn_rec.id,
                &ep,
                &co.tally_company_name,
                &[],
                &snap.vouchers,
                3,
                &cancel,
            )
            .await
            .unwrap();
        assert_eq!(final_state, BatchState::Posted);

        let chunks = BatchPostingRepository::new(&db)
            .list_chunks_for_plan(plan_id)
            .unwrap();
        assert_eq!(chunks.len(), 2);
        assert!(chunks.iter().all(|c| c.status == "ConfirmedImported"));

        (ws.id, batch2.id, snap.vouchers.len())
    };

    // 20. Reopen DB (simulating app restart) and verify full history & audit trail remain intact
    let reopened = Database::open(&db_path).unwrap();
    let b = BatchPostingRepository::new(&reopened)
        .get_batch(batch_id)
        .unwrap()
        .unwrap();
    assert_eq!(b.state, "Posted");
    assert_eq!(b.total_vouchers, vouchers_count);

    let recs = BatchPostingRepository::new(&reopened)
        .list_reconciliations(batch_id)
        .unwrap();
    assert_eq!(recs.len(), 2);

    let audits = WorkspaceRepository::new(&reopened)
        .list_audit_events(ws_id, 50)
        .unwrap();
    assert!(audits.len() >= 4);
}

#[test]
fn crash_recovery_flags_inflight_chunks_as_uncertain_and_blocks_blind_retry() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("crash.db");

    let (ws_id, batch_id, plan_id, chunk_id) = {
        let db = Database::open(&db_path).unwrap();
        let ws_repo = WorkspaceRepository::new(&db);
        let bp_repo = BatchPostingRepository::new(&db);

        let ws = ws_repo.create_workspace("Crash WS", "").unwrap();
        let co = ws_repo
            .create_company_profile(ws.id, "Co", "Co", "INR", 2, None, None)
            .unwrap();

        let conn_rec = TallyConnectionRecord {
            id: ConnectionId::new(),
            workspace_id: ws.id,
            name: "Local".to_owned(),
            host: "127.0.0.1".to_owned(),
            port: 9000,
            use_tls: false,
            allow_lan: false,
            lan_warning_acknowledged: false,
            release_profile: "TallyPrime_1_to_6".to_owned(),
            connect_timeout_ms: 5000,
            request_timeout_ms: 30000,
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        };
        ws_repo.save_connection_profile(&conn_rec).unwrap();

        // Persist an interrupted import job in Processing
        let sf = persistence::SourceFileRecord {
            id: common::SourceFileId::new(),
            workspace_id: ws.id,
            file_name: "a.csv".to_owned(),
            canonical_path: "/tmp/a.csv".to_owned(),
            format: "CSV".to_owned(),
            sha256: "deadbeef".to_owned(),
            byte_size: 10,
            imported_at: chrono::Utc::now().to_rfc3339(),
        };
        ImportRepository::new(&db).insert_source_file(&sf).unwrap();
        let sh = persistence::SourceWorksheetRecord {
            id: WorksheetId::new(),
            source_file_id: sf.id,
            sheet_name: "a.csv".to_owned(),
            sheet_index: 0,
            total_rows: 100,
            total_cols: 4,
            detected_header_row: Some(1),
            headerless: false,
            headers_json: "[]".to_owned(),
        };
        ImportRepository::new(&db)
            .insert_worksheets(std::slice::from_ref(&sh))
            .unwrap();
        ImportRepository::new(&db)
            .upsert_import_job(&ImportJobRecord {
                id: ImportJobId::new(),
                workspace_id: ws.id,
                company_id: co.id,
                source_file_id: sf.id,
                worksheet_id: sh.id,
                mapping_version_id: None,
                stage: "Ingesting".to_owned(),
                status: "Processing".to_owned(),
                checkpoint_row: 42,
                total_rows: 100,
                skipped_rows: 0,
                error_message: None,
                created_at: chrono::Utc::now().to_rfc3339(),
                updated_at: chrono::Utc::now().to_rfc3339(),
            })
            .unwrap();

        let bid = common::BatchId::new();
        bp_repo
            .create_batch(
                &persistence::BatchRecord {
                    id: bid,
                    workspace_id: ws.id,
                    company_id: co.id,
                    import_job_id: None,
                    name: "CrashBatch".to_owned(),
                    state: "Posting".to_owned(),
                    grouping_strategy_json: "{}".to_owned(),
                    total_vouchers: 2,
                    total_debit: "100.00".to_owned(),
                    total_credit: "100.00".to_owned(),
                    currency: "INR".to_owned(),
                    created_at: chrono::Utc::now().to_rfc3339(),
                    updated_at: chrono::Utc::now().to_rfc3339(),
                },
                &[],
            )
            .unwrap();

        let pid = common::PostingPlanId::new();
        let cid = common::PostingChunkId::new();
        bp_repo
            .save_posting_plan(
                &PostingPlanRecord {
                    id: pid,
                    batch_id: bid,
                    connection_id: conn_rec.id,
                    adapter_kind: "tally-xml".to_owned(),
                    chunk_size: 10,
                    expected_voucher_count: 2,
                    expected_debit_total: "100.00".to_owned(),
                    expected_credit_total: "100.00".to_owned(),
                    created_at: chrono::Utc::now().to_rfc3339(),
                },
                &[PostingChunkRecord {
                    id: cid,
                    posting_plan_id: pid,
                    chunk_index: 0,
                    chunk_kind: "Vouchers".to_owned(),
                    item_ids_json: "[\"v1\",\"v2\"]".to_owned(),
                    payload_sha256: "abc".to_owned(),
                    payload_text: "<ENVELOPE/>".to_owned(),
                    status: "InFlight".to_owned(),
                    attempt_count: 1,
                    updated_at: chrono::Utc::now().to_rfc3339(),
                }],
            )
            .unwrap();

        (ws.id, bid, pid, cid)
    };

    let db = Database::open(&db_path).unwrap();
    let engine = OpenTallyEngine::new(db.clone());
    let summary = engine.recover_interrupted_work().unwrap();
    assert_eq!(summary.interrupted_import_jobs, 1);
    assert_eq!(summary.uncertain_posting_chunks, 1);

    let batch = BatchPostingRepository::new(&db)
        .get_batch(batch_id)
        .unwrap()
        .unwrap();
    assert_eq!(batch.state, "ReconciliationRequired");

    // Blind retry MUST be blocked!
    let retry_err = engine.retry_failed_chunk(chunk_id, plan_id).unwrap_err();
    assert_eq!(retry_err.code(), "ERR_RETRY_BLOCKED_UNCERTAIN");

    // Manual reconciliation succeeds and records audit
    let rec = build_manual_reconciliation(
        batch_id,
        Some(chunk_id),
        ReconciliationOutcome::ConfirmedImported,
        2,
        2,
        0,
        0,
        "operator",
        "Verified in Tally DayBook",
    );
    BatchPostingRepository::new(&db)
        .insert_reconciliation_result(&rec)
        .unwrap();
    let audits = WorkspaceRepository::new(&db)
        .list_audit_events(ws_id, 50)
        .unwrap();
    assert!(audits.len() >= 7);
    assert!(audits
        .iter()
        .any(|a| a.action == "import.interrupted_recovered"));
}

#[test]
fn security_controls_block_xxe_traversal_csv_injection_and_log_leaks() {
    // 1. XXE blocked
    let xxe = b"<!DOCTYPE lol [<!ENTITY x SYSTEM \"file:///etc/hosts\">]><RESPONSE><CREATED>1</CREATED></RESPONSE>";
    assert_eq!(
        parse_import_response_xml(xxe, Some(200))
            .unwrap_err()
            .code(),
        "ERR_XML_XXE_FORBIDDEN"
    );

    // 2. Path traversal blocked on export
    let bad_export = export_to_file(
        "../../escape.xml",
        "Co",
        &[],
        &[],
        ExportFormat::TallyXml,
        &ExportScope::VouchersOnly,
        TallyReleaseProfile::TallyPrime1To6,
    )
    .unwrap_err();
    assert_eq!(bad_export.code(), "ERR_EXPORT_PATH_TRAVERSAL");

    // 3. Log redaction check
    let secret = Redacted::new("Sensitive Party INR 999999.00");
    assert!(!format!("{secret:?}").contains("999999"));
    assert_eq!(format!("{secret}"), "[REDACTED]");

    // 4. Formula-injection neutralization in exported AuditCsv
    let dir = TempDir::new().unwrap();
    let csv_out = dir.path().join("safe_audit.csv");
    let v_file = dir.path().join("in.csv");
    {
        let mut f = std::fs::File::create(&v_file).unwrap();
        writeln!(
            f,
            "Date,VoucherType,VoucherNumber,PartyLedger,LedgerName,DrCr,Amount,Narration"
        )
        .unwrap();
        writeln!(
            f,
            "01/04/2025,Journal,JV-1,,=CMD|'/C calc'!A0,Dr,100.00,=HYPERLINK(\"http://evil\")"
        )
        .unwrap();
        writeln!(f, "01/04/2025,Journal,JV-1,,+Cash,Cr,100.00,+1+1").unwrap();
    }
    let insp = inspect_workbook(&v_file).unwrap();
    let mut rows = Vec::new();
    read_worksheet_in_chunks(&v_file, &insp.worksheets[0].sheet_name, Some(1), 100, |c| {
        rows.extend(c.iter().cloned().map(|r| (SourceRowId::new(), r)));
        Ok(())
    })
    .unwrap();
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let tpl: MappingSpec = serde_json::from_str(
        &std::fs::read_to_string(repo_root.join("fixtures/vouchers/sample_mapping_template.json"))
            .unwrap(),
    )
    .unwrap();
    let norm = normalize_rows(&insp.worksheets[0].sheet_name, &rows, &tpl);
    let snap = group_normalized_records(
        CompanyId::new(),
        ImportJobId::new(),
        &Default::default(),
        &norm,
        &GroupingStrategy::default(),
    )
    .unwrap();
    assert!(validate_vouchers(&snap.vouchers, &ValidationContext::default()).error_count > 0);
    export_to_file(
        &csv_out,
        "Test Co",
        &[],
        &snap.vouchers,
        ExportFormat::AuditCsv,
        &ExportScope::VouchersOnly,
        TallyReleaseProfile::TallyPrime1To6,
    )
    .unwrap();
    let exported = std::fs::read_to_string(&csv_out).unwrap();
    assert!(exported.contains("'=CMD|'/C calc'!A0"));
    assert!(exported.contains("'=HYPERLINK("));
    assert!(exported.contains("'+Cash"));
}
