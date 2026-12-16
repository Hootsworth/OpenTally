use crate::db::Database;
use crate::models::{
    AuditEventRecord, CompanyProfileRecord, CompanySummaryRecord, TallyConnectionRecord,
    WorkspaceRecord,
};
use chrono::Utc;
use common::{AppError, AuditEventId, CompanyId, ConnectionId, Result, WorkspaceId};
use rusqlite::{params, OptionalExtension};

pub struct WorkspaceRepository<'a> {
    db: &'a Database,
}

impl<'a> WorkspaceRepository<'a> {
    #[must_use]
    pub const fn new(db: &'a Database) -> Self {
        Self { db }
    }

    pub fn create_workspace(&self, name: &str, description: &str) -> Result<WorkspaceRecord> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::validation(
                "ERR_WORKSPACE_NAME_EMPTY",
                "Workspace name cannot be empty",
            ));
        }
        let now = Utc::now().to_rfc3339();
        let rec = WorkspaceRecord {
            id: WorkspaceId::new(),
            name: trimmed.to_owned(),
            description: description.to_owned(),
            created_at: now.clone(),
            updated_at: now,
        };
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO workspaces (id, name, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    rec.id.to_string(),
                    rec.name,
                    rec.description,
                    rec.created_at,
                    rec.updated_at
                ],
            )
            .map_err(|e| AppError::persistence("ERR_WS_INSERT", e.to_string()))?;

            Self::insert_audit_tx(
                tx,
                rec.id,
                "workspace",
                &rec.id.to_string(),
                "workspace.created",
                "operator",
                &format!("Created workspace '{}'", rec.name),
                "{}",
            )?;
            Ok(())
        })?;
        Ok(rec)
    }

    pub fn list_workspaces(&self) -> Result<Vec<WorkspaceRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, description, created_at, updated_at
                     FROM workspaces ORDER BY created_at DESC",
                )
                .map_err(|e| AppError::persistence("ERR_WS_LIST", e.to_string()))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_WS_LIST_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (id, name, description, created_at, updated_at) =
                    row.map_err(|e| AppError::persistence("ERR_WS_ROW", e.to_string()))?;
                out.push(WorkspaceRecord {
                    id: WorkspaceId::parse(&id)
                        .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                    name,
                    description,
                    created_at,
                    updated_at,
                });
            }
            Ok(out)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_company_profile(
        &self,
        workspace_id: WorkspaceId,
        display_name: &str,
        tally_company_name: &str,
        default_currency: &str,
        currency_scale: u32,
        fiscal_year_start: Option<&str>,
        fiscal_year_end: Option<&str>,
    ) -> Result<CompanyProfileRecord> {
        if display_name.trim().is_empty() || tally_company_name.trim().is_empty() {
            return Err(AppError::validation(
                "ERR_COMPANY_NAME_EMPTY",
                "Display name and Tally company name are required",
            ));
        }
        let now = Utc::now().to_rfc3339();
        let rec = CompanyProfileRecord {
            id: CompanyId::new(),
            workspace_id,
            display_name: display_name.trim().to_owned(),
            tally_company_name: tally_company_name.to_owned(),
            default_currency: default_currency.to_ascii_uppercase(),
            currency_scale,
            fiscal_year_start: fiscal_year_start.map(ToOwned::to_owned),
            fiscal_year_end: fiscal_year_end.map(ToOwned::to_owned),
            created_at: now.clone(),
            updated_at: now,
        };
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO company_profiles
                 (id, workspace_id, display_name, tally_company_name, default_currency, currency_scale, fiscal_year_start, fiscal_year_end, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    rec.id.to_string(),
                    rec.workspace_id.to_string(),
                    rec.display_name,
                    rec.tally_company_name,
                    rec.default_currency,
                    rec.currency_scale,
                    rec.fiscal_year_start,
                    rec.fiscal_year_end,
                    rec.created_at,
                    rec.updated_at,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_COMPANY_INSERT", e.to_string()))?;

            Self::insert_audit_tx(
                tx,
                workspace_id,
                "company_profile",
                &rec.id.to_string(),
                "company.created",
                "operator",
                &format!("Configured company profile '{}'", rec.display_name),
                "{}",
            )?;
            Ok(())
        })?;
        Ok(rec)
    }

    pub fn list_companies(&self, workspace_id: WorkspaceId) -> Result<Vec<CompanyProfileRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, workspace_id, display_name, tally_company_name, default_currency,
                            currency_scale, fiscal_year_start, fiscal_year_end, created_at, updated_at
                     FROM company_profiles WHERE workspace_id = ?1 ORDER BY created_at DESC",
                )
                .map_err(|e| AppError::persistence("ERR_CO_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![workspace_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, u32>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, Option<String>>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_CO_LIST_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id,
                    ws_id,
                    display_name,
                    tally_company_name,
                    default_currency,
                    currency_scale,
                    fiscal_year_start,
                    fiscal_year_end,
                    created_at,
                    updated_at,
                ) = row.map_err(|e| AppError::persistence("ERR_CO_ROW", e.to_string()))?;
                out.push(CompanyProfileRecord {
                    id: CompanyId::parse(&id)
                        .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                    workspace_id: WorkspaceId::parse(&ws_id)
                        .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                    display_name,
                    tally_company_name,
                    default_currency,
                    currency_scale,
                    fiscal_year_start,
                    fiscal_year_end,
                    created_at,
                    updated_at,
                });
            }
            Ok(out)
        })
    }

    pub fn get_company(&self, company_id: CompanyId) -> Result<Option<CompanyProfileRecord>> {
        self.db.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, workspace_id, display_name, tally_company_name, default_currency,
                            currency_scale, fiscal_year_start, fiscal_year_end, created_at, updated_at
                     FROM company_profiles WHERE id = ?1",
                    params![company_id.to_string()],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, u32>(5)?,
                            r.get::<_, Option<String>>(6)?,
                            r.get::<_, Option<String>>(7)?,
                            r.get::<_, String>(8)?,
                            r.get::<_, String>(9)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| AppError::persistence("ERR_CO_GET", e.to_string()))?;
            match row {
                None => Ok(None),
                Some((
                    id,
                    ws_id,
                    display_name,
                    tally_company_name,
                    default_currency,
                    currency_scale,
                    fiscal_year_start,
                    fiscal_year_end,
                    created_at,
                    updated_at,
                )) => Ok(Some(CompanyProfileRecord {
                    id: CompanyId::parse(&id)
                        .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                    workspace_id: WorkspaceId::parse(&ws_id)
                        .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                    display_name,
                    tally_company_name,
                    default_currency,
                    currency_scale,
                    fiscal_year_start,
                    fiscal_year_end,
                    created_at,
                    updated_at,
                })),
            }
        })
    }

    pub fn list_company_summaries(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<Vec<CompanySummaryRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT cp.id, cp.display_name, cp.tally_company_name, cp.default_currency,
                            cp.fiscal_year_start, cp.fiscal_year_end,
                            (SELECT COUNT(*) FROM batches b WHERE b.company_id = cp.id) AS batch_count,
                            (SELECT COUNT(*) FROM canonical_vouchers cv WHERE cv.company_id = cp.id) AS voucher_count,
                            (SELECT COUNT(*) FROM masters m WHERE m.company_id = cp.id) AS master_count,
                            (SELECT MAX(b.created_at) FROM batches b WHERE b.company_id = cp.id) AS last_batch_at
                     FROM company_profiles cp
                     WHERE cp.workspace_id = ?1
                     ORDER BY cp.created_at DESC",
                )
                .map_err(|e| AppError::persistence("ERR_CO_SUMMARY", e.to_string()))?;
            let rows = stmt
                .query_map(params![workspace_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, i64>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, i64>(8)?,
                        r.get::<_, Option<String>>(9)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_CO_SUMMARY_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id_s,
                    display_name,
                    tally_company_name,
                    default_currency,
                    fiscal_year_start,
                    fiscal_year_end,
                    batch_count,
                    voucher_count,
                    master_count,
                    last_batch_at,
                ) = row.map_err(|e| AppError::persistence("ERR_CO_SUMMARY_R", e.to_string()))?;
                out.push(CompanySummaryRecord {
                    company_id: CompanyId::parse(&id_s)
                        .map_err(|e| AppError::persistence("ERR_CO_ID", e.to_string()))?,
                    display_name,
                    tally_company_name,
                    default_currency,
                    fiscal_year_start,
                    fiscal_year_end,
                    batch_count: batch_count.max(0) as usize,
                    voucher_count: voucher_count.max(0) as usize,
                    master_count: master_count.max(0) as usize,
                    last_batch_at,
                });
            }
            Ok(out)
        })
    }

    pub fn save_connection_profile(&self, rec: &TallyConnectionRecord) -> Result<()> {
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO tally_connection_profiles
                 (id, workspace_id, name, host, port, use_tls, allow_lan, lan_warning_acknowledged,
                  release_profile, connect_timeout_ms, request_timeout_ms, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   host = excluded.host,
                   port = excluded.port,
                   use_tls = excluded.use_tls,
                   allow_lan = excluded.allow_lan,
                   lan_warning_acknowledged = excluded.lan_warning_acknowledged,
                   release_profile = excluded.release_profile,
                   connect_timeout_ms = excluded.connect_timeout_ms,
                   request_timeout_ms = excluded.request_timeout_ms,
                   updated_at = excluded.updated_at",
                params![
                    rec.id.to_string(),
                    rec.workspace_id.to_string(),
                    rec.name,
                    rec.host,
                    rec.port,
                    i32::from(rec.use_tls),
                    i32::from(rec.allow_lan),
                    i32::from(rec.lan_warning_acknowledged),
                    rec.release_profile,
                    rec.connect_timeout_ms as i64,
                    rec.request_timeout_ms as i64,
                    rec.created_at,
                    rec.updated_at,
                ],
            )
            .map_err(|e| AppError::persistence("ERR_CONN_SAVE", e.to_string()))?;

            Self::insert_audit_tx(
                tx,
                rec.workspace_id,
                "tally_connection",
                &rec.id.to_string(),
                "connection.saved",
                "operator",
                &format!("Saved Tally connection '{}'", rec.name),
                "{}",
            )?;
            Ok(())
        })
    }

    pub fn list_connections(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<Vec<TallyConnectionRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, workspace_id, name, host, port, use_tls, allow_lan,
                            lan_warning_acknowledged, release_profile, connect_timeout_ms,
                            request_timeout_ms, created_at, updated_at
                     FROM tally_connection_profiles WHERE workspace_id = ?1 ORDER BY created_at DESC",
                )
                .map_err(|e| AppError::persistence("ERR_CONN_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![workspace_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, u16>(4)?,
                        r.get::<_, i32>(5)? != 0,
                        r.get::<_, i32>(6)? != 0,
                        r.get::<_, i32>(7)? != 0,
                        r.get::<_, String>(8)?,
                        r.get::<_, i64>(9)? as u64,
                        r.get::<_, i64>(10)? as u64,
                        r.get::<_, String>(11)?,
                        r.get::<_, String>(12)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_CONN_LIST_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (
                    id,
                    ws_id,
                    name,
                    host,
                    port,
                    use_tls,
                    allow_lan,
                    lan_warning_acknowledged,
                    release_profile,
                    connect_timeout_ms,
                    request_timeout_ms,
                    created_at,
                    updated_at,
                ) = row.map_err(|e| AppError::persistence("ERR_CONN_ROW", e.to_string()))?;
                out.push(TallyConnectionRecord {
                    id: ConnectionId::parse(&id)
                        .map_err(|e| AppError::persistence("ERR_CONN_ID", e.to_string()))?,
                    workspace_id: WorkspaceId::parse(&ws_id)
                        .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                    name,
                    host,
                    port,
                    use_tls,
                    allow_lan,
                    lan_warning_acknowledged,
                    release_profile,
                    connect_timeout_ms,
                    request_timeout_ms,
                    created_at,
                    updated_at,
                });
            }
            Ok(out)
        })
    }

    pub fn get_connection(
        &self,
        connection_id: ConnectionId,
    ) -> Result<Option<TallyConnectionRecord>> {
        self.db.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, workspace_id, name, host, port, use_tls, allow_lan,
                            lan_warning_acknowledged, release_profile, connect_timeout_ms,
                            request_timeout_ms, created_at, updated_at
                     FROM tally_connection_profiles WHERE id = ?1",
                    params![connection_id.to_string()],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, u16>(4)?,
                            r.get::<_, i32>(5)? != 0,
                            r.get::<_, i32>(6)? != 0,
                            r.get::<_, i32>(7)? != 0,
                            r.get::<_, String>(8)?,
                            r.get::<_, i64>(9)? as u64,
                            r.get::<_, i64>(10)? as u64,
                            r.get::<_, String>(11)?,
                            r.get::<_, String>(12)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| AppError::persistence("ERR_CONN_GET", e.to_string()))?;
            match row {
                None => Ok(None),
                Some((
                    id,
                    ws_id,
                    name,
                    host,
                    port,
                    use_tls,
                    allow_lan,
                    lan_warning_acknowledged,
                    release_profile,
                    connect_timeout_ms,
                    request_timeout_ms,
                    created_at,
                    updated_at,
                )) => Ok(Some(TallyConnectionRecord {
                    id: ConnectionId::parse(&id)
                        .map_err(|e| AppError::persistence("ERR_CONN_ID", e.to_string()))?,
                    workspace_id: WorkspaceId::parse(&ws_id)
                        .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                    name,
                    host,
                    port,
                    use_tls,
                    allow_lan,
                    lan_warning_acknowledged,
                    release_profile,
                    connect_timeout_ms,
                    request_timeout_ms,
                    created_at,
                    updated_at,
                })),
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_audit_event(
        &self,
        workspace_id: WorkspaceId,
        entity_type: &str,
        entity_id: &str,
        action: &str,
        actor: &str,
        summary: &str,
        metadata_json: &str,
    ) -> Result<AuditEventRecord> {
        let now = Utc::now().to_rfc3339();
        let id = AuditEventId::new();
        self.db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO audit_events
                 (id, workspace_id, entity_type, entity_id, action, actor, summary, metadata_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id.to_string(),
                    workspace_id.to_string(),
                    entity_type,
                    entity_id,
                    action,
                    actor,
                    summary,
                    metadata_json,
                    now
                ],
            )
            .map_err(|e| AppError::persistence("ERR_AUDIT_INSERT", e.to_string()))?;
            Ok(())
        })?;
        Ok(AuditEventRecord {
            id,
            workspace_id,
            entity_type: entity_type.to_owned(),
            entity_id: entity_id.to_owned(),
            action: action.to_owned(),
            actor: actor.to_owned(),
            summary: summary.to_owned(),
            metadata_json: metadata_json.to_owned(),
            created_at: now,
        })
    }

    pub fn list_audit_events(
        &self,
        workspace_id: WorkspaceId,
        limit: usize,
    ) -> Result<Vec<AuditEventRecord>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, workspace_id, entity_type, entity_id, action, actor, summary, metadata_json, created_at
                     FROM audit_events WHERE workspace_id = ?1 ORDER BY created_at DESC LIMIT ?2",
                )
                .map_err(|e| AppError::persistence("ERR_AUDIT_LIST", e.to_string()))?;
            let rows = stmt
                .query_map(params![workspace_id.to_string(), limit as i64], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                    ))
                })
                .map_err(|e| AppError::persistence("ERR_AUDIT_LIST_Q", e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (id, ws_id, entity_type, entity_id, action, actor, summary, metadata_json, created_at) =
                    row.map_err(|e| AppError::persistence("ERR_AUDIT_ROW", e.to_string()))?;
                out.push(AuditEventRecord {
                    id: AuditEventId::parse(&id)
                        .map_err(|e| AppError::persistence("ERR_AUDIT_ID", e.to_string()))?,
                    workspace_id: WorkspaceId::parse(&ws_id)
                        .map_err(|e| AppError::persistence("ERR_WS_ID", e.to_string()))?,
                    entity_type,
                    entity_id,
                    action,
                    actor,
                    summary,
                    metadata_json,
                    created_at,
                });
            }
            Ok(out)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_audit_tx(
        tx: &rusqlite::Transaction<'_>,
        workspace_id: WorkspaceId,
        entity_type: &str,
        entity_id: &str,
        action: &str,
        actor: &str,
        summary: &str,
        metadata_json: &str,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO audit_events
             (id, workspace_id, entity_type, entity_id, action, actor, summary, metadata_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                AuditEventId::new().to_string(),
                workspace_id.to_string(),
                entity_type,
                entity_id,
                action,
                actor,
                summary,
                metadata_json,
                Utc::now().to_rfc3339()
            ],
        )
        .map_err(|e| AppError::persistence("ERR_AUDIT_TX_INSERT", e.to_string()))?;
        Ok(())
    }
}
