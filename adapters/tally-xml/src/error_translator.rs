use serde::{Deserialize, Serialize};

/// Actionable explanation for a raw Tally `<LINEERROR>` message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslatedTallyError {
    pub raw: String,
    pub category: String,
    pub summary: String,
    pub suggested_fix: String,
}

/// Translates a raw Tally XML `<LINEERROR>` string into a structured, human-readable diagnosis.
#[must_use]
pub fn translate_line_error(raw: &str) -> TranslatedTallyError {
    let lower = raw.trim().to_ascii_lowercase();

    if (lower.contains("ledger") || lower.contains("master") || lower.contains("group"))
        && (lower.contains("does not exist")
            || lower.contains("not found")
            || lower.contains("could not find")
            || lower.contains("unknown"))
    {
        return TranslatedTallyError {
            raw: raw.to_owned(),
            category: "MissingMaster".to_owned(),
            summary: "Target Ledger or Master does not exist in Tally".to_owned(),
            suggested_fix: "Fetch latest Tally masters or rename/propose this ledger in Master-Data Manager before retrying.".to_owned(),
        };
    }

    if lower.contains("date")
        && (lower.contains("period")
            || lower.contains("financial year")
            || lower.contains("out of")
            || lower.contains("books beginning")
            || lower.contains("below"))
    {
        return TranslatedTallyError {
            raw: raw.to_owned(),
            category: "DateOutOfPeriod".to_owned(),
            summary: "Voucher date falls outside Tally's active company period".to_owned(),
            suggested_fix: "Check the Company accounting period in Tally (Alt+F2) or adjust the voucher date inline in Voucher Explorer.".to_owned(),
        };
    }

    if lower.contains("debit") && lower.contains("credit")
        || lower.contains("do not match")
        || lower.contains("unbalanced")
        || lower.contains("total mismatch")
    {
        return TranslatedTallyError {
            raw: raw.to_owned(),
            category: "UnbalancedVoucher".to_owned(),
            summary: "Tally rejected the voucher because Debit and Credit totals do not match".to_owned(),
            suggested_fix: "Use Auto Round-Off or edit the voucher entries in Voucher Explorer so Dr equals Cr cleanly.".to_owned(),
        };
    }

    if lower.contains("duplicate") || lower.contains("already exists") {
        return TranslatedTallyError {
            raw: raw.to_owned(),
            category: "DuplicateVoucher".to_owned(),
            summary: "A voucher with this number or GUID already exists in Tally".to_owned(),
            suggested_fix: "Check Tally DayBook to confirm whether the voucher was already imported before creating a duplicate.".to_owned(),
        };
    }

    if lower.contains("gstin") || lower.contains("hsn") || lower.contains("gst") {
        return TranslatedTallyError {
            raw: raw.to_owned(),
            category: "GstCompliance".to_owned(),
            summary: "Tally rejected GST/tax metadata on this voucher".to_owned(),
            suggested_fix: "Verify Party GSTIN, Place of Supply, HSN/SAC, and CGST/SGST/IGST ledgers in Validation Centre.".to_owned(),
        };
    }

    if lower.contains("company")
        && (lower.contains("not open")
            || lower.contains("not loaded")
            || lower.contains("does not exist"))
    {
        return TranslatedTallyError {
            raw: raw.to_owned(),
            category: "CompanyContext".to_owned(),
            summary: "Target Tally company is not open or does not match SVCURRENTCOMPANY".to_owned(),
            suggested_fix: "Open the exact target company inside Tally and verify Tally Company Name in Company Profile.".to_owned(),
        };
    }

    TranslatedTallyError {
        raw: raw.to_owned(),
        category: "TallyImportError".to_owned(),
        summary: raw.trim().to_owned(),
        suggested_fix: "Inspect the raw Tally response message and verify master names, dates, and voucher type configuration.".to_owned(),
    }
}

/// Translates a slice of raw `<LINEERROR>` strings in order.
#[must_use]
pub fn translate_line_errors(raws: &[String]) -> Vec<TranslatedTallyError> {
    raws.iter().map(|r| translate_line_error(r)).collect()
}
