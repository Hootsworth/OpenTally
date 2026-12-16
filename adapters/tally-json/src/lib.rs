//! Capability-gated Tally JSON adapter targeting TallyPrime Release 7.0+.
//! Older Tally releases (Tally.ERP 9, TallyPrime 1.x–6.x) honestly return `UnsupportedCapability`.

use accounting::{CanonicalVoucher, EntryDirection};
use async_trait::async_trait;
use common::{AppError, CompanyId, Result};
use master_data::{sort_masters_for_import, MasterEntity};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tally_adapter::{
    AdapterFormat, CapabilitySet, ConnectionTestResult, EndpointConfig, ImportResponseSummary,
    PreparedPayload, ResponseOutcomeKind, TallyAdapter, TallyReleaseProfile,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TallyJsonEnvelope<T> {
    pub tallymessage: T,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TallyJsonMasterPayload {
    pub company: String,
    pub report: String,
    pub masters: Vec<TallyJsonMaster>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TallyJsonMaster {
    pub kind: String,
    pub action: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TallyJsonVoucherPayload {
    pub company: String,
    pub report: String,
    pub vouchers: Vec<TallyJsonVoucher>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TallyJsonVoucher {
    pub guid: String,
    pub action: String,
    pub voucher_type: String,
    pub date: String,
    pub voucher_number: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub party_ledger: Option<String>,
    pub narration: String,
    pub ledger_entries: Vec<TallyJsonLedgerEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TallyJsonLedgerEntry {
    pub ledger_name: String,
    pub is_deemed_positive: bool,
    /// Signed decimal string matching Tally sign rules (negative for Debit, positive for Credit).
    pub amount: String,
}

#[derive(Default)]
pub struct TallyJsonAdapter;

impl TallyJsonAdapter {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    fn require_json_capability(profile: TallyReleaseProfile) -> Result<()> {
        let caps = CapabilitySet::for_profile(profile);
        if !caps.supports_native_json {
            return Err(AppError::unsupported(
                "ERR_JSON_UNSUPPORTED_RELEASE",
                format!(
                    "Native Tally JSON is only supported on TallyPrime 7.0+; configured profile {:?} requires Tally XML",
                    profile
                ),
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl TallyAdapter for TallyJsonAdapter {
    fn adapter_name(&self) -> &'static str {
        "tally-json"
    }

    fn capabilities(&self, profile: TallyReleaseProfile) -> CapabilitySet {
        CapabilitySet::for_profile(profile)
    }

    async fn probe_capabilities(&self, cfg: &EndpointConfig) -> Result<CapabilitySet> {
        cfg.validate()?;
        Ok(CapabilitySet::for_profile(cfg.release_profile))
    }

    async fn test_connection(&self, cfg: &EndpointConfig) -> Result<ConnectionTestResult> {
        Self::require_json_capability(cfg.release_profile)?;
        let url = cfg.base_url()?;
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(cfg.connect_timeout_ms))
            .timeout(Duration::from_millis(cfg.request_timeout_ms))
            .build()
            .map_err(|e| AppError::tally_adapter("ERR_HTTP_CLIENT", e.to_string()))?;

        let resp = client.get(&url).send().await.map_err(|e| {
            AppError::tally_adapter(
                "ERR_JSON_CONNECT",
                format!("Tally JSON endpoint unreachable: {e}"),
            )
        })?;
        Ok(ConnectionTestResult {
            reachable: resp.status().is_success(),
            active_company: None,
            companies: Vec::new(),
            capabilities: CapabilitySet::for_profile(cfg.release_profile),
            notes: format!(
                "HTTP {} from endpoint (live TallyPrime 7.0+ JSON schema verification required)",
                resp.status()
            ),
        })
    }

    async fn verify_active_company(
        &self,
        cfg: &EndpointConfig,
        _expected_company: &str,
    ) -> Result<bool> {
        Self::require_json_capability(cfg.release_profile)?;
        Err(AppError::unsupported(
            "ERR_JSON_COMPANY_VERIFY_UNSUPPORTED",
            "Use Tally XML adapter for active company verification",
        ))
    }

    async fn fetch_masters(
        &self,
        cfg: &EndpointConfig,
        _company_id: CompanyId,
        _company_name: &str,
    ) -> Result<Vec<MasterEntity>> {
        Self::require_json_capability(cfg.release_profile)?;
        Err(AppError::unsupported(
            "ERR_JSON_FETCH_MASTERS_UNSUPPORTED",
            "Use Tally XML adapter to fetch master snapshots",
        ))
    }

    fn prepare_masters_payload(
        &self,
        company_name: &str,
        masters: &[MasterEntity],
        profile: TallyReleaseProfile,
    ) -> Result<PreparedPayload> {
        Self::require_json_capability(profile)?;
        if company_name.trim().is_empty() {
            return Err(AppError::validation(
                "ERR_TALLY_COMPANY_EMPTY",
                "Target Tally company name cannot be empty",
            ));
        }
        let ordered = sort_masters_for_import(masters)?;
        let payload = TallyJsonEnvelope {
            tallymessage: TallyJsonMasterPayload {
                company: company_name.to_owned(),
                report: "All Masters".to_owned(),
                masters: ordered
                    .iter()
                    .map(|m| TallyJsonMaster {
                        kind: m.kind.as_str().to_owned(),
                        action: "Create".to_owned(),
                        name: m.name.clone(),
                        parent: m.parent_name.clone(),
                    })
                    .collect(),
            },
        };
        let body = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::tally_adapter("ERR_JSON_SER", e.to_string()))?;
        Ok(PreparedPayload::new(
            AdapterFormat::Json,
            "application/json",
            body,
            masters.len(),
        ))
    }

    fn prepare_vouchers_payload(
        &self,
        company_name: &str,
        vouchers: &[CanonicalVoucher],
        profile: TallyReleaseProfile,
    ) -> Result<PreparedPayload> {
        Self::require_json_capability(profile)?;
        if company_name.trim().is_empty() {
            return Err(AppError::validation(
                "ERR_TALLY_COMPANY_EMPTY",
                "Target Tally company name cannot be empty",
            ));
        }
        let mut json_vouchers = Vec::with_capacity(vouchers.len());
        for v in vouchers {
            if !v.is_balanced()? {
                return Err(AppError::accounting(
                    "ERR_JSON_UNBALANCED_VOUCHER",
                    format!("Refusing to serialize unbalanced voucher {}", v.id),
                ));
            }
            let ledger_entries = v
                .entries
                .iter()
                .map(|e| {
                    let (deemed, signed_amt) = match e.direction {
                        EntryDirection::Debit => {
                            (true, format!("-{}", e.amount.to_canonical_string()))
                        }
                        EntryDirection::Credit => (false, e.amount.to_canonical_string()),
                    };
                    TallyJsonLedgerEntry {
                        ledger_name: e.ledger.ledger_name.clone(),
                        is_deemed_positive: deemed,
                        amount: signed_amt,
                    }
                })
                .collect();

            json_vouchers.push(TallyJsonVoucher {
                guid: format!("openTally-{}", v.id),
                action: "Create".to_owned(),
                voucher_type: v.voucher_type.as_str().to_owned(),
                date: v.voucher_date.format("%Y%m%d").to_string(),
                voucher_number: v.voucher_number.clone(),
                party_ledger: v.party_ledger.as_ref().map(|p| p.ledger_name.clone()),
                narration: v.narration.clone(),
                ledger_entries,
            });
        }

        let payload = TallyJsonEnvelope {
            tallymessage: TallyJsonVoucherPayload {
                company: company_name.to_owned(),
                report: "Vouchers".to_owned(),
                vouchers: json_vouchers,
            },
        };
        let body = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::tally_adapter("ERR_JSON_SER", e.to_string()))?;
        Ok(PreparedPayload::new(
            AdapterFormat::Json,
            "application/json",
            body,
            vouchers.len(),
        ))
    }

    async fn submit_payload(
        &self,
        cfg: &EndpointConfig,
        _company_name: &str,
        payload: &PreparedPayload,
    ) -> Result<ImportResponseSummary> {
        Self::require_json_capability(cfg.release_profile)?;
        if payload.format != AdapterFormat::Json {
            return Err(AppError::unsupported(
                "ERR_JSON_ADAPTER_FORMAT",
                "TallyJsonAdapter only accepts JSON payloads",
            ));
        }
        let url = cfg.base_url()?;
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(cfg.connect_timeout_ms))
            .timeout(Duration::from_millis(cfg.request_timeout_ms))
            .build()
            .map_err(|e| AppError::tally_adapter("ERR_HTTP_CLIENT", e.to_string()))?;

        let resp = client
            .post(&url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(payload.body.clone())
            .send()
            .await
            .map_err(|e| {
                AppError::tally_adapter("ERR_JSON_POST", format!("Tally JSON POST failed: {e}"))
            })?;
        let status = resp.status().as_u16();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AppError::tally_adapter("ERR_JSON_READ_UNCERTAIN", e.to_string()))?;
        let mut parsed = self.parse_response(&bytes)?;
        parsed.http_status = Some(status);
        Ok(parsed)
    }

    fn parse_response(&self, raw_bytes: &[u8]) -> Result<ImportResponseSummary> {
        let mut hasher = Sha256::new();
        hasher.update(raw_bytes);
        let raw_sha256 = hex::encode(hasher.finalize());

        #[derive(Deserialize)]
        struct JsonResp {
            created: Option<usize>,
            altered: Option<usize>,
            deleted: Option<usize>,
            ignored: Option<usize>,
            errors: Option<usize>,
            #[serde(default)]
            line_errors: Vec<String>,
        }

        match serde_json::from_slice::<JsonResp>(raw_bytes) {
            Ok(r) => {
                let created = r.created.unwrap_or(0);
                let altered = r.altered.unwrap_or(0);
                let deleted = r.deleted.unwrap_or(0);
                let ignored = r.ignored.unwrap_or(0);
                let errors = r.errors.unwrap_or(0);
                let has_any = r.created.is_some()
                    || r.altered.is_some()
                    || r.errors.is_some()
                    || r.ignored.is_some();
                let outcome_kind = if !has_any {
                    ResponseOutcomeKind::Uncertain
                } else if errors > 0 || !r.line_errors.is_empty() || ignored > 0 {
                    ResponseOutcomeKind::PartialOrErrors
                } else {
                    ResponseOutcomeKind::Clear
                };
                Ok(ImportResponseSummary {
                    http_status: None,
                    outcome_kind,
                    created,
                    altered,
                    deleted,
                    combined: 0,
                    ignored,
                    errors,
                    cancelled: 0,
                    exceptions: 0,
                    last_vch_id: None,
                    last_mid: None,
                    line_errors: r.line_errors,
                    raw_sha256,
                    notes: "Parsed Tally JSON response".to_owned(),
                })
            }
            Err(_) => Ok(ImportResponseSummary {
                http_status: None,
                outcome_kind: ResponseOutcomeKind::Uncertain,
                created: 0,
                altered: 0,
                deleted: 0,
                combined: 0,
                ignored: 0,
                errors: 0,
                cancelled: 0,
                exceptions: 0,
                last_vch_id: None,
                last_mid: None,
                line_errors: vec!["Non-JSON or unparseable response; outcome uncertain".to_owned()],
                raw_sha256,
                notes: "Failed parsing JSON response; outcome uncertain".to_owned(),
            }),
        }
    }

    async fn verify_import(
        &self,
        cfg: &EndpointConfig,
        _company_name: &str,
        _expected_guids: &[String],
    ) -> Result<Vec<String>> {
        Self::require_json_capability(cfg.release_profile)?;
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_adapter_honestly_rejects_pre_7_releases() {
        let adapter = TallyJsonAdapter::new();
        let err = adapter
            .prepare_vouchers_payload("Test Co", &[], TallyReleaseProfile::TallyPrime1To6)
            .unwrap_err();
        assert_eq!(err.code(), "ERR_JSON_UNSUPPORTED_RELEASE");

        let ok = adapter
            .prepare_vouchers_payload("Test Co", &[], TallyReleaseProfile::TallyPrime7Plus)
            .unwrap();
        assert_eq!(ok.format, AdapterFormat::Json);
    }
}
