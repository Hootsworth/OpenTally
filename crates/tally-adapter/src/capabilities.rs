use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TallyReleaseProfile {
    /// Tally.ERP 9 6.x series (XML only, supports legacy <RESPONSE> and <IMPORTRESULT>).
    #[serde(rename = "TallyErp9_6x")]
    TallyErp9_6x,
    /// TallyPrime 1.x through 6.x (XML import/export, <IMPORTRESULT>).
    #[default]
    #[serde(rename = "TallyPrime_1_to_6")]
    TallyPrime1To6,
    /// TallyPrime 7.0+ (XML + native JSON import/export).
    #[serde(rename = "TallyPrime_7_Plus")]
    TallyPrime7Plus,
}

impl TallyReleaseProfile {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TallyErp9_6x => "TallyErp9_6x",
            Self::TallyPrime1To6 => "TallyPrime_1_to_6",
            Self::TallyPrime7Plus => "TallyPrime_7_Plus",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "TallyErp9_6x" | "TallyErp96x" => Self::TallyErp9_6x,
            "TallyPrime_7_Plus" | "TallyPrime7Plus" => Self::TallyPrime7Plus,
            _ => Self::TallyPrime1To6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilitySet {
    pub profile: TallyReleaseProfile,
    pub supports_xml_import: bool,
    pub supports_xml_export: bool,
    pub supports_native_json: bool,
    pub supports_company_query: bool,
    pub supports_master_query: bool,
    pub supports_voucher_verify: bool,
}

impl CapabilitySet {
    #[must_use]
    pub const fn for_profile(profile: TallyReleaseProfile) -> Self {
        match profile {
            TallyReleaseProfile::TallyErp9_6x => Self {
                profile,
                supports_xml_import: true,
                supports_xml_export: true,
                supports_native_json: false,
                supports_company_query: true,
                supports_master_query: true,
                supports_voucher_verify: true,
            },
            TallyReleaseProfile::TallyPrime1To6 => Self {
                profile,
                supports_xml_import: true,
                supports_xml_export: true,
                supports_native_json: false,
                supports_company_query: true,
                supports_master_query: true,
                supports_voucher_verify: true,
            },
            TallyReleaseProfile::TallyPrime7Plus => Self {
                profile,
                supports_xml_import: true,
                supports_xml_export: true,
                supports_native_json: true,
                supports_company_query: true,
                supports_master_query: true,
                supports_voucher_verify: true,
            },
        }
    }
}
