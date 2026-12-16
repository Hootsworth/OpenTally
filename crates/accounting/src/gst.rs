use crate::voucher::{
    CanonicalVoucher, EntryDirection, LedgerReference, PostingState, ValidationState, VoucherEntry,
};
use common::{Money, Result, VoucherEntryId};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

const GSTIN_ALPHABET: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// Maps an Indian GST 2-digit state/UT code to its official state/UT name.
#[must_use]
pub fn gst_state_name(code: &str) -> Option<&'static str> {
    match code.trim() {
        "01" => Some("Jammu & Kashmir"),
        "02" => Some("Himachal Pradesh"),
        "03" => Some("Punjab"),
        "04" => Some("Chandigarh"),
        "05" => Some("Uttarakhand"),
        "06" => Some("Haryana"),
        "07" => Some("Delhi"),
        "08" => Some("Rajasthan"),
        "09" => Some("Uttar Pradesh"),
        "10" => Some("Bihar"),
        "11" => Some("Sikkim"),
        "12" => Some("Arunachal Pradesh"),
        "13" => Some("Nagaland"),
        "14" => Some("Manipur"),
        "15" => Some("Mizoram"),
        "16" => Some("Tripura"),
        "17" => Some("Meghalaya"),
        "18" => Some("Assam"),
        "19" => Some("West Bengal"),
        "20" => Some("Jharkhand"),
        "21" => Some("Odisha"),
        "22" => Some("Chhattisgarh"),
        "23" => Some("Madhya Pradesh"),
        "24" => Some("Gujarat"),
        "25" => Some("Daman & Diu"),
        "26" => Some("Dadra & Nagar Haveli and Daman & Diu"),
        "27" => Some("Maharashtra"),
        "28" => Some("Andhra Pradesh (Old)"),
        "29" => Some("Karnataka"),
        "30" => Some("Goa"),
        "31" => Some("Lakshadweep"),
        "32" => Some("Kerala"),
        "33" => Some("Tamil Nadu"),
        "34" => Some("Puducherry"),
        "35" => Some("Andaman & Nicobar Islands"),
        "36" => Some("Telangana"),
        "37" => Some("Andhra Pradesh"),
        "38" => Some("Ladakh"),
        "97" => Some("Other Territory"),
        "99" => Some("Centre Jurisdiction"),
        _ => None,
    }
}

fn gstin_char_index(b: u8) -> Option<usize> {
    GSTIN_ALPHABET.iter().position(|&c| c == b)
}

/// Computes the 15th check character for the first 14 uppercase characters of an Indian GSTIN.
#[must_use]
pub fn compute_gstin_checksum(prefix14: &[u8]) -> Option<char> {
    if prefix14.len() != 14 {
        return None;
    }
    let mut sum = 0usize;
    for (idx, &ch) in prefix14.iter().enumerate() {
        let val = gstin_char_index(ch)?;
        let factor = if idx % 2 == 0 { 1 } else { 2 };
        let prod = val * factor;
        sum += (prod / 36) + (prod % 36);
    }
    let rem = sum % 36;
    let check_idx = (36 - rem) % 36;
    Some(GSTIN_ALPHABET[check_idx] as char)
}

