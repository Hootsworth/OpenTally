//! Decimal-safe monetary representation. Never uses binary floating-point.

use crate::error::{AppError, Result};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// ISO 4217-style currency code with explicit decimal scale.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CurrencyCode {
    code: String,
    scale: u32,
}

impl CurrencyCode {
    /// Indian Rupee (INR) with standard 2-decimal paise precision.
    #[must_use]
    pub fn inr() -> Self {
        Self {
            code: "INR".to_owned(),
            scale: 2,
        }
    }

    /// US Dollar (USD) with 2-decimal precision.
    #[must_use]
    pub fn usd() -> Self {
        Self {
            code: "USD".to_owned(),
            scale: 2,
        }
    }

    /// Creates a validated currency code and scale (0..=8).
    pub fn new(code: impl Into<String>, scale: u32) -> Result<Self> {
        let trimmed = code.into().trim().to_ascii_uppercase();
        if trimmed.len() != 3 || !trimmed.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Err(AppError::validation(
                "ERR_INVALID_CURRENCY",
                "Currency code must be a 3-letter ASCII code",
            ));
        }
        if scale > 8 {
            return Err(AppError::validation(
                "ERR_INVALID_CURRENCY_SCALE",
                "Currency scale cannot exceed 8 decimal places",
            ));
        }
        Ok(Self {
            code: trimmed,
            scale,
        })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.code
    }

    #[must_use]
    pub const fn scale(&self) -> u32 {
        self.scale
    }
}

impl Default for CurrencyCode {
    fn default() -> Self {
        Self::inr()
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code)
    }
}

/// Explicit rounding policy for decimal calculations (never applied silently to force balance).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum RoundingPolicy {
    /// Reject values that exceed target currency precision.
    #[default]
    None,
    /// Banker's rounding (round half to even).
    HalfEven,
    /// Commercial rounding (round half away from zero).
    HalfAwayFromZero,
}

/// Exact decimal monetary amount paired with explicit currency.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Money {
    #[serde(
        serialize_with = "serialize_decimal_str",
        deserialize_with = "deserialize_decimal_str"
    )]
    amount: Decimal,
    currency: CurrencyCode,
}

fn serialize_decimal_str<S>(value: &Decimal, serializer: S) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&value.to_string())
}

fn deserialize_decimal_str<'de, D>(deserializer: D) -> std::result::Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    Decimal::from_str(raw.trim()).map_err(serde::de::Error::custom)
}

impl Money {
    /// Constructs a `Money` value, verifying its scale fits `currency.scale()` unless explicitly rounded.
    pub fn new(amount: Decimal, currency: CurrencyCode) -> Result<Self> {
        let normalized = amount.normalize();
        if normalized.scale() > currency.scale() {
            return Err(AppError::accounting(
                "ERR_MONEY_PRECISION_EXCEEDED",
                format!(
                    "Amount scale {} exceeds currency {} scale {}",
                    normalized.scale(),
                    currency,
                    currency.scale()
                ),
            ));
        }
        let mut rescaled = normalized;
        rescaled.rescale(currency.scale());
        Ok(Self {
            amount: rescaled,
            currency,
        })
    }

