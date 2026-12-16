use crate::capabilities::TallyReleaseProfile;
use common::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndpointConfig {
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub allow_lan: bool,
    pub lan_warning_acknowledged: bool,
    pub release_profile: TallyReleaseProfile,
    pub connect_timeout_ms: u64,
    pub request_timeout_ms: u64,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: 9000,
            use_tls: false,
            allow_lan: false,
            lan_warning_acknowledged: false,
            release_profile: TallyReleaseProfile::TallyPrime1To6,
            connect_timeout_ms: 5_000,
            request_timeout_ms: 30_000,
        }
    }
}

impl EndpointConfig {
    /// Validates host, port, loopback vs explicit-LAN policy, and timeouts.
    pub fn validate(&self) -> Result<()> {
        let h = self.host.trim();
        if h.is_empty() {
            return Err(AppError::security(
                "ERR_ENDPOINT_HOST_EMPTY",
                "Tally host cannot be empty",
            ));
        }
        if h.contains('/')
            || h.contains('\\')
            || h.contains('@')
            || h.contains('?')
            || h.contains('#')
            || h.chars().any(char::is_whitespace)
        {
            return Err(AppError::security(
                "ERR_ENDPOINT_HOST_INVALID",
                "Tally host must be a bare hostname or IP address without schemes, paths, or credentials",
            ));
        }
        if self.port == 0 {
            return Err(AppError::validation(
                "ERR_ENDPOINT_PORT_ZERO",
                "Tally port must be between 1 and 65535",
            ));
        }
        if !(is_loopback_host(h) || (self.allow_lan && self.lan_warning_acknowledged)) {
            return Err(AppError::security(
                "ERR_ENDPOINT_LAN_NOT_CONFIRMED",
                "Non-localhost Tally endpoints require explicit LAN enablement and warning acknowledgment",
            ));
        }
        if self.connect_timeout_ms == 0 || self.request_timeout_ms == 0 {
            return Err(AppError::validation(
                "ERR_ENDPOINT_TIMEOUT_ZERO",
                "Connection and request timeouts must be > 0 ms",
            ));
        }
        Ok(())
    }

    pub fn base_url(&self) -> Result<String> {
        self.validate()?;
        let scheme = if self.use_tls { "https" } else { "http" };
        let h = self.host.trim();
        let formatted_host = if h.contains(':') && !h.starts_with('[') {
            format!("[{h}]")
        } else {
            h.to_owned()
        };
        Ok(format!("{scheme}://{formatted_host}:{}", self.port))
    }
}

#[must_use]
pub fn is_loopback_host(host: &str) -> bool {
    let trimmed = host.trim();
    if trimmed.eq_ignore_ascii_case("localhost") {
        return true;
    }
    trimmed
        .parse::<IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localhost_is_allowed_by_default_and_lan_requires_explicit_ack() {
        let def = EndpointConfig::default();
        assert_eq!(def.base_url().unwrap(), "http://127.0.0.1:9000");

        let lan = EndpointConfig {
            host: "192.168.1.50".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            lan.validate().unwrap_err().code(),
            "ERR_ENDPOINT_LAN_NOT_CONFIRMED"
        );

        let lan_ok = EndpointConfig {
            host: "192.168.1.50".to_owned(),
            allow_lan: true,
            lan_warning_acknowledged: true,
            ..Default::default()
        };
        assert_eq!(lan_ok.base_url().unwrap(), "http://192.168.1.50:9000");
    }

    #[test]
    fn blocks_url_injection_in_host() {
        let bad = EndpointConfig {
            host: "127.0.0.1:80@evil.com/path".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            bad.validate().unwrap_err().code(),
            "ERR_ENDPOINT_HOST_INVALID"
        );
    }
}
