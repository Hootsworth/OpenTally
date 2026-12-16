use crate::db::Database;
use crate::models::{
    ImportJobRecord, MappingTemplateRecord, MappingTemplateVersionRecord, MasterRecord,
    SourceFileRecord, SourceRowRecord, SourceWorksheetRecord, ValidationIssueRecord, VoucherRecord,
};
use chrono::Utc;
use common::{
    AppError, CompanyId, ImportJobId, MappingTemplateId, MappingVersionId, MasterId, Result,
    SourceFileId, SourceRowId, ValidationIssueId, VoucherId, WorksheetId, WorkspaceId,
};
use rusqlite::{params, OptionalExtension};

pub struct ImportRepository<'a> {
    db: &'a Database,
}

impl<'a> ImportRepository<'a> {
    #[must_use]
    pub const fn new(db: &'a Database) -> Self {
        Self { db }
    }

    pub fn insert_source_file(&self, file: &SourceFileRecord) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO source_files
                 (id, workspace_id, file_name, canonical_path, format, sha256, byte_size, imported_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    file.id.to_string(),
                    file.workspace_id.to_string(),
                    file.file_name,
                    file.canonical_path,
                    file.format,
                    file.sha256,
                    file.byte_size as i64,
                    file.imported_at
                ],
            )
            .map_err(|e| AppError::persistence("ERR_SRC_FILE_INS", e.to_string()))?;
            Ok(())
        })
    }

    pub fn insert_worksheets(&self, sheets: &[SourceWorksheetRecord]) -> Result<()> {
        self.db.with_tx(|tx| {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO source_worksheets
                     (id, source_file_id, sheet_name, sheet_index, total_rows, total_cols, detected_header_row, headerless, headers_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(|e| AppError::persistence("ERR_WS_PREP", e.to_string()))?;
            for s in sheets {
                stmt.execute(params![
                    s.id.to_string(),
                    s.source_file_id.to_string(),
                    s.sheet_name,
                    s.sheet_index as i64,
                    s.total_rows as i64,
                    s.total_cols as i64,
                    s.detected_header_row.map(|r| r as i64),
                    i32::from(s.headerless),
                    s.headers_json,
                ])
                .map_err(|e| AppError::persistence("ERR_WS_INS", e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn get_source_file(&self, file_id: SourceFileId) -> Result<Option<SourceFileRecord>> {
        self.db.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, workspace_id, file_name, canonical_path, format, sha256, byte_size, imported_at
                     FROM source_files WHERE id = ?1",
                    params![file_id.to_string()],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, String>(5)?,
                            r.get::<_, i64>(6)? as u64,
                            r.get::<_, String>(7)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| AppError::persistence("ERR_SF_GET", e.to_string()))?;
            match row {
                None => Ok(None),
                Some((id_s, ws_s, file_name, canonical_path, format, sha256, byte_size, imported_at)) => {
                    Ok(Some(SourceFileRecord {
                        id: SourceFileId::parse(&id_s)
                            .map_err(|e| AppError::persistence("ERR_SF_ID", e.to_string()))?,
                        workspace_id: WorkspaceId::parse(&ws_s)
                            .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                        file_name,
                        canonical_path,
                        format,
                        sha256,
                        byte_size,
                        imported_at,
                    }))
                }
            }
        })
    }

    pub fn get_worksheet(
        &self,
        worksheet_id: WorksheetId,
    ) -> Result<Option<SourceWorksheetRecord>> {
        self.db.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, source_file_id, sheet_name, sheet_index, total_rows, total_cols,
                            detected_header_row, headerless, headers_json
                     FROM source_worksheets WHERE id = ?1",
                    params![worksheet_id.to_string()],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, i64>(3)? as usize,
                            r.get::<_, i64>(4)? as usize,
                            r.get::<_, i64>(5)? as usize,
                            r.get::<_, Option<i64>>(6)?.map(|x| x as usize),
                            r.get::<_, i32>(7)? != 0,
                            r.get::<_, String>(8)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| AppError::persistence("ERR_SH_GET", e.to_string()))?;
            match row {
                None => Ok(None),
                Some((
                    id_s,
                    sf_s,
                    sheet_name,
                    sheet_index,
                    total_rows,
                    total_cols,
                    detected_header_row,
                    headerless,
                    headers_json,
                )) => Ok(Some(SourceWorksheetRecord {
                    id: WorksheetId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_SH_ID", e.to_string()))?,
                    source_file_id: SourceFileId::parse(&sf_s)
                        .map_err(|e| AppError::persistence("ERR_SF_ID", e.to_string()))?,
                    sheet_name,
                    sheet_index,
                    total_rows,
                    total_cols,
                    detected_header_row,
                    headerless,
                    headers_json,
                })),
            }
        })
    }

    pub fn list_mapping_versions(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<Vec<(MappingTemplateRecord, MappingTemplateVersionRecord)>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT t.id, t.workspace_id, t.name, t.description, t.created_at, t.updated_at,
                            v.id, v.version_number, v.spec_json, v.created_at
                     FROM mapping_templates t
                     JOIN mapping_template_versions v ON v.template_id = t.id
                     WHERE t.workspace_id = ?1
                     ORDER BY t.updated_at DESC, v.version_number DESC",
                )
                .map_err(|e| AppError::persistence("ERR_MAP_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![workspace_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, u32>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_MAP_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (tid_s, ws_s, name, desc, t_cr, t_up, vid_s, vnum, spec_json, v_cr) =
                    row.map_err(|e| AppError::persistence("ERR_MAP_R", e.to_string()))?;
                let tid = MappingTemplateId::parse(&tid_s)
                    .map_err(|e| AppError::persistence("ERR_TPL_ID", e.to_string()))?;
                let ws_id = WorkspaceId::parse(&ws_s)
                    .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?;
                let vid = MappingVersionId::parse(&vid_s)
                    .map_err(|e| AppError::persistence("ERR_VER_ID", e.to_string()))?;
                out.push((
                    MappingTemplateRecord {
                        id: tid,
                        workspace_id: ws_id,
                        name,
                        description: desc,
                        created_at: t_cr,
                        updated_at: t_up,
                    },
                    MappingTemplateVersionRecord {
                        id: vid,
                        template_id: tid,
                        version_number: vnum,
                        spec_json,
                        created_at: v_cr,
                    },
                ));
            }
            Ok(out)
        })
    }

    pub fn get_mapping_version(
        &self,
        version_id: MappingVersionId,
    ) -> Result<Option<MappingTemplateVersionRecord>> {
        self.db.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, template_id, version_number, spec_json, created_at
                     FROM mapping_template_versions WHERE id = ?1",
                    params![version_id.to_string()],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, u32>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| AppError::persistence("ERR_MV_GET", e.to_string()))?;
            match row {
                None => Ok(None),
                Some((id_s, tid_s, version_number, spec_json, created_at)) => {
                    Ok(Some(MappingTemplateVersionRecord {
                        id: MappingVersionId::parse(&id_s)
                            .map_err(|e| AppError::persistence("ERR_MV_ID", e.to_string()))?,
                        template_id: MappingTemplateId::parse(&tid_s)
                            .map_err(|e| AppError::persistence("ERR_TPL_ID", e.to_string()))?,
                        version_number,
                        spec_json,
                        created_at,
                    }))
                }
            }
        })
    }

    pub fn list_vouchers_for_job(&self, import_job_id: ImportJobId) -> Result<Vec<VoucherRecord>> {
        self.list_vouchers_where("WHERE import_job_id = ?1", &import_job_id.to_string())
    }

    pub fn list_vouchers_for_batch(&self, batch_id: common::BatchId) -> Result<Vec<VoucherRecord>> {
        self.list_vouchers_where("WHERE batch_id = ?1", &batch_id.to_string())
    }

    pub fn list_company_vouchers_for_forensics(
        &self,
        company_id: CompanyId,
        exclude_batch_id: Option<common::BatchId>,
    ) -> Result<Vec<(VoucherRecord, Option<String>)>> {
        self.db.with_conn(|conn| {
            let excl = exclude_batch_id.map(|b| b.to_string()).unwrap_or_default();
            let mut stmt = conn
                .prepare(
                    "SELECT v.id, v.batch_id, v.import_job_id, v.company_id, v.voucher_type, v.voucher_number,
                            v.reference, v.voucher_date, v.party_ledger_name, v.narration, v.currency,
                            v.currency_scale, v.grouping_key, v.grouping_explanation, v.validation_state,
                            v.posting_state, v.payload_json, v.created_at, v.updated_at, b.name
                     FROM canonical_vouchers v
                     LEFT JOIN batches b ON b.id = v.batch_id
                     WHERE v.company_id = ?1
                       AND (?2 = '' OR v.batch_id IS NULL OR v.batch_id <> ?2)
                     ORDER BY v.created_at ASC, v.rowid ASC",
                )
                .map_err(|e| AppError::persistence("ERR_VCH_FORENSICS", e.to_string()))?;
            let rows = stmt
                .query_map(params![company_id.to_string(), excl], |r| {
                    Ok((
                        (
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, String>(5)?,
                            r.get::<_, String>(6)?,
                            r.get::<_, String>(7)?,
                            r.get::<_, Option<String>>(8)?,
                            r.get::<_, String>(9)?,
                            r.get::<_, String>(10)?,
                            r.get::<_, u32>(11)?,
                            r.get::<_, String>(12)?,
                            r.get::<_, String>(13)?,
                            r.get::<_, String>(14)?,
                            r.get::<_, String>(15)?,
                            r.get::<_, String>(16)?,
                            r.get::<_, String>(17)?,
                            r.get::<_, String>(18)?,
                        ),
                        r.get::<_, Option<String>>(19)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_VCH_FORENSICS_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    (
                        id_s,
                        b_s,
                        j_s,
                        c_s,
                        voucher_type,
                        voucher_number,
                        reference,
                        voucher_date,
                        party_ledger_name,
                        narration,
                        currency,
                        currency_scale,
                        grouping_key,
                        grouping_explanation,
                        validation_state,
                        posting_state,
                        payload_json,
                        created_at,
                        updated_at,
                    ),
                    batch_name,
                ) = row.map_err(|e| AppError::persistence("ERR_VCH_FORENSICS_R", e.to_string()))?;
                out.push((
                    VoucherRecord {
                        id: VoucherId::parse(&id_s)
                            .map_err(|e| AppError::persistence("ERR_VCH_ID", e.to_string()))?,
                        batch_id: b_s
                            .map(|s| common::BatchId::parse(&s))
                            .transpose()
                            .map_err(|e| AppError::persistence("ERR_BATCH_ID", e.to_string()))?,
                        import_job_id: ImportJobId::parse(&j_s)
                            .map_err(|e| AppError::persistence("ERR_JOB_ID", e.to_string()))?,
                        company_id: CompanyId::parse(&c_s)
                            .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                        voucher_type,
                        voucher_number,
                        reference,
                        voucher_date,
                        party_ledger_name,
                        narration,
                        currency,
                        currency_scale,
                        grouping_key,
                        grouping_explanation,
                        validation_state,
                        posting_state,
                        payload_json,
                        created_at,
                        updated_at,
                    },
                    batch_name,
                ));
            }
            Ok(out)
        })
    }

    fn list_vouchers_where(&self, where_clause: &str, param: &str) -> Result<Vec<VoucherRecord>> {
        self.db.with_conn(|conn| {
            let sql = format!(
                "SELECT id, batch_id, import_job_id, company_id, voucher_type, voucher_number, reference,
                        voucher_date, party_ledger_name, narration, currency, currency_scale, grouping_key,
                        grouping_explanation, validation_state, posting_state, payload_json, created_at, updated_at
                 FROM canonical_vouchers {where_clause} ORDER BY created_at ASC, rowid ASC"
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| AppError::persistence("ERR_VCH_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![param], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, Option<String>>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, u32>(11)?,
                        r.get::<_, String>(12)?,
                        r.get::<_, String>(13)?,
                        r.get::<_, String>(14)?,
                        r.get::<_, String>(15)?,
                        r.get::<_, String>(16)?,
                        r.get::<_, String>(17)?,
                        r.get::<_, String>(18)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_VCH_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id_s,
                    b_s,
                    j_s,
                    c_s,
                    voucher_type,
                    voucher_number,
                    reference,
                    voucher_date,
                    party_ledger_name,
                    narration,
                    currency,
                    currency_scale,
                    grouping_key,
                    grouping_explanation,
                    validation_state,
                    posting_state,
                    payload_json,
                    created_at,
                    updated_at,
                ) = row.map_err(|e| AppError::persistence("ERR_VCH_R", e.to_string()))?;
                out.push(VoucherRecord {
                    id: VoucherId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_VCH_ID", e.to_string()))?,
                    batch_id: b_s
                        .map(|s| common::BatchId::parse(&s))
                        .transpose()
                        .map_err(|e| AppError::persistence("ERR_BATCH_ID", e.to_string()))?,
                    import_job_id: ImportJobId::parse(&j_s)
                        .map_err(|e| AppError::persistence("ERR_JOB_ID", e.to_string()))?,
                    company_id: CompanyId::parse(&c_s)
                        .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                    voucher_type,
                    voucher_number,
                    reference,
                    voucher_date,
                    party_ledger_name,
                    narration,
                    currency,
                    currency_scale,
                    grouping_key,
                    grouping_explanation,
                    validation_state,
                    posting_state,
                    payload_json,
                    created_at,
                    updated_at,
                });
            }
            Ok(out)
        })
    }

    pub fn replace_job_vouchers(
        &self,
        import_job_id: ImportJobId,
        vouchers: &[VoucherRecord],
        source_links: &[(VoucherId, SourceRowId, usize)],
    ) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "DELETE FROM canonical_vouchers WHERE import_job_id = ?1 AND batch_id IS NULL",
                params![import_job_id.to_string()],
            )
            .map_err(|e| AppError::persistence("ERR_VCH_DEL_JOB", e.to_string()))?;
            Ok(())
        })?;
        self.upsert_vouchers(vouchers, source_links)
    }

    pub fn insert_source_rows_chunk(&self, rows: &[SourceRowRecord]) -> Result<()> {
        self.db.with_tx(|tx| {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO source_rows
                     (id, worksheet_id, row_number, status, cells_json, diagnostics_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(|e| AppError::persistence("ERR_ROW_PREP", e.to_string()))?;
            for r in rows {
                stmt.execute(params![
                    r.id.to_string(),
                    r.worksheet_id.to_string(),
                    r.row_number as i64,
                    r.status,
                    r.cells_json,
                    r.diagnostics_json,
                ])
                .map_err(|e| AppError::persistence("ERR_ROW_INS", e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn list_source_rows(
        &self,
        worksheet_id: WorksheetId,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<SourceRowRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, worksheet_id, row_number, status, cells_json, diagnostics_json
                     FROM source_rows WHERE worksheet_id = ?1
                     ORDER BY row_number ASC LIMIT ?2 OFFSET ?3",
                )
                .map_err(|e| AppError::persistence("ERR_ROW_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(
                    params![worksheet_id.to_string(), limit as i64, offset as i64],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)? as usize,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, String>(5)?,
                        ))
                    },
                )
                .map_err(|e| AppError::persistence("ERR_ROW_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (id, ws_id, row_number, status, cells_json, diagnostics_json) =
                    row.map_err(|e| AppError::persistence("ERR_ROW_MAP", e.to_string()))?;
                out.push(SourceRowRecord {
                    id: SourceRowId::parse(&id)
                        .map_err(|e| AppError::persistence("ERR_ROW_ID", e.to_string()))?,
                    worksheet_id: common::WorksheetId::parse(&ws_id)
                        .map_err(|e| AppError::persistence("ERR_SHEET_ID", e.to_string()))?,
                    row_number,
                    status,
                    cells_json,
                    diagnostics_json,
                });
            }
            Ok(out)
        })
    }

    pub fn create_mapping_template(
        &self,
        workspace_id: WorkspaceId,
        name: &str,
        description: &str,
        spec_json: &str,
    ) -> Result<(MappingTemplateRecord, MappingTemplateVersionRecord)> {
        let now = Utc::now().to_rfc3339();
        let tpl = MappingTemplateRecord {
            id: MappingTemplateId::new(),
            workspace_id,
            name: name.trim().to_owned(),
            description: description.to_owned(),
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let ver = MappingTemplateVersionRecord {
            id: MappingVersionId::new(),
            template_id: tpl.id,
            version_number: 1,
            spec_json: spec_json.to_owned(),
            created_at: now,
        };
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO mapping_templates (id, workspace_id, name, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    tpl.id.to_string(),
                    tpl.workspace_id.to_string(),
                    tpl.name,
                    tpl.description,
                    tpl.created_at,
                    tpl.updated_at
                ],
            )
            .map_err(|e| AppError::persistence("ERR_MAP_TPL_INS", e.to_string()))?;

            tx.execute(
                "INSERT INTO mapping_template_versions (id, template_id, version_number, spec_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    ver.id.to_string(),
                    ver.template_id.to_string(),
                    ver.version_number,
                    ver.spec_json,
                    ver.created_at
                ],
            )
            .map_err(|e| AppError::persistence("ERR_MAP_VER_INS", e.to_string()))?;
            Ok(())
        })?;
        Ok((tpl, ver))
    }

    pub fn add_mapping_version(
        &self,
        template_id: MappingTemplateId,
        spec_json: &str,
    ) -> Result<MappingTemplateVersionRecord> {
        let now = Utc::now().to_rfc3339();
        self.db.with_tx(|tx| {
            let next_ver: u32 = tx
                .query_row(
                    "SELECT COALESCE(MAX(version_number), 0) + 1 FROM mapping_template_versions WHERE template_id = ?1",
                    params![template_id.to_string()],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::persistence("ERR_MAP_VER_NEXT", e.to_string()))?;
            let ver = MappingTemplateVersionRecord {
                id: MappingVersionId::new(),
                template_id,
                version_number: next_ver,
                spec_json: spec_json.to_owned(),
                created_at: now.clone(),
            };
            tx.execute(
                "INSERT INTO mapping_template_versions (id, template_id, version_number, spec_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    ver.id.to_string(),
                    ver.template_id.to_string(),
                    ver.version_number,
                    ver.spec_json,
                    ver.created_at
                ],
            )
            .map_err(|e| AppError::persistence("ERR_MAP_VER_INS", e.to_string()))?;
            tx.execute(
                "UPDATE mapping_templates SET updated_at = ?1 WHERE id = ?2",
                params![now, template_id.to_string()],
            )
            .map_err(|e| AppError::persistence("ERR_MAP_TPL_UPD", e.to_string()))?;
            Ok(ver)
        })
    }

    pub fn upsert_import_job(&self, job: &ImportJobRecord) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO import_jobs
                 (id, workspace_id, company_id, source_file_id, worksheet_id, mapping_version_id,
                  stage, status, checkpoint_row, total_rows, skipped_rows, error_message, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT(id) DO UPDATE SET
                   mapping_version_id = excluded.mapping_version_id,
                   stage = excluded.stage,
                   status = excluded.status,
                   checkpoint_row = excluded.checkpoint_row,
                   total_rows = excluded.total_rows,
                   skipped_rows = excluded.skipped_rows,
                   error_message = excluded.error_message,
                   updated_at = excluded.updated_at",
                params![
                    job.id.to_string(),
                    job.workspace_id.to_string(),
                    job.company_id.to_string(),
                    job.source_file_id.to_string(),
                    job.worksheet_id.to_string(),
                    job.mapping_version_id.map(|m| m.to_string()),
                    job.stage,
                    job.status,
                    job.checkpoint_row as i64,
                    job.total_rows as i64,
                    job.skipped_rows as i64,
                    job.error_message,
                    job.created_at,
                    job.updated_at
                ],
            )
            .map_err(|e| AppError::persistence("ERR_JOB_UPSERT", e.to_string()))?;
            Ok(())
        })
    }

    pub fn get_import_job(&self, id: ImportJobId) -> Result<Option<ImportJobRecord>> {
        self.db
            .with_conn(|conn| Self::get_import_job_conn(conn, id))
    }

    fn get_import_job_conn(
        conn: &rusqlite::Connection,
        id: ImportJobId,
    ) -> Result<Option<ImportJobRecord>> {
        let row = conn
            .query_row(
                "SELECT id, workspace_id, company_id, source_file_id, worksheet_id, mapping_version_id,
                        stage, status, checkpoint_row, total_rows, skipped_rows, error_message, created_at, updated_at
                 FROM import_jobs WHERE id = ?1",
                params![id.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, i64>(8)? as usize,
                        r.get::<_, i64>(9)? as usize,
                        r.get::<_, i64>(10)? as usize,
                        r.get::<_, Option<String>>(11)?,
                        r.get::<_, String>(12)?,
                        r.get::<_, String>(13)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| AppError::persistence("ERR_JOB_GET", e.to_string()))?;
        match row {
            None => Ok(None),
            Some((
                id_s,
                ws_s,
                co_s,
                sf_s,
                sh_s,
                mv_s,
                stage,
                status,
                checkpoint_row,
                total_rows,
                skipped_rows,
                error_message,
                created_at,
                updated_at,
            )) => Ok(Some(ImportJobRecord {
                id: ImportJobId::parse(&id_s)
                    .map_err(|e| AppError::persistence("ERR_JOB_ID", e.to_string()))?,
                workspace_id: WorkspaceId::parse(&ws_s)
                    .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                company_id: CompanyId::parse(&co_s)
                    .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                source_file_id: SourceFileId::parse(&sf_s)
                    .map_err(|e| AppError::persistence("ERR_SF_ID", e.to_string()))?,
                worksheet_id: common::WorksheetId::parse(&sh_s)
                    .map_err(|e| AppError::persistence("ERR_SH_ID", e.to_string()))?,
                mapping_version_id: mv_s
                    .map(|s| MappingVersionId::parse(&s))
                    .transpose()
                    .map_err(|e| AppError::persistence("ERR_MV_ID", e.to_string()))?,
                stage,
                status,
                checkpoint_row,
                total_rows,
                skipped_rows,
                error_message,
                created_at,
                updated_at,
            })),
        }
    }

    pub fn list_interrupted_import_jobs(&self) -> Result<Vec<ImportJobRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id FROM import_jobs WHERE status = 'Processing'")
                .map_err(|e| AppError::persistence("ERR_JOB_INT", e.to_string()))?;
            let ids: Vec<String> = stmt
                .query_map([], |r| r.get(0))
                .map_err(|e| AppError::persistence("ERR_JOB_INT_Q", e.to_string()))?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| AppError::persistence("ERR_JOB_INT_R", e.to_string()))?;
            let mut out = Vec::new();
            for id_s in ids {
                let id = ImportJobId::parse(&id_s)
                    .map_err(|e| AppError::persistence("ERR_JOB_ID", e.to_string()))?;
                if let Some(job) = Self::get_import_job_conn(conn, id)? {
                    out.push(job);
                }
            }
            Ok(out)
        })
    }

    pub fn upsert_vouchers(
        &self,
        vouchers: &[VoucherRecord],
        source_links: &[(VoucherId, SourceRowId, usize)],
    ) -> Result<()> {
        self.db.with_tx(|tx| {
            let mut v_stmt = tx
                .prepare(
                    "INSERT INTO canonical_vouchers
                     (id, batch_id, import_job_id, company_id, voucher_type, voucher_number, reference,
                      voucher_date, party_ledger_name, narration, currency, currency_scale, grouping_key,
                      grouping_explanation, validation_state, posting_state, payload_json, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
                     ON CONFLICT(id) DO UPDATE SET
                       batch_id = excluded.batch_id,
                       voucher_type = excluded.voucher_type,
                       voucher_number = excluded.voucher_number,
                       reference = excluded.reference,
                       voucher_date = excluded.voucher_date,
                       party_ledger_name = excluded.party_ledger_name,
                       narration = excluded.narration,
                       grouping_key = excluded.grouping_key,
                       grouping_explanation = excluded.grouping_explanation,
                       validation_state = excluded.validation_state,
                       posting_state = excluded.posting_state,
                       payload_json = excluded.payload_json,
                       updated_at = excluded.updated_at",
                )
                .map_err(|e| AppError::persistence("ERR_VCH_PREP", e.to_string()))?;

            for v in vouchers {
                v_stmt
                    .execute(params![
                        v.id.to_string(),
                        v.batch_id.map(|b| b.to_string()),
                        v.import_job_id.to_string(),
                        v.company_id.to_string(),
                        v.voucher_type,
                        v.voucher_number,
                        v.reference,
                        v.voucher_date,
                        v.party_ledger_name,
                        v.narration,
                        v.currency,
                        v.currency_scale,
                        v.grouping_key,
                        v.grouping_explanation,
                        v.validation_state,
                        v.posting_state,
                        v.payload_json,
                        v.created_at,
                        v.updated_at,
                    ])
                    .map_err(|e| AppError::persistence("ERR_VCH_UPSERT", e.to_string()))?;
            }

            let mut link_stmt = tx
                .prepare(
                    "INSERT OR IGNORE INTO voucher_source_rows (voucher_id, source_row_id, row_number)
                     VALUES (?1, ?2, ?3)",
                )
                .map_err(|e| AppError::persistence("ERR_VCH_SRC_PREP", e.to_string()))?;
            for (vid, rid, rnum) in source_links {
                link_stmt
                    .execute(params![vid.to_string(), rid.to_string(), *rnum as i64])
                    .map_err(|e| AppError::persistence("ERR_VCH_SRC_INS", e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn replace_validation_issues(
        &self,
        import_job_id: ImportJobId,
        issues: &[ValidationIssueRecord],
    ) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "DELETE FROM validation_issues WHERE import_job_id = ?1",
                params![import_job_id.to_string()],
            )
            .map_err(|e| AppError::persistence("ERR_VAL_CLEAR", e.to_string()))?;

            let mut stmt = tx
                .prepare(
                    "INSERT INTO validation_issues
                     (id, import_job_id, voucher_id, source_row_id, cell_ref, field_path, code,
                      severity, message, rule_id, rule_version, suggested_action, resolution_status, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                )
                .map_err(|e| AppError::persistence("ERR_VAL_PREP", e.to_string()))?;

            for i in issues {
                stmt.execute(params![
                    i.id.to_string(),
                    i.import_job_id.to_string(),
                    i.voucher_id.map(|v| v.to_string()),
                    i.source_row_id.map(|r| r.to_string()),
                    i.cell_ref,
                    i.field_path,
                    i.code,
                    i.severity,
                    i.message,
                    i.rule_id,
                    i.rule_version,
                    i.suggested_action,
                    i.resolution_status,
                    i.created_at,
                ])
                .map_err(|e| AppError::persistence("ERR_VAL_INS", e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn list_validation_issues(
        &self,
        import_job_id: ImportJobId,
    ) -> Result<Vec<ValidationIssueRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, import_job_id, voucher_id, source_row_id, cell_ref, field_path, code,
                            severity, message, rule_id, rule_version, suggested_action, resolution_status, created_at
                     FROM validation_issues WHERE import_job_id = ?1 ORDER BY created_at ASC",
                )
                .map_err(|e| AppError::persistence("ERR_VAL_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![import_job_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, Option<String>>(11)?,
                        r.get::<_, String>(12)?,
                        r.get::<_, String>(13)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_VAL_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id_s,
                    job_s,
                    v_s,
                    r_s,
                    cell_ref,
                    field_path,
                    code,
                    severity,
                    message,
                    rule_id,
                    rule_version,
                    suggested_action,
                    resolution_status,
                    created_at,
                ) = row.map_err(|e| AppError::persistence("ERR_VAL_ROW", e.to_string()))?;
                out.push(ValidationIssueRecord {
                    id: ValidationIssueId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_VAL_ID", e.to_string()))?,
                    import_job_id: ImportJobId::parse(&job_s)
                        .map_err(|e| AppError::persistence("ERR_JOB_ID", e.to_string()))?,
                    voucher_id: v_s
                        .map(|s| VoucherId::parse(&s))
                        .transpose()
                        .map_err(|e| AppError::persistence("ERR_VCH_ID", e.to_string()))?,
                    source_row_id: r_s
                        .map(|s| SourceRowId::parse(&s))
                        .transpose()
                        .map_err(|e| AppError::persistence("ERR_ROW_ID", e.to_string()))?,
                    cell_ref,
                    field_path,
                    code,
                    severity,
                    message,
                    rule_id,
                    rule_version,
                    suggested_action,
                    resolution_status,
                    created_at,
                });
            }
            Ok(out)
        })
    }

    pub fn upsert_masters(&self, masters: &[MasterRecord]) -> Result<()> {
        self.db.with_tx(|tx| {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO masters
                     (id, company_id, kind, name, parent_name, source, status, metadata_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                     ON CONFLICT(company_id, kind, name) DO UPDATE SET
                       parent_name = excluded.parent_name,
                       source = excluded.source,
                       status = excluded.status,
                       metadata_json = excluded.metadata_json,
                       updated_at = excluded.updated_at",
                )
                .map_err(|e| AppError::persistence("ERR_MST_PREP", e.to_string()))?;
            for m in masters {
                stmt.execute(params![
                    m.id.to_string(),
                    m.company_id.to_string(),
                    m.kind,
                    m.name,
                    m.parent_name,
                    m.source,
                    m.status,
                    m.metadata_json,
                    m.updated_at,
                ])
                .map_err(|e| AppError::persistence("ERR_MST_INS", e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn list_masters(&self, company_id: CompanyId) -> Result<Vec<MasterRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, company_id, kind, name, parent_name, source, status, metadata_json, updated_at
                     FROM masters WHERE company_id = ?1 ORDER BY kind ASC, name ASC",
                )
                .map_err(|e| AppError::persistence("ERR_MST_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![company_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_MST_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (id_s, co_s, kind, name, parent_name, source, status, metadata_json, updated_at) =
                    row.map_err(|e| AppError::persistence("ERR_MST_ROW", e.to_string()))?;
                out.push(MasterRecord {
                    id: MasterId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_MST_ID", e.to_string()))?,
                    company_id: CompanyId::parse(&co_s)
                        .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                    kind,
                    name,
                    parent_name,
                    source,
                    status,
                    metadata_json,
                    updated_at,
                });
            }
            Ok(out)
        })
    }

    pub fn resolve_validation_issue(
        &self,
        import_job_id: ImportJobId,
        issue_id: ValidationIssueId,
        status_str: &str,
        actor: &str,
        note: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.db.with_tx(|tx| {
            let changed = tx
                .execute(
                    "UPDATE validation_issues SET resolution_status = ?1 WHERE id = ?2 AND import_job_id = ?3",
                    params![status_str, issue_id.to_string(), import_job_id.to_string()],
                )
                .map_err(|e| AppError::persistence("ERR_ISSUE_RES", e.to_string()))?;
            if changed == 0 {
                return Err(AppError::not_found(
                    "ERR_ISSUE_NOT_FOUND",
                    "Validation issue not found",
                ));
            }
            tx.execute(
                "INSERT INTO issue_resolutions (id, issue_id, action_taken, actor, note, resolved_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    common::AuditEventId::new().to_string(),
                    issue_id.to_string(),
                    status_str,
                    actor,
                    note,
                    now,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_ISSUE_RES_INS", e.to_string()))?;
            Ok(())
        })
    }
}
