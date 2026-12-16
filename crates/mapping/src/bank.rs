use regex::RegexBuilder;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Discrepancy detected between consecutive bank statement running balances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningBalanceDiscrepancy {
    pub row_number: usize,
    pub expected: String,
    pub actual: String,
    pub discrepancy: String,
}

/// `(row_number_1based, debit_amount, credit_amount, running_balance)`.
pub type StatementBalanceRow = (usize, Option<Decimal>, Option<Decimal>, Option<Decimal>);

/// Verifies `prev_balance + credit - debit == running_balance` for consecutive statement rows.
/// Rows where `running_balance` is `None` are skipped safely.
#[must_use]
pub fn verify_bank_running_balances(
    rows: &[StatementBalanceRow],
) -> Vec<RunningBalanceDiscrepancy> {
    let mut discrepancies = Vec::new();
    let mut prev_balance: Option<Decimal> = None;

    for &(row_number, debit, credit, running) in rows {
        let Some(actual) = running else {
            continue;
        };
        if let Some(prev) = prev_balance {
            let dr = debit.unwrap_or(Decimal::ZERO);
            let cr = credit.unwrap_or(Decimal::ZERO);
            let expected = prev + cr - dr;
            let diff = actual - expected;
            if !diff.is_zero() {
                discrepancies.push(RunningBalanceDiscrepancy {
                    row_number,
                    expected: format!("{expected:.2}"),
                    actual: format!("{actual:.2}"),
                    discrepancy: format!("{diff:.2}"),
                });
            }
        }
        prev_balance = Some(actual);
    }

    discrepancies
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NarrationMatchKind {
    Contains,
    StartsWith,
    Regex,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrationRule {
    pub id: String,
    pub name: String,
    pub priority: u32,
    pub match_kind: NarrationMatchKind,
    pub pattern: String,
    #[serde(default)]
    pub direction_filter: Option<String>,
    pub target_voucher_type: String,
    pub target_ledger: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrationMatchResult {
    pub rule_id: String,
    pub rule_name: String,
    pub voucher_type: String,
    pub ledger_name: String,
}

/// Starter Indian bank statement classification rules (editable by the user).
#[must_use]
pub fn default_bank_narration_rules() -> Vec<NarrationRule> {
    vec![
        NarrationRule {
            id: "bank-atm-cash".to_owned(),
            name: "ATM / Cash Withdrawal".to_owned(),
            priority: 10,
            match_kind: NarrationMatchKind::Regex,
            pattern: r"\b(atm|nwd|atw|cash wdl)\b".to_owned(),
            direction_filter: Some("Debit".to_owned()),
            target_voucher_type: "Contra".to_owned(),
            target_ledger: "Cash".to_owned(),
            enabled: true,
        },
        NarrationRule {
            id: "bank-charges".to_owned(),
            name: "Bank & SMS Charges".to_owned(),
            priority: 20,
            match_kind: NarrationMatchKind::Regex,
            pattern: r"(bank charge|sms alert|service chg|annual fee|debit card fee)".to_owned(),
            direction_filter: Some("Debit".to_owned()),
            target_voucher_type: "Payment".to_owned(),
            target_ledger: "Bank Charges".to_owned(),
            enabled: true,
        },
        NarrationRule {
            id: "bank-interest".to_owned(),
            name: "Bank Interest Credit".to_owned(),
            priority: 30,
            match_kind: NarrationMatchKind::Contains,
            pattern: "INT.PD".to_owned(),
            direction_filter: Some("Credit".to_owned()),
            target_voucher_type: "Receipt".to_owned(),
            target_ledger: "Interest Received".to_owned(),
            enabled: true,
        },
        NarrationRule {
            id: "bank-gst-tax".to_owned(),
            name: "GST / Statutory Tax Challan".to_owned(),
            priority: 40,
            match_kind: NarrationMatchKind::Regex,
            pattern: r"\b(gst|cbic|tin|income tax|challan|tds)\b".to_owned(),
            direction_filter: Some("Debit".to_owned()),
            target_voucher_type: "Payment".to_owned(),
            target_ledger: "Duties & Taxes".to_owned(),
            enabled: true,
        },
        NarrationRule {
            id: "bank-upi-neft-receipt".to_owned(),
            name: "Inbound UPI / NEFT / IMPS Receipt".to_owned(),
            priority: 90,
            match_kind: NarrationMatchKind::Regex,
            pattern: r"\b(upi|neft|imps|rtgs)\b".to_owned(),
            direction_filter: Some("Credit".to_owned()),
            target_voucher_type: "Receipt".to_owned(),
            target_ledger: "Bank Receipt Suspense".to_owned(),
            enabled: true,
        },
        NarrationRule {
            id: "bank-upi-neft-payment".to_owned(),
            name: "Outbound UPI / NEFT / IMPS Payment".to_owned(),
            priority: 95,
            match_kind: NarrationMatchKind::Regex,
            pattern: r"\b(upi|neft|imps|rtgs)\b".to_owned(),
            direction_filter: Some("Debit".to_owned()),
            target_voucher_type: "Payment".to_owned(),
            target_ledger: "Bank Payment Suspense".to_owned(),
            enabled: true,
        },
    ]
}

/// Evaluates sorted enabled rules against `narration` and `is_debit`.
/// Invalid regex patterns are safely ignored without panicking.
#[must_use]
pub fn evaluate_narration_rules(
    narration: &str,
    is_debit: bool,
    rules: &[NarrationRule],
) -> Option<NarrationMatchResult> {
    let mut sorted: Vec<&NarrationRule> = rules.iter().filter(|r| r.enabled).collect();
    sorted.sort_by_key(|r| (r.priority, r.id.as_str()));

    let nar_trimmed = narration.trim();
    let nar_lower = nar_trimmed.to_ascii_lowercase();

    for rule in sorted {
        if let Some(dir) = rule
            .direction_filter
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let wants_debit = dir.eq_ignore_ascii_case("Debit") || dir.eq_ignore_ascii_case("Dr");
            let wants_credit = dir.eq_ignore_ascii_case("Credit") || dir.eq_ignore_ascii_case("Cr");
            if (wants_debit && !is_debit) || (wants_credit && is_debit) {
                continue;
            }
        }
        let pat = rule.pattern.trim();
        if pat.is_empty() {
            continue;
        }
        let matched = match rule.match_kind {
            NarrationMatchKind::Contains => nar_lower.contains(&pat.to_ascii_lowercase()),
            NarrationMatchKind::StartsWith => nar_lower.starts_with(&pat.to_ascii_lowercase()),
            NarrationMatchKind::Regex => RegexBuilder::new(pat)
                .case_insensitive(true)
                .size_limit(64 * 1024)
                .build()
                .map(|re| re.is_match(nar_trimmed))
                .unwrap_or(false),
        };
        if matched {
            return Some(NarrationMatchResult {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                voucher_type: rule.target_voucher_type.clone(),
                ledger_name: rule.target_ledger.clone(),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_balance_check_flags_exact_drift() {
        let rows = vec![
            (2, None, None, Some(Decimal::new(100000, 2))), // 1000.00
            (
                3,
                Some(Decimal::new(25000, 2)),
                None,
                Some(Decimal::new(75000, 2)),
            ), // ok: 750.00
            (
                4,
                None,
                Some(Decimal::new(50000, 2)),
                Some(Decimal::new(124500, 2)),
            ), // err: expected 1250.00, actual 1245.00
        ];
        let diffs = verify_bank_running_balances(&rows);
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].row_number, 4);
        assert_eq!(diffs[0].expected, "1250.00");
        assert_eq!(diffs[0].actual, "1245.00");
        assert_eq!(diffs[0].discrepancy, "-5.00");
    }

    #[test]
    fn narration_rules_respect_priority_direction_and_invalid_regex_safety() {
        let mut rules = default_bank_narration_rules();
        rules.push(NarrationRule {
            id: "bad-regex".to_owned(),
            name: "Broken".to_owned(),
            priority: 1,
            match_kind: NarrationMatchKind::Regex,
            pattern: "([unclosed".to_owned(),
            direction_filter: None,
            target_voucher_type: "Journal".to_owned(),
            target_ledger: "Bad".to_owned(),
            enabled: true,
        });

        let atm = evaluate_narration_rules("ATW 411122XX CASH WDL MUMBAI", true, &rules).unwrap();
        assert_eq!(atm.voucher_type, "Contra");
        assert_eq!(atm.ledger_name, "Cash");

        let chg = evaluate_narration_rules("SMS ALERT SERVICE CHG Q1", true, &rules).unwrap();
        assert_eq!(chg.voucher_type, "Payment");
        assert_eq!(chg.ledger_name, "Bank Charges");

        let neft_cr = evaluate_narration_rules("NEFT-CR-ACME DISTRIBUTORS", false, &rules).unwrap();
        assert_eq!(neft_cr.voucher_type, "Receipt");
        assert_eq!(neft_cr.ledger_name, "Bank Receipt Suspense");
    }
}