/// Validates a 15-character Indian GSTIN (structure, state code, PAN pattern, `'Z'` marker, and Mod-36 checksum).
pub fn validate_gstin(gstin: &str) -> std::result::Result<(), String> {
    let norm = gstin.trim().to_ascii_uppercase();
    let bytes = norm.as_bytes();
    if bytes.len() != 15 {
        return Err(format!(
            "GSTIN '{gstin}' must be exactly 15 characters (found {})",
            bytes.len()
        ));
    }

    let state_code = &norm[0..2];
    if gst_state_name(state_code).is_none() {
        return Err(format!(
            "GSTIN '{norm}' has invalid state code '{state_code}'"
        ));
    }

    // Embedded PAN at indices 2..12: [A-Z]{5}[0-9]{4}[A-Z]
    let pan_valid = bytes[2..7].iter().all(|b| b.is_ascii_uppercase())
        && bytes[7..11].iter().all(|b| b.is_ascii_digit())
        && bytes[11].is_ascii_uppercase();
    if !pan_valid {
        return Err(format!(
            "GSTIN '{norm}' has invalid embedded PAN format in characters 3..12"
        ));
    }

    if !bytes[12].is_ascii_alphanumeric() || bytes[12] == b'0' {
        return Err(format!(
            "GSTIN '{norm}' has invalid entity number at position 13"
        ));
    }

    if bytes[13] != b'Z' {
        return Err(format!("GSTIN '{norm}' must contain 'Z' at position 14"));
    }

    if !bytes[14].is_ascii_alphanumeric() {
        return Err(format!(
            "GSTIN '{norm}' has non-alphanumeric checksum character"
        ));
    }

    let expected = compute_gstin_checksum(&bytes[..14])
        .ok_or_else(|| format!("GSTIN '{norm}' contains unsupported characters"))?;
    let actual = bytes[14] as char;
    if actual != expected {
        return Err(format!(
            "GSTIN '{norm}' failed checksum validation (expected '{expected}', found '{actual}')"
        ));
    }

    Ok(())
}

/// Configuration for automatic round-off ledger insertion within an explicit decimal tolerance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundOffConfig {
    pub enabled: bool,
    pub ledger_name: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub max_tolerance: Decimal,
}

impl Default for RoundOffConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            ledger_name: "Round Off".to_owned(),
            max_tolerance: Decimal::new(100, 2), // 1.00 unit in voucher currency
        }
    }
}

