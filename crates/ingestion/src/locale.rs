use chrono::{Duration, NaiveDate};
use common::{AppError, Result};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DateLocale {
    /// DD/MM/YYYY and DD-MM-YYYY (India/UK standard), plus ISO YYYY-MM-DD.
    #[default]
    Dmy,
    /// MM/DD/YYYY (US), plus ISO YYYY-MM-DD.
    Mdy,
    /// ISO YYYY-MM-DD first.
    IsoFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NumberLocale {
    /// Standard or Indian grouping (`1,23,456.78` or `123,456.78`) with `.` decimal.
    #[default]
    DotDecimal,
    /// European grouping (`123.456,78`) with `,` decimal.
    CommaDecimal,
}

/// Converts an Excel serial number (1900 or 1904 epoch) to `NaiveDate` without floating inaccuracy.
#[must_use]
pub fn excel_serial_to_date(serial: f64, is_1904: bool) -> Option<NaiveDate> {
    if !serial.is_finite() || !(0.0..=2_958_465.0).contains(&serial) {
        return None;
    }
    let whole_days = serial.floor() as i64;
    if is_1904 {
        let base = NaiveDate::from_ymd_opt(1904, 1, 1)?;
        base.checked_add_signed(Duration::days(whole_days))
    } else {
        // Excel 1900 epoch treats 1900 as leap year (serial 60 = 1900-02-29); adjust serials >= 60.
        let adjusted = if whole_days >= 60 {
            whole_days - 1
        } else {
            whole_days
        };
        let base = NaiveDate::from_ymd_opt(1899, 12, 31)?;
        base.checked_add_signed(Duration::days(adjusted))
    }
}

/// Parses a date string strictly under the selected `DateLocale`.
pub fn parse_date_value(raw: &str, locale: DateLocale) -> Result<NaiveDate> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(AppError::validation(
            "ERR_DATE_EMPTY",
            "Date value is empty",
        ));
    }

    // Always accept unambiguous ISO YYYY-MM-DD first
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Ok(d);
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y/%m/%d") {
        return Ok(d);
    }
    // Accept YYYYMMDD if 8 ASCII digits
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(d) = NaiveDate::parse_from_str(s, "%Y%m%d") {
            return Ok(d);
        }
    }

    let formats: &[&str] = match locale {
        DateLocale::Dmy => &[
            "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y", "%d %b %Y", "%d-%b-%Y", "%d/%m/%y", "%d-%m-%y",
        ],
        DateLocale::Mdy => &["%m/%d/%Y", "%m-%d-%Y", "%b %d, %Y", "%m/%d/%y", "%m-%d-%y"],
        DateLocale::IsoFirst => &["%d/%m/%Y", "%d-%m-%Y", "%d-%b-%Y"],
    };

    for fmt in formats {
        if let Ok(d) = NaiveDate::parse_from_str(s, fmt) {
            return Ok(d);
        }
    }

    Err(AppError::validation(
        "ERR_DATE_PARSE",
        format!("Cannot parse date '{s}' under locale {locale:?}"),
    ))
}

/// Parses a localized decimal number string into an exact `Decimal` (no float conversion).
pub fn parse_decimal_value(raw: &str, locale: NumberLocale) -> Result<Decimal> {
    let mut s = raw.trim().to_owned();
    if s.is_empty() {
        return Err(AppError::validation(
            "ERR_NUM_EMPTY",
            "Numeric value is empty",
        ));
    }

    // Accounting parentheses `(1,234.50)` => negative
    let mut negative = false;
    if s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
        negative = true;
        s = s[1..s.len() - 1].trim().to_owned();
    }

    // Strip common whitespace / non-breaking spaces
    s = s.replace(['\u{00a0}', ' '], "");

    if let Some(rest) = s.strip_prefix('-') {
        negative = !negative;
        s = rest.to_owned();
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.to_owned();
    }

    let normalized = match locale {
        NumberLocale::DotDecimal => {
            // Strip thousand-separator commas (supports 1,23,456.78 Indian & 123,456.78 Western)
            s.replace(',', "")
        }
        NumberLocale::CommaDecimal => {
            // Strip thousand-separator dots, turn comma into decimal dot
            s.replace('.', "").replace(',', ".")
        }
    };

    if normalized.is_empty() || !normalized.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err(AppError::validation(
            "ERR_NUM_PARSE",
            format!("Invalid numeric format '{raw}'"),
        ));
    }

    let mut dec = Decimal::from_str(&normalized).map_err(|_| {
        AppError::validation("ERR_NUM_DECIMAL", format!("Cannot parse decimal '{raw}'"))
    })?;
    if negative {
        dec = -dec;
    }
    Ok(dec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_indian_and_european_numbers_without_float() {
        let ind = parse_decimal_value("12,34,567.89", NumberLocale::DotDecimal).unwrap();
        assert_eq!(ind.to_string(), "1234567.89");

        let paren = parse_decimal_value("(4,500.50)", NumberLocale::DotDecimal).unwrap();
        assert_eq!(paren.to_string(), "-4500.50");

        let eur = parse_decimal_value("123.456,78", NumberLocale::CommaDecimal).unwrap();
        assert_eq!(eur.to_string(), "123456.78");
    }

    #[test]
    fn parses_dates_and_excel_serials() {
        assert_eq!(
            parse_date_value("25/03/2026", DateLocale::Dmy).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 25).unwrap()
        );
        assert_eq!(
            excel_serial_to_date(46000.0, false).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 9).unwrap()
        );
    }
}
