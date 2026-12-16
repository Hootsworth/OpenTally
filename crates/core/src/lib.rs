//! Application core orchestrating use cases across domain, persistence, and Tally adapters
//! with bounded concurrency, cancellation tokens, stage checkpoints, and crash recovery.

use accounting::{CanonicalVoucher, ValidationState};
use batch::{verify_approval_eligibility, BatchState};
use chrono::Utc;
use common::{
    AppError, BatchId, CompanyId, ConnectionId, CurrencyCode, ExportArtifactId, ImportJobId,
    MappingVersionId, Money, PostingAttemptId, PostingChunkId, PostingPlanId, Result, SourceFileId,
    SourceRowId, WorksheetId, WorkspaceId,
};
use file_export::{export_to_file, ExportFormat, ExportResult, ExportScope};
use grouping::{group_normalized_records, GroupingSnapshot, GroupingStrategy};
use ingestion::{inspect_workbook, read_worksheet_in_chunks, IngestionReport, WorkbookInspection};
use mapping::MappingSpec;
use master_data::{MasterEntity, MasterKind, MasterSource};
use normalization::normalize_rows;
use persistence::{
    BatchPostingRepository, BatchRecord, Database, ExportArtifactRecord, ImportJobRecord,
    ImportRepository, MasterRecord, PostingAttemptRecord, PostingChunkRecord, SourceFileRecord,
    SourceRowRecord, SourceWorksheetRecord, ValidationIssueRecord, VoucherRecord,
    WorkspaceRepository,
};
use reconciliation::{
    build_manual_reconciliation, build_posting_plan, reconcile_chunk_response, ChunkStatus,
    ReconciliationOutcome,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tally_adapter::{EndpointConfig, ResponseOutcomeKind, TallyAdapter, TallyReleaseProfile};
use tally_json::TallyJsonAdapter;
use tally_xml::TallyXmlAdapter;
use tokio::sync::Semaphore;
use validation::{
    validate_vouchers, ResolutionStatus, Severity, ValidationContext, ValidationReport,
};

#[derive(Clone)]
pub struct ProgressEvent {
    pub job_id: String,
    pub stage: String,
    pub processed: usize,
    pub total: usize,
    pub message: String,
}

#[derive(Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecoverySummary {
    pub interrupted_import_jobs: usize,
    pub uncertain_posting_chunks: usize,
}

pub struct OpenTallyEngine {
    pub db: Database,
    xml_adapter: TallyXmlAdapter,
    json_adapter: TallyJsonAdapter,
    worker_semaphore: Arc<Semaphore>,
}

impl OpenTallyEngine {
    #[must_use]
    pub fn new(db: Database) -> Self {
        Self {
            db,
            xml_adapter: TallyXmlAdapter::new(),
            json_adapter: TallyJsonAdapter::new(),
            worker_semaphore: Arc::new(Semaphore::new(4)),
        }
    }

