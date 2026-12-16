pub mod commands;

use accounting::CanonicalVoucher;
use common::ImportJobId;
use opentally_core::{CancellationToken, OpenTallyEngine};
use persistence::Database;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::Manager;

pub type UndoRedoStacks = (Vec<Vec<CanonicalVoucher>>, Vec<Vec<CanonicalVoucher>>);

pub struct AppState {
    pub engine: Arc<OpenTallyEngine>,
    pub db_path: PathBuf,
    pub active_cancellations: Mutex<HashMap<String, CancellationToken>>,
    pub undo_history: Mutex<HashMap<ImportJobId, UndoRedoStacks>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed resolving app data dir: {e}"))?;
            let db_path = data_dir.join("opentally.db");
            let db = Database::open(&db_path)
                .map_err(|e| format!("Failed opening SQLite database: {e}"))?;
            let engine = Arc::new(OpenTallyEngine::new(db));
            if let Ok(rec) = engine.recover_interrupted_work() {
                if rec.interrupted_import_jobs > 0 || rec.uncertain_posting_chunks > 0 {
                    tracing::warn!(
                        interrupted_jobs = rec.interrupted_import_jobs,
                        uncertain_chunks = rec.uncertain_posting_chunks,
                        "Startup crash recovery flagged interrupted work"
                    );
                }
            }
            app.manage(AppState {
                engine,
                db_path,
                active_cancellations: Mutex::new(HashMap::new()),
                undo_history: Mutex::new(HashMap::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::workspace_list,
            commands::workspace_create,
            commands::workspace_list_companies,
            commands::workspace_create_company,
            commands::workspace_company_summaries,
            commands::source_file_inspect,
            commands::import_ingest_worksheet,
            commands::source_file_list_rows,
            commands::mapping_save_template,
            commands::mapping_list_templates,
            commands::presets_list,
            commands::template_export_portable,
            commands::template_import_portable,
            commands::bank_apply_narration_rules,
            commands::bank_verify_running_balance,
            commands::import_run_pipeline,
            commands::voucher_list_for_job,
            commands::voucher_update_inline,
            commands::voucher_bulk_edit,
            commands::voucher_undo,
            commands::voucher_redo,
            commands::grouping_split_voucher,
            commands::grouping_merge_vouchers,
            commands::validation_list_issues,
            commands::validation_resolve_issue,
            commands::validation_bulk_acknowledge_warnings,
            commands::operation_cancel,
            commands::tally_translate_line_errors,
            commands::master_list,
            commands::master_import_csv,
            commands::master_analyze_job_ledgers,
            commands::master_approve_mapping,
            commands::batch_create,
            commands::batch_list,
            commands::batch_approve,
            commands::batch_export,
            commands::batch_export_audit_pack,
            commands::gst_generate_gstr1_report,
            commands::gst_reconcile_gstr2b_csv,
            commands::tally_connection_list,
            commands::tally_connection_save,
            commands::tally_connection_test,
            commands::tally_connection_fetch_masters,
            commands::posting_start,
            commands::posting_list_chunks,
            commands::posting_retry_chunk,
            commands::reconciliation_list,
            commands::reconciliation_record_manual,
            commands::reconciliation_create_reversal,
            commands::reconciliation_two_way_diff_xml,
            commands::reconciliation_cross_batch_duplicates,
            commands::audit_list,
            commands::backup_create,
            commands::backup_verify,
            commands::backup_create_encrypted,
            commands::backup_verify_encrypted,
        ])
        .run(tauri::generate_context!())
        .expect("error while running openTally desktop application");
}
