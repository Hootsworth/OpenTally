use crate::db::Database;
use crate::models::{
    BatchRecord, ExportArtifactRecord, PostingAttemptRecord, PostingChunkRecord, PostingPlanRecord,
    ReconciliationRecord,
};
use crate::repositories::workspace::WorkspaceRepository;
use chrono::Utc;
use common::{
    AppError, BatchId, BatchItemId, CompanyId, ConnectionId, ExportArtifactId, ImportJobId,
    PostingAttemptId, PostingChunkId, PostingPlanId, ReconciliationId, Result, VoucherId,
    WorkspaceId,
};
use rusqlite::{params, OptionalExtension};

pub struct BatchPostingRepository<'a> {
    db: &'a Database,
}

impl<'a> BatchPostingRepository<'a> {
    #[must_use]
    pub const fn new(db: &'a Database) -> Self {
        Self { db }
    }

    pub fn create_batch(&self, batch: &BatchRecord, voucher_ids: &[VoucherId]) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO batches
                 (id, workspace_id, company_id, import_job_id, name, state, grouping_strategy_json,
                  total_vouchers, total_debit, total_credit, currency, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    batch.id.to_string(),
                    batch.workspace_id.to_string(),
                    batch.company_id.to_string(),
                    batch.import_job_id.map(|j| j.to_string()),
                    batch.name,
                    batch.state,
                    batch.grouping_strategy_json,
                    batch.total_vouchers as i64,
                    batch.total_debit,
                    batch.total_credit,
                    batch.currency,
                    batch.created_at,
                    batch.updated_at,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_BATCH_INS", e.to_string()))?;

            let mut item_stmt = tx
                .prepare(
                    "INSERT INTO batch_items (id, batch_id, voucher_id, item_order, posting_status)
                     VALUES (?1, ?2, ?3, ?4, 'Pending')",
                )
                .map_err(|e| AppError::persistence("ERR_BATCH_ITEM_PREP", e.to_string()))?;
            let mut v_stmt = tx
                .prepare(
                    "UPDATE canonical_vouchers SET batch_id = ?1, updated_at = ?2 WHERE id = ?3",
                )
                .map_err(|e| AppError::persistence("ERR_BATCH_V_UPD", e.to_string()))?;

            for (idx, vid) in voucher_ids.iter().enumerate() {
                item_stmt
                    .execute(params![
                        BatchItemId::new().to_string(),
                        batch.id.to_string(),
                        vid.to_string(),
                        idx as i64,
                    ])
                    .map_err(|e| AppError::persistence("ERR_BATCH_ITEM_INS", e.to_string()))?;
                v_stmt
                    .execute(params![
                        batch.id.to_string(),
                        batch.updated_at,
                        vid.to_string(),
                    ])
                    .map_err(|e| AppError::persistence("ERR_BATCH_V_LINK", e.to_string()))?;
            }

            WorkspaceRepository::insert_audit_tx(
                tx,
                batch.workspace_id,
                "batch",
                &batch.id.to_string(),
                "batch.created",
                "operator",
                &format!(
                    "Created batch '{}' with {} vouchers",
                    batch.name,
                    voucher_ids.len()
                ),
                "{}",
            )?;
            Ok(())
        })
    }

    pub fn update_batch_state(
        &self,
        workspace_id: WorkspaceId,
        batch_id: BatchId,
        new_state: &str,
        actor: &str,
        audit_summary: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.db.with_tx(|tx| {
            let changed = tx
                .execute(
                    "UPDATE batches SET state = ?1, updated_at = ?2 WHERE id = ?3",
                    params![new_state, now, batch_id.to_string()],
                )
                .map_err(|e| AppError::persistence("ERR_BATCH_STATE_UPD", e.to_string()))?;
            if changed == 0 {
                return Err(AppError::not_found(
                    "ERR_BATCH_NOT_FOUND",
                    format!("Batch {batch_id} not found"),
                ));
            }
            WorkspaceRepository::insert_audit_tx(
                tx,
                workspace_id,
                "batch",
                &batch_id.to_string(),
                "batch.state_changed",
                actor,
                audit_summary,
                &format!("{{\"new_state\":\"{new_state}\"}}"),
            )?;
            Ok(())
        })
    }

    pub fn record_batch_approval(
        &self,
        workspace_id: WorkspaceId,
        batch_id: BatchId,
        approved_by: &str,
        warning_override_acknowledged: bool,
        notes: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO batch_approvals
                 (id, batch_id, approved_by, warning_override_acknowledged, notes, approved_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    common::AuditEventId::new().to_string(),
                    batch_id.to_string(),
                    approved_by,
                    i32::from(warning_override_acknowledged),
                    notes,
                    now,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_BATCH_APPROVAL_INS", e.to_string()))?;

            tx.execute(
                "UPDATE batches SET state = 'Approved', updated_at = ?1 WHERE id = ?2",
                params![now, batch_id.to_string()],
            )
            .map_err(|e| AppError::persistence("ERR_BATCH_APPROVAL_UPD", e.to_string()))?;

            WorkspaceRepository::insert_audit_tx(
                tx,
                workspace_id,
                "batch",
                &batch_id.to_string(),
                "batch.approved",
                approved_by,
                "Batch explicitly approved for export or posting",
                "{}",
            )?;
            Ok(())
        })
    }

    pub fn get_batch(&self, batch_id: BatchId) -> Result<Option<BatchRecord>> {
        self.db
            .with_conn(|conn| Self::get_batch_conn(conn, batch_id))
    }

    fn get_batch_conn(
        conn: &rusqlite::Connection,
        batch_id: BatchId,
    ) -> Result<Option<BatchRecord>> {
        let row = conn
            .query_row(
                "SELECT id, workspace_id, company_id, import_job_id, name, state, grouping_strategy_json,
                        total_vouchers, total_debit, total_credit, currency, created_at, updated_at
                 FROM batches WHERE id = ?1",
                params![batch_id.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)? as usize,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, String>(12)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| AppError::persistence("ERR_BATCH_GET", e.to_string()))?;
        match row {
            None => Ok(None),
            Some((
                id_s,
                ws_s,
                co_s,
                job_s,
                name,
                state,
                grouping_strategy_json,
                total_vouchers,
                total_debit,
                total_credit,
                currency,
                created_at,
                updated_at,
            )) => Ok(Some(BatchRecord {
                id: BatchId::parse(&id_s)
                    .map_err(|e| AppError::persistence("ERR_BATCH_ID", e.to_string()))?,
                workspace_id: WorkspaceId::parse(&ws_s)
                    .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                company_id: CompanyId::parse(&co_s)
                    .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                import_job_id: job_s
                    .map(|s| ImportJobId::parse(&s))
                    .transpose()
                    .map_err(|e| AppError::persistence("ERR_JOB_ID", e.to_string()))?,
                name,
                state,
                grouping_strategy_json,
                total_vouchers,
                total_debit,
                total_credit,
                currency,
                created_at,
                updated_at,
            })),
        }
    }

    pub fn list_batches(&self, workspace_id: WorkspaceId) -> Result<Vec<BatchRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id FROM batches WHERE workspace_id = ?1 ORDER BY created_at DESC")
                .map_err(|e| AppError::persistence("ERR_BATCH_LIST", e.to_string()))?;
            let ids: Vec<String> = stmt
                .query_map(params![workspace_id.to_string()], |r| r.get(0))
                .map_err(|e| AppError::persistence("ERR_BATCH_LIST_Q", e.to_string()))?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| AppError::persistence("ERR_BATCH_LIST_R", e.to_string()))?;
            let mut out = Vec::new();
            for id_s in ids {
                let bid = BatchId::parse(&id_s)
                    .map_err(|e| AppError::persistence("ERR_BATCH_ID", e.to_string()))?;
                if let Some(b) = Self::get_batch_conn(conn, bid)? {
                    out.push(b);
                }
            }
            Ok(out)
        })
    }

    pub fn save_posting_plan(
        &self,
        plan: &PostingPlanRecord,
        chunks: &[PostingChunkRecord],
    ) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO posting_plans
                 (id, batch_id, connection_id, adapter_kind, chunk_size, expected_voucher_count,
                  expected_debit_total, expected_credit_total, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    plan.id.to_string(),
                    plan.batch_id.to_string(),
                    plan.connection_id.to_string(),
                    plan.adapter_kind,
                    plan.chunk_size as i64,
                    plan.expected_voucher_count as i64,
                    plan.expected_debit_total,
                    plan.expected_credit_total,
                    plan.created_at,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_PLAN_INS", e.to_string()))?;

            let mut stmt = tx
                .prepare(
                    "INSERT INTO posting_chunks
                     (id, posting_plan_id, chunk_index, chunk_kind, item_ids_json, payload_sha256,
                      payload_text, status, attempt_count, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )
                .map_err(|e| AppError::persistence("ERR_CHUNK_PREP", e.to_string()))?;

            for c in chunks {
                stmt.execute(params![
                    c.id.to_string(),
                    c.posting_plan_id.to_string(),
                    c.chunk_index as i64,
                    c.chunk_kind,
                    c.item_ids_json,
                    c.payload_sha256,
                    c.payload_text,
                    c.status,
                    c.attempt_count as i64,
                    c.updated_at,
                ])
                .map_err(|e| AppError::persistence("ERR_CHUNK_INS", e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn update_chunk_status(
        &self,
        chunk_id: PostingChunkId,
        status: &str,
        attempt_count: usize,
    ) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "UPDATE posting_chunks SET status = ?1, attempt_count = ?2, updated_at = ?3 WHERE id = ?4",
                params![
                    status,
                    attempt_count as i64,
                    Utc::now().to_rfc3339(),
                    chunk_id.to_string()
                ],
            )
            .map_err(|e| AppError::persistence("ERR_CHUNK_UPD", e.to_string()))?;
            Ok(())
        })
    }

    pub fn list_chunks_for_plan(&self, plan_id: PostingPlanId) -> Result<Vec<PostingChunkRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, posting_plan_id, chunk_index, chunk_kind, item_ids_json,
                            payload_sha256, payload_text, status, attempt_count, updated_at
                     FROM posting_chunks WHERE posting_plan_id = ?1 ORDER BY chunk_index ASC",
                )
                .map_err(|e| AppError::persistence("ERR_CHUNK_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![plan_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? as usize,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, i64>(8)? as usize,
                        r.get::<_, String>(9)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_CHUNK_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id_s,
                    plan_s,
                    chunk_index,
                    chunk_kind,
                    item_ids_json,
                    payload_sha256,
                    payload_text,
                    status,
                    attempt_count,
                    updated_at,
                ) = row.map_err(|e| AppError::persistence("ERR_CHUNK_R", e.to_string()))?;
                out.push(PostingChunkRecord {
                    id: PostingChunkId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_CHUNK_ID", e.to_string()))?,
                    posting_plan_id: PostingPlanId::parse(&plan_s)
                        .map_err(|e| AppError::persistence("ERR_PLAN_ID", e.to_string()))?,
                    chunk_index,
                    chunk_kind,
                    item_ids_json,
                    payload_sha256,
                    payload_text,
                    status,
                    attempt_count,
                    updated_at,
                });
            }
            Ok(out)
        })
    }

    pub fn mark_inflight_chunks_uncertain(&self) -> Result<usize> {
        self.db.with_tx(|tx| {
            let count = tx
                .execute(
                    "UPDATE posting_chunks
                     SET status = 'OutcomeUncertain', updated_at = ?1
                     WHERE status = 'InFlight'",
                    params![Utc::now().to_rfc3339()],
                )
                .map_err(|e| AppError::persistence("ERR_CHUNK_REC", e.to_string()))?;
            Ok(count)
        })
    }

    pub fn insert_posting_attempt(&self, attempt: &PostingAttemptRecord) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO posting_attempts
                 (id, chunk_id, attempt_number, http_status, transport_outcome, parsed_created,
                  parsed_altered, parsed_ignored, parsed_errors, line_errors_json, response_sha256,
                  started_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    attempt.id.to_string(),
                    attempt.chunk_id.to_string(),
                    attempt.attempt_number as i64,
                    attempt.http_status.map(i32::from),
                    attempt.transport_outcome,
                    attempt.parsed_created as i64,
                    attempt.parsed_altered as i64,
                    attempt.parsed_ignored as i64,
                    attempt.parsed_errors as i64,
                    attempt.line_errors_json,
                    attempt.response_sha256,
                    attempt.started_at,
                    attempt.finished_at,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_ATTEMPT_INS", e.to_string()))?;
            Ok(())
        })
    }

    pub fn insert_reconciliation_result(&self, rec: &ReconciliationRecord) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO reconciliation_results
                 (id, batch_id, chunk_id, outcome, expected_count, confirmed_count, rejected_count,
                  ignored_or_altered_count, details_json, verified_by, verified_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    rec.id.to_string(),
                    rec.batch_id.to_string(),
                    rec.chunk_id.map(|c| c.to_string()),
                    rec.outcome,
                    rec.expected_count as i64,
                    rec.confirmed_count as i64,
                    rec.rejected_count as i64,
                    rec.ignored_or_altered_count as i64,
                    rec.details_json,
                    rec.verified_by,
                    rec.verified_at,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_REC_INS", e.to_string()))?;
            Ok(())
        })
    }

    pub fn insert_export_artifact(&self, artifact: &ExportArtifactRecord) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO exported_artifacts
                 (id, batch_id, format, scope, file_path, sha256, record_count, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    artifact.id.to_string(),
                    artifact.batch_id.to_string(),
                    artifact.format,
                    artifact.scope,
                    artifact.file_path,
                    artifact.sha256,
                    artifact.record_count as i64,
                    artifact.created_at,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_EXP_INS", e.to_string()))?;
            Ok(())
        })
    }

    pub fn list_reconciliations(&self, batch_id: BatchId) -> Result<Vec<ReconciliationRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, batch_id, chunk_id, outcome, expected_count, confirmed_count,
                            rejected_count, ignored_or_altered_count, details_json, verified_by, verified_at
                     FROM reconciliation_results WHERE batch_id = ?1 ORDER BY verified_at DESC",
                )
                .map_err(|e| AppError::persistence("ERR_REC_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![batch_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)? as usize,
                        r.get::<_, i64>(5)? as usize,
                        r.get::<_, i64>(6)? as usize,
                        r.get::<_, i64>(7)? as usize,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_REC_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id_s,
                    batch_s,
                    chunk_s,
                    outcome,
                    expected_count,
                    confirmed_count,
                    rejected_count,
                    ignored_or_altered_count,
                    details_json,
                    verified_by,
                    verified_at,
                ) = row.map_err(|e| AppError::persistence("ERR_REC_R", e.to_string()))?;
                out.push(ReconciliationRecord {
                    id: ReconciliationId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_REC_ID", e.to_string()))?,
                    batch_id: BatchId::parse(&batch_s)
                        .map_err(|e| AppError::persistence("ERR_BATCH_ID", e.to_string()))?,
                    chunk_id: chunk_s
                        .map(|s| PostingChunkId::parse(&s))
                        .transpose()
                        .map_err(|e| AppError::persistence("ERR_CHUNK_ID", e.to_string()))?,
                    outcome,
                    expected_count,
                    confirmed_count,
                    rejected_count,
                    ignored_or_altered_count,
                    details_json,
                    verified_by,
                    verified_at,
                });
            }
            Ok(out)
        })
    }

    pub fn list_posting_plans(&self, batch_id: BatchId) -> Result<Vec<PostingPlanRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, batch_id, connection_id, adapter_kind, chunk_size, expected_voucher_count,
                            expected_debit_total, expected_credit_total, created_at
                     FROM posting_plans WHERE batch_id = ?1 ORDER BY created_at DESC",
                )
                .map_err(|e| AppError::persistence("ERR_PLAN_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![batch_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)? as usize,
                        r.get::<_, i64>(5)? as usize,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_PLAN_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id_s,
                    batch_s,
                    conn_s,
                    adapter_kind,
                    chunk_size,
                    expected_voucher_count,
                    expected_debit_total,
                    expected_credit_total,
                    created_at,
                ) = row.map_err(|e| AppError::persistence("ERR_PLAN_R", e.to_string()))?;
                out.push(PostingPlanRecord {
                    id: PostingPlanId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_PLAN_ID", e.to_string()))?,
                    batch_id: BatchId::parse(&batch_s)
                        .map_err(|e| AppError::persistence("ERR_BATCH_ID", e.to_string()))?,
                    connection_id: ConnectionId::parse(&conn_s)
                        .map_err(|e| AppError::persistence("ERR_CONN_ID", e.to_string()))?,
                    adapter_kind,
                    chunk_size,
                    expected_voucher_count,
                    expected_debit_total,
                    expected_credit_total,
                    created_at,
                });
            }
            Ok(out)
        })
    }

    pub fn list_posting_attempts(
        &self,
        chunk_id: PostingChunkId,
    ) -> Result<Vec<PostingAttemptRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, chunk_id, attempt_number, http_status, transport_outcome, parsed_created,
                            parsed_altered, parsed_ignored, parsed_errors, line_errors_json, response_sha256,
                            started_at, finished_at
                     FROM posting_attempts WHERE chunk_id = ?1 ORDER BY attempt_number ASC",
                )
                .map_err(|e| AppError::persistence("ERR_ATT_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![chunk_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? as usize,
                        r.get::<_, Option<i32>>(3)?.map(|v| v as u16),
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)? as usize,
                        r.get::<_, i64>(6)? as usize,
                        r.get::<_, i64>(7)? as usize,
                        r.get::<_, i64>(8)? as usize,
                        r.get::<_, String>(9)?,
                        r.get::<_, Option<String>>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, Option<String>>(12)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_ATT_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id_s,
                    chunk_s,
                    attempt_number,
                    http_status,
                    transport_outcome,
                    parsed_created,
                    parsed_altered,
                    parsed_ignored,
                    parsed_errors,
                    line_errors_json,
                    response_sha256,
                    started_at,
                    finished_at,
                ) = row.map_err(|e| AppError::persistence("ERR_ATT_R", e.to_string()))?;
                out.push(PostingAttemptRecord {
                    id: PostingAttemptId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_ATT_ID", e.to_string()))?,
                    chunk_id: PostingChunkId::parse(&chunk_s)
                        .map_err(|e| AppError::persistence("ERR_CHUNK_ID", e.to_string()))?,
                    attempt_number,
                    http_status,
                    transport_outcome,
                    parsed_created,
                    parsed_altered,
                    parsed_ignored,
                    parsed_errors,
                    line_errors_json,
                    response_sha256,
                    started_at,
                    finished_at,
                });
            }
            Ok(out)
        })
    }

    pub fn list_export_artifacts(&self, batch_id: BatchId) -> Result<Vec<ExportArtifactRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, batch_id, format, scope, file_path, sha256, record_count, created_at
                     FROM exported_artifacts WHERE batch_id = ?1 ORDER BY created_at DESC",
                )
                .map_err(|e| AppError::persistence("ERR_EXP_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![batch_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, i64>(6)? as usize,
                        r.get::<_, String>(7)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_EXP_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (id_s, batch_s, format, scope, file_path, sha256, record_count, created_at) =
                    row.map_err(|e| AppError::persistence("ERR_EXP_R", e.to_string()))?;
                out.push(ExportArtifactRecord {
                    id: ExportArtifactId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_EXP_ID", e.to_string()))?,
                    batch_id: BatchId::parse(&batch_s)
                        .map_err(|e| AppError::persistence("ERR_BATCH_ID", e.to_string()))?,
                    format,
                    scope,
                    file_path,
                    sha256,
                    record_count,
                    created_at,
                });
            }
            Ok(out)
        })
    }
}