    /// Parses a canonical decimal string without binary floating-point conversion.
    pub fn parse_decimal_str(raw: &str, currency: CurrencyCode) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(AppError::validation(
                "ERR_EMPTY_AMOUNT",
                "Monetary amount cannot be empty",
            ));
        }
        let dec = Decimal::from_str(trimmed).map_err(|_| {
            AppError::validation("ERR_INVALID_AMOUNT", "Invalid decimal monetary value")
        })?;
        Self::new(dec, currency)
    }

    /// Constructs zero in the given currency.
    #[must_use]
    pub fn zero(currency: CurrencyCode) -> Self {
        let mut d = Decimal::ZERO;
        d.rescale(currency.scale());
        Self {
            amount: d,
            currency,
        }
    }

    /// Applies an explicit rounding policy to fit currency scale.
    pub fn with_rounding(
        amount: Decimal,
        currency: CurrencyCode,
        policy: RoundingPolicy,
    ) -> Result<Self> {
        let normalized = amount.normalize();
        if normalized.scale() <= currency.scale() {
            return Self::new(normalized, currency);
        }
        let strategy = match policy {
            RoundingPolicy::None => {
                return Err(AppError::accounting(
                    "ERR_ROUNDING_REQUIRED",
                    format!(
                        "Amount requires rounding from scale {} to {}",
                        normalized.scale(),
                        currency.scale()
                    ),
                ))
            }
            RoundingPolicy::HalfEven => RoundingStrategy::MidpointNearestEven,
            RoundingPolicy::HalfAwayFromZero => RoundingStrategy::MidpointAwayFromZero,
        };
        let rounded = normalized.round_dp_with_strategy(currency.scale(), strategy);
        Ok(Self {
            amount: rounded,
            currency,
        })
    }

    #[must_use]
    pub const fn amount(&self) -> Decimal {
        self.amount
    }

    #[must_use]
    pub const fn currency(&self) -> &CurrencyCode {
        &self.currency
    }

    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.amount.is_zero()
    }

    #[must_use]
    pub fn is_negative(&self) -> bool {
        self.amount.is_sign_negative() && !self.amount.is_zero()
    }

    /// Formats canonical decimal string padded to currency scale (e.g., `"25000.00"`).
    #[must_use]
    pub fn to_canonical_string(&self) -> String {
        format!("{:.1$}", self.amount, self.currency.scale() as usize)
    }

    /// Checked addition requiring identical currencies.
    pub fn checked_add(&self, rhs: &Self) -> Result<Self> {
        self.ensure_same_currency(rhs)?;
        let sum = self.amount.checked_add(rhs.amount).ok_or_else(|| {
            AppError::accounting("ERR_MONEY_OVERFLOW", "Monetary addition overflow")
        })?;
        Self::new(sum, self.currency.clone())
    }

    /// Checked subtraction requiring identical currencies.
    pub fn checked_sub(&self, rhs: &Self) -> Result<Self> {
        self.ensure_same_currency(rhs)?;
        let diff = self.amount.checked_sub(rhs.amount).ok_or_else(|| {
            AppError::accounting("ERR_MONEY_OVERFLOW", "Monetary subtraction overflow")
        })?;
        Self::new(diff, self.currency.clone())
    }

    /// Checked scalar multiplication using an explicit rounding policy.
    pub fn checked_mul_decimal(&self, factor: Decimal, policy: RoundingPolicy) -> Result<Self> {
        let product = self.amount.checked_mul(factor).ok_or_else(|| {
            AppError::accounting("ERR_MONEY_OVERFLOW", "Monetary multiplication overflow")
        })?;
        Self::with_rounding(product, self.currency.clone(), policy)
    }

    fn ensure_same_currency(&self, other: &Self) -> Result<()> {
        if self.currency != other.currency {
            return Err(AppError::accounting(
                "ERR_CURRENCY_MISMATCH",
                format!("Currency mismatch: {} vs {}", self.currency, other.currency),
            ));
        }
        Ok(())
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.currency, self.to_canonical_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_addition_avoids_binary_float_drift() {
        let c = CurrencyCode::inr();
        let a = Money::parse_decimal_str("0.10", c.clone()).unwrap();
        let b = Money::parse_decimal_str("0.20", c.clone()).unwrap();
        let expected = Money::parse_decimal_str("0.30", c).unwrap();
        assert_eq!(a.checked_add(&b).unwrap(), expected);
        assert_eq!(expected.to_canonical_string(), "0.30");
    }

    #[test]
    fn rejects_excess_precision_without_explicit_rounding() {
        let c = CurrencyCode::inr();
        let err = Money::parse_decimal_str("10.125", c.clone()).unwrap_err();
        assert_eq!(err.code(), "ERR_MONEY_PRECISION_EXCEEDED");

        let rounded = Money::with_rounding(
            Decimal::from_str("10.125").unwrap(),
            c,
            RoundingPolicy::HalfEven,
        )
        .unwrap();
        assert_eq!(rounded.to_canonical_string(), "10.12");
    }

    #[test]
    fn serializes_amount_as_string_not_json_number() {
        let m = Money::parse_decimal_str("123456.70", CurrencyCode::inr()).unwrap();
        let json = serde_json::to_string(&m).unwrap();
        assert!(json.contains("\"123456.70\""));
    }

    #[test]
    fn rejects_currency_mismatch() {
        let inr = Money::parse_decimal_str("100.00", CurrencyCode::inr()).unwrap();
        let usd = Money::parse_decimal_str("100.00", CurrencyCode::usd()).unwrap();
        assert_eq!(
            inr.checked_add(&usd).unwrap_err().code(),
            "ERR_CURRENCY_MISMATCH"
        );
    }
}
