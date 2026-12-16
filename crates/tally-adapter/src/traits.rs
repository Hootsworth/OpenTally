use crate::capabilities::{CapabilitySet, TallyReleaseProfile};
use crate::config::EndpointConfig;
use accounting::CanonicalVoucher;
use async_trait::async_trait;
use common::{CompanyId, Result};
use master_data::MasterEntity;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterFormat {
    Xml,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedPayload {
    pub format: AdapterFormat,
    pub content_type: String,
    pub body: String,
    pub sha256: String,
    pub record_count: usize,
}

impl PreparedPayload {
    #[must_use]
    pub fn new(
        format: AdapterFormat,
        content_type: &str,
        body: String,
        record_count: usize,
    ) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(body.as_bytes());
        let sha256 = hex::encode(hasher.finalize());
        Self {
            format,
            content_type: content_type.to_owned(),
            body,
            sha256,
            record_count,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResponseOutcomeKind {
    Clear,
    PartialOrErrors,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportResponseSummary {
    pub http_status: Option<u16>,
    pub outcome_kind: ResponseOutcomeKind,
    pub created: usize,
    pub altered: usize,
    pub deleted: usize,
    pub combined: usize,
    pub ignored: usize,
    pub errors: usize,
    pub cancelled: usize,
    pub exceptions: usize,
    pub last_vch_id: Option<String>,
    pub last_mid: Option<String>,
    pub line_errors: Vec<String>,
    pub raw_sha256: String,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionTestResult {
    pub reachable: bool,
    pub active_company: Option<String>,
    pub companies: Vec<String>,
    pub capabilities: CapabilitySet,
    pub notes: String,
}

#[async_trait]
pub trait TallyAdapter: Send + Sync {
    fn adapter_name(&self) -> &'static str;

    fn capabilities(&self, profile: TallyReleaseProfile) -> CapabilitySet;

    async fn probe_capabilities(&self, cfg: &EndpointConfig) -> Result<CapabilitySet>;

    async fn test_connection(&self, cfg: &EndpointConfig) -> Result<ConnectionTestResult>;

    async fn verify_active_company(
        &self,
        cfg: &EndpointConfig,
        expected_company: &str,
    ) -> Result<bool>;

    async fn fetch_masters(
        &self,
        cfg: &EndpointConfig,
        company_id: CompanyId,
        company_name: &str,
    ) -> Result<Vec<MasterEntity>>;

    fn prepare_masters_payload(
        &self,
        company_name: &str,
        masters: &[MasterEntity],
        profile: TallyReleaseProfile,
    ) -> Result<PreparedPayload>;

    fn prepare_vouchers_payload(
        &self,
        company_name: &str,
        vouchers: &[CanonicalVoucher],
        profile: TallyReleaseProfile,
    ) -> Result<PreparedPayload>;

    async fn submit_payload(
        &self,
        cfg: &EndpointConfig,
        company_name: &str,
        payload: &PreparedPayload,
    ) -> Result<ImportResponseSummary>;

    fn parse_response(&self, raw_bytes: &[u8]) -> Result<ImportResponseSummary>;

    async fn verify_import(
        &self,
        cfg: &EndpointConfig,
        company_name: &str,
        expected_guids: &[String],
    ) -> Result<Vec<String>>;
}
