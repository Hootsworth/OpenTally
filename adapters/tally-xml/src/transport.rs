use common::{AppError, Result};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tally_adapter::EndpointConfig;
use tokio::sync::Mutex;

/// Serializes HTTP writes per target company so concurrent jobs cannot interleave imports.
#[derive(Default)]
pub struct CompanyWriteLocks {
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl CompanyWriteLocks {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn lock_for(&self, company_name: &str) -> Arc<Mutex<()>> {
        let mut guard = self.locks.lock().await;
        let key = company_name.trim().to_ascii_lowercase();
        guard
            .entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }
}

pub async fn post_xml(cfg: &EndpointConfig, xml_body: &str) -> Result<(u16, Vec<u8>)> {
    let url = cfg.base_url()?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_millis(cfg.connect_timeout_ms))
        .timeout(Duration::from_millis(cfg.request_timeout_ms))
        .build()
        .map_err(|e| {
            AppError::tally_adapter(
                "ERR_HTTP_CLIENT",
                format!("Failed to build HTTP client: {e}"),
            )
        })?;

    tracing::info!(
        host = %cfg.host,
        port = cfg.port,
        payload_bytes = xml_body.len(),
        "Dispatching sanitized Tally XML HTTP request"
    );

    let resp = client
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "text/xml;charset=utf-8")
        .body(xml_body.to_owned())
        .send()
        .await
        .map_err(|e| {
            let code = if e.is_timeout() {
                "ERR_TALLY_HTTP_TIMEOUT"
            } else if e.is_connect() {
                "ERR_TALLY_HTTP_CONNECT"
            } else {
                "ERR_TALLY_HTTP_SEND"
            };
            AppError::tally_adapter(code, format!("Tally HTTP request failed: {e}"))
        })?;

    let status = resp.status().as_u16();
    let bytes = resp.bytes().await.map_err(|e| {
        AppError::tally_adapter(
            "ERR_TALLY_HTTP_READ_UNCERTAIN",
            format!("Failed reading Tally HTTP response body: {e}"),
        )
    })?;

    Ok((status, bytes.to_vec()))
}
