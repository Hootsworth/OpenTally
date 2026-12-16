use crate::parser::{parse_companies_xml, parse_import_response_xml, parse_masters_xml};
use crate::serializer::{
    build_list_companies_xml, build_list_ledgers_xml, build_verify_vouchers_xml,
    serialize_masters_xml, serialize_vouchers_xml,
};
use crate::transport::{post_xml, CompanyWriteLocks};
use accounting::CanonicalVoucher;
use async_trait::async_trait;
use common::{AppError, CompanyId, Result};
use master_data::MasterEntity;
use std::sync::Arc;
use tally_adapter::{
    AdapterFormat, CapabilitySet, ConnectionTestResult, EndpointConfig, ImportResponseSummary,
    PreparedPayload, TallyAdapter, TallyReleaseProfile,
};

#[derive(Default)]
pub struct TallyXmlAdapter {
    company_locks: Arc<CompanyWriteLocks>,
}

impl TallyXmlAdapter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl TallyAdapter for TallyXmlAdapter {
    fn adapter_name(&self) -> &'static str {
        "tally-xml"
    }

    fn capabilities(&self, profile: TallyReleaseProfile) -> CapabilitySet {
        CapabilitySet::for_profile(profile)
    }

    async fn probe_capabilities(&self, cfg: &EndpointConfig) -> Result<CapabilitySet> {
        cfg.validate()?;
        Ok(CapabilitySet::for_profile(cfg.release_profile))
    }

    async fn test_connection(&self, cfg: &EndpointConfig) -> Result<ConnectionTestResult> {
        let caps = self.probe_capabilities(cfg).await?;
        let query = build_list_companies_xml();
        let (status, bytes) = post_xml(cfg, &query).await?;
        if !(200..300).contains(&status) {
            return Err(AppError::tally_adapter(
                "ERR_TALLY_HTTP_STATUS",
                format!("Tally endpoint returned HTTP {status}"),
            ));
        }
        let companies = parse_companies_xml(&bytes).unwrap_or_default();
        let active_company = companies.first().cloned();
        Ok(ConnectionTestResult {
            reachable: true,
            active_company,
            companies,
            capabilities: caps,
            notes: "Connected over Tally XML HTTP interface".to_owned(),
        })
    }

    async fn verify_active_company(
        &self,
        cfg: &EndpointConfig,
        expected_company: &str,
    ) -> Result<bool> {
        let res = self.test_connection(cfg).await?;
        Ok(res
            .companies
            .iter()
            .any(|c| c.trim().eq_ignore_ascii_case(expected_company.trim())))
    }

    async fn fetch_masters(
        &self,
        cfg: &EndpointConfig,
        company_id: CompanyId,
        company_name: &str,
    ) -> Result<Vec<MasterEntity>> {
        let query = build_list_ledgers_xml(company_name);
        let (status, bytes) = post_xml(cfg, &query).await?;
        if !(200..300).contains(&status) {
            return Err(AppError::tally_adapter(
                "ERR_TALLY_FETCH_MASTERS",
                format!("Failed fetching masters: HTTP {status}"),
            ));
        }
        parse_masters_xml(company_id, &bytes)
    }

    fn prepare_masters_payload(
        &self,
        company_name: &str,
        masters: &[MasterEntity],
        _profile: TallyReleaseProfile,
    ) -> Result<PreparedPayload> {
        let xml = serialize_masters_xml(company_name, masters)?;
        Ok(PreparedPayload::new(
            AdapterFormat::Xml,
            "text/xml;charset=utf-8",
            xml,
            masters.len(),
        ))
    }

    fn prepare_vouchers_payload(
        &self,
        company_name: &str,
        vouchers: &[CanonicalVoucher],
        _profile: TallyReleaseProfile,
    ) -> Result<PreparedPayload> {
        let xml = serialize_vouchers_xml(company_name, vouchers)?;
        Ok(PreparedPayload::new(
            AdapterFormat::Xml,
            "text/xml;charset=utf-8",
            xml,
            vouchers.len(),
        ))
    }

    async fn submit_payload(
        &self,
        cfg: &EndpointConfig,
        company_name: &str,
        payload: &PreparedPayload,
    ) -> Result<ImportResponseSummary> {
        if payload.format != AdapterFormat::Xml {
            return Err(AppError::unsupported(
                "ERR_XML_ADAPTER_FORMAT",
                "TallyXmlAdapter only accepts XML payloads",
            ));
        }
        let lock = self.company_locks.lock_for(company_name).await;
        let _guard = lock.lock().await;
        let (status, bytes) = post_xml(cfg, &payload.body).await?;
        parse_import_response_xml(&bytes, Some(status))
    }

    fn parse_response(&self, raw_bytes: &[u8]) -> Result<ImportResponseSummary> {
        parse_import_response_xml(raw_bytes, None)
    }

    async fn verify_import(
        &self,
        cfg: &EndpointConfig,
        company_name: &str,
        expected_guids: &[String],
    ) -> Result<Vec<String>> {
        let query = build_verify_vouchers_xml(company_name);
        let (status, bytes) = post_xml(cfg, &query).await?;
        if !(200..300).contains(&status) {
            return Err(AppError::tally_adapter(
                "ERR_TALLY_VERIFY_HTTP",
                format!("Tally verification query failed with HTTP {status}"),
            ));
        }
        let text = crate::parser::decode_tally_bytes(&bytes)?;
        let confirmed: Vec<String> = expected_guids
            .iter()
            .filter(|guid| text.contains(guid.as_str()))
            .cloned()
            .collect();
        Ok(confirmed)
    }
}