    /// Startup crash recovery: detects interrupted import jobs and transitions any `InFlight`
    /// posting chunks to `OutcomeUncertain` so they can never be retried blindly.
    pub fn recover_interrupted_work(&self) -> Result<RecoverySummary> {
        let imp_repo = ImportRepository::new(&self.db);
        let bp_repo = BatchPostingRepository::new(&self.db);

        let interrupted_jobs = imp_repo.list_interrupted_import_jobs()?;
        let interrupted_count = interrupted_jobs.len();
        for mut job in interrupted_jobs {
            job.status = "Interrupted".to_owned();
            job.error_message = Some(format!(
                "Process terminated during stage '{}'; recoverable from checkpoint row {}",
                job.stage, job.checkpoint_row
            ));
            job.updated_at = Utc::now().to_rfc3339();
            imp_repo.upsert_import_job(&job)?;
            WorkspaceRepository::new(&self.db).append_audit_event(
                job.workspace_id,
                "import_job",
                &job.id.to_string(),
                "import.interrupted_recovered",
                "system",
                "Marked interrupted import job for safe recovery",
                "{}",
            )?;
        }

        let uncertain_chunks = bp_repo.mark_inflight_chunks_uncertain()?;
        if uncertain_chunks > 0 {
            let workspaces = WorkspaceRepository::new(&self.db).list_workspaces()?;
            for ws in workspaces {
                for b in bp_repo.list_batches(ws.id)? {
                    if b.state == BatchState::Posting.as_str() {
                        bp_repo.update_batch_state(
                            ws.id,
                            b.id,
                            BatchState::OutcomeUncertain.as_str(),
                            "system",
                            "Process restarted while posting was in-flight; marked OutcomeUncertain",
                        )?;
                        bp_repo.update_batch_state(
                            ws.id,
                            b.id,
                            BatchState::ReconciliationRequired.as_str(),
                            "system",
                            "Reconciliation required before any retry",
                        )?;
                    }
                }
            }
        }

        Ok(RecoverySummary {
            interrupted_import_jobs: interrupted_count,
            uncertain_posting_chunks: uncertain_chunks,
        })
    }