/// Inserts a balancing `Round Off` entry into an unposted voucher when debit/credit difference is
/// within `cfg.max_tolerance`. Returns `Ok(true)` if modified, `Ok(false)` otherwise.
pub fn apply_voucher_round_off(
    voucher: &mut CanonicalVoucher,
    cfg: &RoundOffConfig,
) -> Result<bool> {
    if !cfg.enabled
        || voucher.posting_state != PostingState::Unposted
        || cfg.ledger_name.trim().is_empty()
    {
        return Ok(false);
    }

    let dr = voucher.total_debits()?;
    let cr = voucher.total_credits()?;
    if dr == cr {
        return Ok(false);
    }

    let diff = dr.amount() - cr.amount();
    if diff.abs() > cfg.max_tolerance {
        return Ok(false);
    }

    let direction = if diff.is_sign_negative() {
        EntryDirection::Debit
    } else {
        EntryDirection::Credit
    };
    let round_amt = Money::new(diff.abs(), voucher.currency.clone())?;

    voucher.entries.push(VoucherEntry {
        id: VoucherEntryId::new(),
        ledger: LedgerReference::unresolved(cfg.ledger_name.trim()),
        direction,
        amount: round_amt,
        is_party_line: false,
        bill_allocations: Vec::new(),
        cost_centre_allocations: Vec::new(),
        source_row_ids: voucher.provenance.source_row_ids.clone(),
    });
    if !voucher.grouping_explanation.contains("Auto Round-Off") {
        voucher.grouping_explanation.push_str(" + Auto Round-Off");
    }
    voucher.validation_state = ValidationState::Pending;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invariants::check_voucher_invariants;
    use crate::voucher::{VoucherProvenance, VoucherType};
    use chrono::NaiveDate;
    use common::{CompanyId, CurrencyCode, ImportJobId, VoucherId};

    fn make_valid_gstin(prefix14: &str) -> String {
        let chk = compute_gstin_checksum(prefix14.as_bytes()).unwrap();
        format!("{prefix14}{chk}")
    }

    fn unbalanced_voucher(dr: &str, cr: &str) -> CanonicalVoucher {
        let cur = CurrencyCode::inr();
        CanonicalVoucher {
            id: VoucherId::new(),
            company_id: CompanyId::new(),
            voucher_type: VoucherType::Sales,
            voucher_number: "INV-RO-1".to_owned(),
            reference: String::new(),
            voucher_date: NaiveDate::from_ymd_opt(2026, 4, 15).unwrap(),
            party_ledger: Some(LedgerReference::unresolved("Acme Corp")),
            narration: "Round off test".to_owned(),
            currency: cur.clone(),
            entries: vec![
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Acme Corp"),
                    direction: EntryDirection::Debit,
                    amount: Money::parse_decimal_str(dr, cur.clone()).unwrap(),
                    is_party_line: true,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Sales"),
                    direction: EntryDirection::Credit,
                    amount: Money::parse_decimal_str(cr, cur).unwrap(),
                    is_party_line: false,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
            ],
            tax_details: vec![],
            inventory_lines: vec![],
            provenance: VoucherProvenance {
                import_job_id: ImportJobId::new(),
                worksheet_name: "Sheet1".to_owned(),
                source_row_ids: vec![],
                row_numbers: vec![2],
                cell_refs: vec![],
            },
            grouping_key: "INV-RO-1".to_owned(),
            grouping_explanation: "Exact".to_owned(),
            validation_state: ValidationState::Pending,
            posting_state: PostingState::Unposted,
        }
    }

    #[test]
    fn validates_gstin_state_format_and_checksum() {
        let valid_mh = make_valid_gstin("27AAPFU0939F1Z");
        assert!(validate_gstin(&valid_mh).is_ok());
        assert_eq!(gst_state_name("27"), Some("Maharashtra"));
        assert_eq!(gst_state_name("29"), Some("Karnataka"));

        // Wrong checksum char
        let mut bad_chk = valid_mh.clone();
        let last = bad_chk.pop().unwrap();
        bad_chk.push(if last == 'A' { 'B' } else { 'A' });
        assert!(validate_gstin(&bad_chk).is_err());

        // Invalid state code
        let bad_state = make_valid_gstin("98AAPFU0939F1Z");
        assert!(validate_gstin(&bad_state).is_err());

        // Wrong length
        assert!(validate_gstin("27AAPFU0939F1Z").is_err());
    }

    #[test]
    fn round_off_balances_within_tolerance_and_skips_beyond_tolerance() {
        let cfg = RoundOffConfig::default();

        // Credit-short by 0.40
        let mut v_cr_short = unbalanced_voucher("1180.00", "1179.60");
        assert!(apply_voucher_round_off(&mut v_cr_short, &cfg).unwrap());
        assert!(check_voucher_invariants(&v_cr_short).is_empty());
        assert_eq!(v_cr_short.entries.len(), 3);
        assert_eq!(v_cr_short.entries[2].direction, EntryDirection::Credit);
        assert_eq!(v_cr_short.entries[2].amount.to_canonical_string(), "0.40");

        // Debit-short by 0.35
        let mut v_dr_short = unbalanced_voucher("999.65", "1000.00");
        assert!(apply_voucher_round_off(&mut v_dr_short, &cfg).unwrap());
        assert!(check_voucher_invariants(&v_dr_short).is_empty());
        assert_eq!(v_dr_short.entries[2].direction, EntryDirection::Debit);
        assert_eq!(v_dr_short.entries[2].amount.to_canonical_string(), "0.35");

        // Already balanced -> no-op
        let mut v_ok = unbalanced_voucher("500.00", "500.00");
        assert!(!apply_voucher_round_off(&mut v_ok, &cfg).unwrap());
        assert_eq!(v_ok.entries.len(), 2);

        // Diff 2.50 > tolerance 1.00 -> never mutates silently
        let mut v_big = unbalanced_voucher("1002.50", "1000.00");
        assert!(!apply_voucher_round_off(&mut v_big, &cfg).unwrap());
        assert_eq!(v_big.entries.len(), 2);
    }
}