    pub fn inspect_and_register_file(
        &self,
        workspace_id: WorkspaceId,
        path: impl AsRef<Path>,
    ) -> Result<(
        SourceFileRecord,
        Vec<SourceWorksheetRecord>,
        WorkbookInspection,
    )> {
        let inspection = inspect_workbook(path)?;
        let now = Utc::now().to_rfc3339();
        let file_id = SourceFileId::new();
        let file_rec = SourceFileRecord {
            id: file_id,
            workspace_id,
            file_name: inspection.file_name.clone(),
            canonical_path: inspection.canonical_path.clone(),
            format: inspection.format.as_str().to_owned(),
            sha256: inspection.sha256.clone(),
            byte_size: inspection.byte_size,
            imported_at: now,
        };

        let sheets: Vec<SourceWorksheetRecord> = inspection
            .worksheets
            .iter()
            .map(|w| SourceWorksheetRecord {
                id: WorksheetId::new(),
                source_file_id: file_id,
                sheet_name: w.sheet_name.clone(),
                sheet_index: w.sheet_index,
                total_rows: w.total_rows,
                total_cols: w.total_cols,
                detected_header_row: w.detected_header_row,
                headerless: w.detected_header_row.is_none(),
                headers_json: serde_json::to_string(&w.preview_headers)
                    .unwrap_or_else(|_| "[]".to_owned()),
            })
            .collect();

        let repo = ImportRepository::new(&self.db);
        repo.insert_source_file(&file_rec)?;
        repo.insert_worksheets(&sheets)?;

        WorkspaceRepository::new(&self.db).append_audit_event(
            workspace_id,
            "source_file",
            &file_id.to_string(),
            "source_file.inspected",
            "operator",
            &format!(
                "Registered source file '{}' ({} sheets)",
                file_rec.file_name,
                sheets.len()
            ),
            "{}",
        )?;

        Ok((file_rec, sheets, inspection))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ingest_worksheet(
        &self,
        workspace_id: WorkspaceId,
        company_id: CompanyId,
        file_rec: &SourceFileRecord,
        worksheet: &SourceWorksheetRecord,
        header_row_1based: Option<usize>,
        cancel: &CancellationToken,
        mut on_progress: impl FnMut(ProgressEvent),
    ) -> Result<(ImportJobRecord, IngestionReport)> {
        let _permit = self.worker_semaphore.try_acquire().map_err(|_| {
            AppError::internal("ERR_WORKER_BUSY", "Ingestion worker pool saturated")
        })?;

        let now = Utc::now().to_rfc3339();
        let mut job = ImportJobRecord {
            id: ImportJobId::new(),
            workspace_id,
            company_id,
            source_file_id: file_rec.id,
            worksheet_id: worksheet.id,
            mapping_version_id: None,
            stage: "Ingesting".to_owned(),
            status: "Processing".to_owned(),
            checkpoint_row: 0,
            total_rows: worksheet.total_rows,
            skipped_rows: 0,
            error_message: None,
            created_at: now.clone(),
            updated_at: now,
        };

        let imp_repo = ImportRepository::new(&self.db);
        imp_repo.upsert_import_job(&job)?;

        let mut processed = 0usize;
        let report = read_worksheet_in_chunks(
            &file_rec.canonical_path,
            &worksheet.sheet_name,
            header_row_1based,
            500,
            |chunk| {
                if cancel.is_cancelled() {
                    return Err(AppError::cancelled("Ingestion cancelled by user"));
                }
                let db_rows: Vec<SourceRowRecord> = chunk
                    .iter()
                    .map(|r| SourceRowRecord {
                        id: SourceRowId::new(),
                        worksheet_id: worksheet.id,
                        row_number: r.row_number,
                        status: format!("{:?}", r.status),
                        cells_json: serde_json::to_string(&r.cells)
                            .unwrap_or_else(|_| "[]".to_owned()),
                        diagnostics_json: serde_json::to_string(&r.diagnostics)
                            .unwrap_or_else(|_| "[]".to_owned()),
                    })
                    .collect();

                imp_repo.insert_source_rows_chunk(&db_rows)?;
                processed += chunk.len();
                job.checkpoint_row = chunk.last().map(|r| r.row_number).unwrap_or(processed);
                job.updated_at = Utc::now().to_rfc3339();
                imp_repo.upsert_import_job(&job)?;

                on_progress(ProgressEvent {
                    job_id: job.id.to_string(),
                    stage: "Ingesting".to_owned(),
                    processed,
                    total: worksheet.total_rows.max(processed),
                    message: format!("Parsed {processed} rows"),
                });
                Ok(())
            },
        );

        match report {
            Ok(rep) => {
                job.stage = "Ingested".to_owned();
                job.status = "Completed".to_owned();
                job.total_rows = rep.total_rows;
                job.skipped_rows = rep.blank_rows + rep.malformed_rows;
                job.updated_at = Utc::now().to_rfc3339();
                imp_repo.upsert_import_job(&job)?;
                Ok((job, rep))
            }
            Err(e) => {
                job.status = if e.code() == "ERR_CANCELLED" {
                    "Cancelled".to_owned()
                } else {
                    "Failed".to_owned()
                };
                job.error_message = Some(e.message().to_owned());
                job.updated_at = Utc::now().to_rfc3339();
                let _ = imp_repo.upsert_import_job(&job);
                Err(e)
            }
        }
    }

    pub fn normalize_group_and_validate(
        &self,
        job: &mut ImportJobRecord,
        mapping_version_id: Option<MappingVersionId>,
        spec: &MappingSpec,
        strategy: &GroupingStrategy,
        val_ctx: &ValidationContext,
    ) -> Result<(GroupingSnapshot, ValidationReport)> {
        let imp_repo = ImportRepository::new(&self.db);
        let company = WorkspaceRepository::new(&self.db)
            .get_company(job.company_id)?
            .ok_or_else(|| AppError::not_found("ERR_COMPANY_NOT_FOUND", "Company not found"))?;

        let currency = CurrencyCode::new(&company.default_currency, company.currency_scale)?;

        // Load source rows in pages
        let mut parsed_pairs = Vec::new();
        let mut offset = 0usize;
        let page = 2000usize;
        loop {
            let rows = imp_repo.list_source_rows(job.worksheet_id, offset, page)?;
            if rows.is_empty() {
                break;
            }
            offset += rows.len();
            for r in rows {
                let status = match r.status.as_str() {
                    "Data" => ingestion::RowStatus::Data,
                    "Blank" => ingestion::RowStatus::Blank,
                    "Header" => ingestion::RowStatus::Header,
                    _ => ingestion::RowStatus::Malformed,
                };
                let cells: Vec<ingestion::CellValue> =
                    serde_json::from_str(&r.cells_json).unwrap_or_default();
                let diagnostics: Vec<ingestion::CellDiagnostic> =
                    serde_json::from_str(&r.diagnostics_json).unwrap_or_default();
                parsed_pairs.push((
                    r.id,
                    ingestion::ParsedRow {
                        row_number: r.row_number,
                        status,
                        cells,
                        diagnostics,
                    },
                ));
            }
        }

        let normalized = normalize_rows(&spec.worksheet_name, &parsed_pairs, spec);
        let mut snapshot =
            group_normalized_records(job.company_id, job.id, &currency, &normalized, strategy)?;
        let report = validate_vouchers(&snapshot.vouchers, val_ctx);

        let now = Utc::now().to_rfc3339();
        let mut voucher_records = Vec::with_capacity(snapshot.vouchers.len());
        let mut source_links = Vec::new();
        for v in &mut snapshot.vouchers {
            let v_issues: Vec<_> = report
                .issues
                .iter()
                .filter(|i| i.voucher_id == Some(v.id))
                .collect();
            v.validation_state = if v_issues.iter().any(|i| i.severity == Severity::Error) {
                ValidationState::HasErrors
            } else if v_issues.iter().any(|i| i.severity == Severity::Warning) {
                ValidationState::HasWarningsOnly
            } else {
                ValidationState::Valid
            };

            for (idx, rid) in v.provenance.source_row_ids.iter().enumerate() {
                let rnum = v.provenance.row_numbers.get(idx).copied().unwrap_or(0);
                source_links.push((v.id, *rid, rnum));
            }

            voucher_records.push(VoucherRecord {
                id: v.id,
                batch_id: None,
                import_job_id: job.id,
                company_id: job.company_id,
                voucher_type: v.voucher_type.as_str().to_owned(),
                voucher_number: v.voucher_number.clone(),
                reference: v.reference.clone(),
                voucher_date: v.voucher_date.format("%Y-%m-%d").to_string(),
                party_ledger_name: v.party_ledger.as_ref().map(|p| p.ledger_name.clone()),
                narration: v.narration.clone(),
                currency: v.currency.as_str().to_owned(),
                currency_scale: v.currency.scale(),
                grouping_key: v.grouping_key.clone(),
                grouping_explanation: v.grouping_explanation.clone(),
                validation_state: format!("{:?}", v.validation_state),
                posting_state: format!("{:?}", v.posting_state),
                payload_json: serde_json::to_string(v)
                    .map_err(|e| AppError::internal("ERR_VCH_JSON", e.to_string()))?,
                created_at: now.clone(),
                updated_at: now.clone(),
            });
        }

        imp_repo.upsert_vouchers(&voucher_records, &source_links)?;

        let db_issues: Vec<ValidationIssueRecord> = report
            .issues
            .iter()
            .map(|i| ValidationIssueRecord {
                id: i.id,
                import_job_id: job.id,
                voucher_id: i.voucher_id,
                source_row_id: i.source_row_id,
                cell_ref: i.cell_ref.clone(),
                field_path: i.field_path.clone(),
                code: i.code.clone(),
                severity: format!("{:?}", i.severity),
                message: i.message.clone(),
                rule_id: i.rule_id.clone(),
                rule_version: i.rule_version.clone(),
                suggested_action: i.suggested_action.clone(),
                resolution_status: format!("{:?}", i.resolution_status),
                created_at: now.clone(),
            })
            .collect();
        imp_repo.replace_validation_issues(job.id, &db_issues)?;

        job.mapping_version_id = mapping_version_id;
        job.stage = "Validated".to_owned();
        job.status = "Completed".to_owned();
        job.updated_at = now;
        imp_repo.upsert_import_job(job)?;

        Ok((snapshot, report))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_and_prepare_batch(
        &self,
        workspace_id: WorkspaceId,
        company_id: CompanyId,
        import_job_id: Option<ImportJobId>,
        name: &str,
        strategy: &GroupingStrategy,
        vouchers: &[CanonicalVoucher],
        report: &ValidationReport,
    ) -> Result<BatchRecord> {
        let bp_repo = BatchPostingRepository::new(&self.db);
        let currency = vouchers
            .first()
            .map(|v| v.currency.clone())
            .unwrap_or_default();
        let mut total_dr = Money::zero(currency.clone());
        let mut total_cr = Money::zero(currency.clone());
        let mut voucher_ids = Vec::with_capacity(vouchers.len());
        for v in vouchers {
            total_dr = total_dr.checked_add(&v.total_debits()?)?;
            total_cr = total_cr.checked_add(&v.total_credits()?)?;
            voucher_ids.push(v.id);
        }

        let now = Utc::now().to_rfc3339();
        let initial_state = if report.open_blocking_errors == 0 && report.open_warnings == 0 {
            BatchState::Ready
        } else {
            BatchState::NeedsReview
        };

        let batch = BatchRecord {
            id: BatchId::new(),
            workspace_id,
            company_id,
            import_job_id,
            name: name.trim().to_owned(),
            state: BatchState::Draft.as_str().to_owned(),
            grouping_strategy_json: serde_json::to_string(strategy)
                .unwrap_or_else(|_| "{}".to_owned()),
            total_vouchers: vouchers.len(),
            total_debit: total_dr.to_canonical_string(),
            total_credit: total_cr.to_canonical_string(),
            currency: currency.as_str().to_owned(),
            created_at: now.clone(),
            updated_at: now,
        };
        bp_repo.create_batch(&batch, &voucher_ids)?;

        // Walk valid state transitions Draft -> Processing -> NeedsReview (-> Ready if clean)
        bp_repo.update_batch_state(
            workspace_id,
            batch.id,
            BatchState::Processing.as_str(),
            "system",
            "Batch validation processing",
        )?;
        bp_repo.update_batch_state(
            workspace_id,
            batch.id,
            BatchState::NeedsReview.as_str(),
            "system",
            "Batch ready for operator review",
        )?;
        if initial_state == BatchState::Ready {
            bp_repo.update_batch_state(
                workspace_id,
                batch.id,
                BatchState::Ready.as_str(),
                "system",
                "Zero open blocking errors or unacknowledged warnings",
            )?;
        }

        bp_repo.get_batch(batch.id)?.ok_or_else(|| {
            AppError::persistence("ERR_BATCH_MISSING", "Batch vanished after creation")
        })
    }

    pub fn approve_batch(
        &self,
        workspace_id: WorkspaceId,
        batch_id: BatchId,
        report: &ValidationReport,
        warnings_acknowledged: bool,
        approved_by: &str,
        notes: &str,
    ) -> Result<BatchRecord> {
        let bp_repo = BatchPostingRepository::new(&self.db);
        let batch = bp_repo
            .get_batch(batch_id)?
            .ok_or_else(|| AppError::not_found("ERR_BATCH_NOT_FOUND", "Batch not found"))?;
        let state = BatchState::parse(&batch.state)?;
        verify_approval_eligibility(state, report, warnings_acknowledged)?;

        bp_repo.record_batch_approval(
            workspace_id,
            batch_id,
            approved_by,
            warnings_acknowledged,
            notes,
        )?;
        bp_repo.get_batch(batch_id)?.ok_or_else(|| {
            AppError::persistence("ERR_BATCH_MISSING", "Batch missing after approval")
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn export_approved_batch(
        &self,
        workspace_id: WorkspaceId,
        batch_id: BatchId,
        dest_path: impl AsRef<Path>,
        company_name: &str,
        masters: &[MasterEntity],
        vouchers: &[CanonicalVoucher],
        format: ExportFormat,
        scope: &ExportScope,
        profile: TallyReleaseProfile,
    ) -> Result<ExportResult> {
        let bp_repo = BatchPostingRepository::new(&self.db);
        let batch = bp_repo
            .get_batch(batch_id)?
            .ok_or_else(|| AppError::not_found("ERR_BATCH_NOT_FOUND", "Batch not found"))?;
        let state = BatchState::parse(&batch.state)?;
        if state != BatchState::Approved && state != BatchState::Exported {
            return Err(AppError::batch_state(
                "ERR_EXPORT_REQUIRES_APPROVAL",
                "Batch must be Approved before exporting",
            ));
        }

        let res = export_to_file(
            dest_path,
            company_name,
            masters,
            vouchers,
            format,
            scope,
            profile,
        )?;

        bp_repo.insert_export_artifact(&ExportArtifactRecord {
            id: ExportArtifactId::new(),
            batch_id,
            format: format!("{format:?}"),
            scope: format!("{scope:?}"),
            file_path: res.file_path.clone(),
            sha256: res.sha256.clone(),
            record_count: res.record_count,
            created_at: Utc::now().to_rfc3339(),
        })?;

        if state == BatchState::Approved {
            bp_repo.update_batch_state(
                workspace_id,
                batch_id,
                BatchState::Exported.as_str(),
                "operator",
                &format!("Exported {:?} file (sha256={})", format, res.sha256),
            )?;
        }

        Ok(res)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn post_approved_batch_xml(
        &self,
        workspace_id: WorkspaceId,
        batch_id: BatchId,
        connection_id: ConnectionId,
        cfg: &EndpointConfig,
        company_name: &str,
        masters: &[MasterEntity],
        vouchers: &[CanonicalVoucher],
        chunk_size: usize,
        cancel: &CancellationToken,
    ) -> Result<(PostingPlanId, BatchState)> {
        cfg.validate()?;
        let bp_repo = BatchPostingRepository::new(&self.db);
        let batch = bp_repo
            .get_batch(batch_id)?
            .ok_or_else(|| AppError::not_found("ERR_BATCH_NOT_FOUND", "Batch not found"))?;
        let state = BatchState::parse(&batch.state)?;
        if state != BatchState::Approved && state != BatchState::PartiallyPosted {
            return Err(AppError::batch_state(
                "ERR_POST_REQUIRES_APPROVAL",
                format!(
                    "Batch must be Approved or PartiallyPosted before posting (current: {})",
                    state.as_str()
                ),
            ));
        }

        let (plan, chunks) = build_posting_plan(
            batch_id,
            connection_id,
            company_name,
            &self.xml_adapter,
            cfg.release_profile,
            masters,
            vouchers,
            chunk_size,
        )?;
        bp_repo.save_posting_plan(&plan, &chunks)?;
        bp_repo.update_batch_state(
            workspace_id,
            batch_id,
            BatchState::Posting.as_str(),
            "operator",
            &format!(
                "Started chunked XML posting plan {} ({} chunks)",
                plan.id,
                chunks.len()
            ),
        )?;

        let mut any_confirmed = false;
        let mut any_rejected = false;
        let mut any_uncertain = false;

        for chunk in chunks {
            if cancel.is_cancelled() {
                any_uncertain = true;
                break;
            }
            let item_ids: Vec<String> =
                serde_json::from_str(&chunk.item_ids_json).unwrap_or_default();
            let expected_count = item_ids.len();

            bp_repo.update_chunk_status(chunk.id, ChunkStatus::InFlight.as_str(), 1)?;
            let started_at = Utc::now().to_rfc3339();
            let payload = tally_adapter::PreparedPayload {
                format: tally_adapter::AdapterFormat::Xml,
                content_type: "text/xml;charset=utf-8".to_owned(),
                body: chunk.payload_text.clone(),
                sha256: chunk.payload_sha256.clone(),
                record_count: expected_count,
            };

            match self
                .xml_adapter
                .submit_payload(cfg, company_name, &payload)
                .await
            {
                Ok(summary) => {
                    let (chunk_status, rec) =
                        reconcile_chunk_response(batch_id, chunk.id, expected_count, &summary);
                    bp_repo.insert_posting_attempt(&PostingAttemptRecord {
                        id: PostingAttemptId::new(),
                        chunk_id: chunk.id,
                        attempt_number: 1,
                        http_status: summary.http_status,
                        transport_outcome: format!("{:?}", summary.outcome_kind),
                        parsed_created: summary.created,
                        parsed_altered: summary.altered,
                        parsed_ignored: summary.ignored,
                        parsed_errors: summary.errors,
                        line_errors_json: serde_json::to_string(&summary.line_errors)
                            .unwrap_or_else(|_| "[]".to_owned()),
                        response_sha256: Some(summary.raw_sha256),
                        started_at,
                        finished_at: Some(Utc::now().to_rfc3339()),
                    })?;
                    bp_repo.update_chunk_status(chunk.id, chunk_status.as_str(), 1)?;
                    bp_repo.insert_reconciliation_result(&rec)?;

                    match chunk_status {
                        ChunkStatus::ConfirmedImported => any_confirmed = true,
                        ChunkStatus::ConfirmedRejected => any_rejected = true,
                        ChunkStatus::PartiallyImported => {
                            any_confirmed = true;
                            any_rejected = true;
                        }
                        ChunkStatus::IgnoredOrAltered => {
                            any_confirmed = true;
                        }
                        ChunkStatus::OutcomeUncertain | ChunkStatus::ManualVerificationRequired => {
                            any_uncertain = true;
                        }
                        _ => {}
                    }
                }
                Err(e) => {
                    // Connect errors happen before delivery; timeouts/read failures are uncertain!
                    let is_pre_connect = e.code() == "ERR_TALLY_HTTP_CONNECT";
                    let chunk_status = if is_pre_connect {
                        any_rejected = true;
                        ChunkStatus::ConnectFailed
                    } else {
                        any_uncertain = true;
                        ChunkStatus::OutcomeUncertain
                    };
                    bp_repo.insert_posting_attempt(&PostingAttemptRecord {
                        id: PostingAttemptId::new(),
                        chunk_id: chunk.id,
                        attempt_number: 1,
                        http_status: None,
                        transport_outcome: e.code().to_owned(),
                        parsed_created: 0,
                        parsed_altered: 0,
                        parsed_ignored: 0,
                        parsed_errors: 0,
                        line_errors_json: serde_json::to_string(&vec![e.message()])
                            .unwrap_or_else(|_| "[]".to_owned()),
                        response_sha256: None,
                        started_at,
                        finished_at: Some(Utc::now().to_rfc3339()),
                    })?;
                    bp_repo.update_chunk_status(chunk.id, chunk_status.as_str(), 1)?;

                    if !is_pre_connect {
                        let rec = build_manual_reconciliation(
                            batch_id,
                            Some(chunk.id),
                            ReconciliationOutcome::OutcomeUncertain,
                            expected_count,
                            0,
                            0,
                            0,
                            "system",
                            e.message(),
                        );
                        bp_repo.insert_reconciliation_result(&rec)?;
                    }
                }
            }
        }

        let final_state = if any_uncertain {
            bp_repo.update_batch_state(
                workspace_id,
                batch_id,
                BatchState::OutcomeUncertain.as_str(),
                "system",
                "One or more posting chunks had uncertain outcomes",
            )?;
            bp_repo.update_batch_state(
                workspace_id,
                batch_id,
                BatchState::ReconciliationRequired.as_str(),
                "system",
                "Reconciliation required before retrying uncertain chunks",
            )?;
            BatchState::ReconciliationRequired
        } else if any_confirmed && !any_rejected {
            bp_repo.update_batch_state(
                workspace_id,
                batch_id,
                BatchState::Posted.as_str(),
                "system",
                "All posting chunks confirmed imported",
            )?;
            BatchState::Posted
        } else if any_confirmed && any_rejected {
            bp_repo.update_batch_state(
                workspace_id,
                batch_id,
                BatchState::PartiallyPosted.as_str(),
                "system",
                "Some chunks succeeded while others were cleanly rejected",
            )?;
            BatchState::PartiallyPosted
        } else {
            bp_repo.update_batch_state(
                workspace_id,
                batch_id,
                BatchState::Failed.as_str(),
                "system",
                "All posting chunks rejected or failed prior to delivery",
            )?;
            BatchState::Failed
        };

        Ok((plan.id, final_state))
    }

    pub fn retry_failed_chunk(
        &self,
        chunk_id: PostingChunkId,
        plan_id: PostingPlanId,
    ) -> Result<PostingChunkRecord> {
        let bp_repo = BatchPostingRepository::new(&self.db);
        let chunks = bp_repo.list_chunks_for_plan(plan_id)?;
        let chunk = chunks
            .into_iter()
            .find(|c| c.id == chunk_id)
            .ok_or_else(|| AppError::not_found("ERR_CHUNK_NOT_FOUND", "Posting chunk not found"))?;
        let status = ChunkStatus::parse(&chunk.status)?;
        if !status.can_safe_retry() {
            return Err(AppError::reconciliation(
                "ERR_RETRY_BLOCKED_UNCERTAIN",
                format!(
                    "Chunk {} is in state '{}'; uncertain or already-imported chunks cannot be blindly retried without reconciliation",
                    chunk_id, chunk.status
                ),
            ));
        }
        Ok(chunk)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn store_master_list(&self, company_id: CompanyId, masters: &[MasterEntity]) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let recs: Vec<MasterRecord> = masters
            .iter()
            .map(|m| MasterRecord {
                id: m.id,
                company_id,
                kind: m.kind.as_str().to_owned(),
                name: m.name.clone(),
                parent_name: m.parent_name.clone(),
                source: format!("{:?}", m.source),
                status: "Active".to_owned(),
                metadata_json: "{}".to_owned(),
                updated_at: now.clone(),
            })
            .collect();
        ImportRepository::new(&self.db).upsert_masters(&recs)
    }

    pub fn load_masters(&self, company_id: CompanyId) -> Result<Vec<MasterEntity>> {
        let recs = ImportRepository::new(&self.db).list_masters(company_id)?;
        Ok(recs
            .into_iter()
            .filter_map(|r| {
                let kind = MasterKind::parse(&r.kind)?;
                let source = match r.source.as_str() {
                    "TallySnapshot" => MasterSource::TallySnapshot,
                    "ProposedCreation" => MasterSource::ProposedCreation,
                    _ => MasterSource::UserList,
                };
                Some(MasterEntity {
                    id: r.id,
                    company_id: r.company_id,
                    kind,
                    name: r.name,
                    parent_name: r.parent_name,
                    source,
                })
            })
            .collect())
    }

    pub fn xml_adapter(&self) -> &TallyXmlAdapter {
        &self.xml_adapter
    }

    pub fn json_adapter(&self) -> &TallyJsonAdapter {
        &self.json_adapter
    }

    pub fn resolve_validation_issue(
        &self,
        workspace_id: WorkspaceId,
        import_job_id: ImportJobId,
        issue_id: common::ValidationIssueId,
        new_status: ResolutionStatus,
        actor: &str,
        note: &str,
    ) -> Result<()> {
        let status_str = format!("{new_status:?}");
        ImportRepository::new(&self.db).resolve_validation_issue(
            import_job_id,
            issue_id,
            &status_str,
            actor,
            note,
        )?;
        WorkspaceRepository::new(&self.db).append_audit_event(
            workspace_id,
            "validation_issue",
            &issue_id.to_string(),
            "validation_issue.updated",
            actor,
            &format!("Marked issue {status_str}: {note}"),
            "{}",
        )?;
        Ok(())
    }

    #[must_use]
    pub fn response_outcome_is_uncertain(kind: ResponseOutcomeKind) -> bool {
        kind == ResponseOutcomeKind::Uncertain
    }
}
