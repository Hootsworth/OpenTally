use common::{AppError, Result, RoundingPolicy};
use ingestion::{parse_date_value, parse_decimal_value, DateLocale, NumberLocale};
use regex::Regex;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransformStep {
    Trim,
    Uppercase,
    Lowercase,
    DefaultIfEmpty(String),
    Constant(String),
    RegexExtract {
        pattern: String,
        group: usize,
    },
    LookupMap {
        table: BTreeMap<String, String>,
        fallback: Option<String>,
    },
    Concat {
        separator: String,
    },
    ParseDate {
        locale: DateLocale,
    },
    ParseDecimal {
        locale: NumberLocale,
    },
    /// Normalizes Dr/Cr indicator strings to `"Debit"` or `"Credit"`.
    SignFromDrCr {
        debit_tokens: Vec<String>,
        credit_tokens: Vec<String>,
    },
    DecimalAdd(String),
    DecimalSub(String),
    DecimalMul {
        factor: String,
        scale: u32,
        rounding: RoundingPolicy,
    },
    DecimalDiv {
        divisor: String,
        scale: u32,
        rounding: RoundingPolicy,
    },
}

/// Applies constrained pure transformations to an optional string value.
pub fn apply_transforms(
    initial: Option<String>,
    extra_inputs: &[Option<String>],
    steps: &[TransformStep],
) -> Result<Option<String>> {
    let mut current = initial;

    for step in steps {
        current = match step {
            TransformStep::Trim => current.map(|s| s.trim().to_owned()),
            TransformStep::Uppercase => current.map(|s| s.to_uppercase()),
            TransformStep::Lowercase => current.map(|s| s.to_lowercase()),
            TransformStep::DefaultIfEmpty(def) => match current {
                Some(ref s) if !s.trim().is_empty() => current,
                _ => Some(def.clone()),
            },
            TransformStep::Constant(val) => Some(val.clone()),
            TransformStep::RegexExtract { pattern, group } => match current {
                None => None,
                Some(ref s) if s.trim().is_empty() => None,
                Some(ref s) => {
                    let re = Regex::new(pattern).map_err(|e| {
                        AppError::mapping("ERR_REGEX_INVALID", format!("Invalid regex: {e}"))
                    })?;
                    let caps = re.captures(s).ok_or_else(|| {
                        AppError::mapping(
                            "ERR_REGEX_NO_MATCH",
                            format!("Pattern did not match value '{s}'"),
                        )
                    })?;
                    let m = caps.get(*group).ok_or_else(|| {
                        AppError::mapping("ERR_REGEX_GROUP", "Capture group missing in regex match")
                    })?;
                    Some(m.as_str().to_owned())
                }
            },
            TransformStep::LookupMap { table, fallback } => match current {
                None => fallback.clone(),
                Some(ref s) => {
                    if let Some(mapped) = table.get(s.trim()) {
                        Some(mapped.clone())
                    } else if let Some(fb) = fallback {
                        Some(fb.clone())
                    } else {
                        return Err(AppError::mapping(
                            "ERR_LOOKUP_MISSING",
                            format!("No lookup mapping found for '{}'", s.trim()),
                        ));
                    }
                }
            },
            TransformStep::Concat { separator } => {
                let mut parts = Vec::new();
                if let Some(s) = current.filter(|v| !v.trim().is_empty()) {
                    parts.push(s);
                }
                for extra in extra_inputs.iter().flatten() {
                    if !extra.trim().is_empty() {
                        parts.push(extra.clone());
                    }
                }
                if parts.is_empty() {
                    None
                } else {
                    Some(parts.join(separator))
                }
            }
            TransformStep::ParseDate { locale } => match current {
                None => None,
                Some(ref s) if s.trim().is_empty() => None,
                Some(ref s) => {
                    let d = parse_date_value(s, *locale)?;
                    Some(d.format("%Y-%m-%d").to_string())
                }
            },
            TransformStep::ParseDecimal { locale } => match current {
                None => None,
                Some(ref s) if s.trim().is_empty() => None,
                Some(ref s) => {
                    let d = parse_decimal_value(s, *locale)?;
                    Some(d.normalize().to_string())
                }
            },
            TransformStep::SignFromDrCr {
                debit_tokens,
                credit_tokens,
            } => match current {
                None => None,
                Some(ref s) if s.trim().is_empty() => None,
                Some(ref s) => {
                    let norm = s.trim().to_ascii_lowercase();
                    if debit_tokens.iter().any(|t| t.to_ascii_lowercase() == norm) {
                        Some("Debit".to_owned())
                    } else if credit_tokens.iter().any(|t| t.to_ascii_lowercase() == norm) {
                        Some("Credit".to_owned())
                    } else {
                        return Err(AppError::mapping(
                            "ERR_DRCR_UNKNOWN",
                            format!("Unrecognized Dr/Cr indicator '{s}'"),
                        ));
                    }
                }
            },
            TransformStep::DecimalAdd(rhs_str) => match current {
                None => None,
                Some(ref s) => {
                    let lhs = Decimal::from_str(s.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_ADD_LHS", "Invalid decimal operand")
                    })?;
                    let rhs = Decimal::from_str(rhs_str.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_ADD_RHS", "Invalid decimal constant")
                    })?;
                    let sum = lhs
                        .checked_add(rhs)
                        .ok_or_else(|| AppError::mapping("ERR_DEC_OVERFLOW", "Decimal overflow"))?;
                    Some(sum.normalize().to_string())
                }
            },
            TransformStep::DecimalSub(rhs_str) => match current {
                None => None,
                Some(ref s) => {
                    let lhs = Decimal::from_str(s.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_SUB_LHS", "Invalid decimal operand")
                    })?;
                    let rhs = Decimal::from_str(rhs_str.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_SUB_RHS", "Invalid decimal constant")
                    })?;
                    let diff = lhs
                        .checked_sub(rhs)
                        .ok_or_else(|| AppError::mapping("ERR_DEC_OVERFLOW", "Decimal overflow"))?;
                    Some(diff.normalize().to_string())
                }
            },
            TransformStep::DecimalMul {
                factor,
                scale,
                rounding,
            } => match current {
                None => None,
                Some(ref s) => {
                    let lhs = Decimal::from_str(s.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_MUL_LHS", "Invalid decimal operand")
                    })?;
                    let f = Decimal::from_str(factor.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_MUL_RHS", "Invalid decimal factor")
                    })?;
                    let prod = lhs
                        .checked_mul(f)
                        .ok_or_else(|| AppError::mapping("ERR_DEC_OVERFLOW", "Decimal overflow"))?;
                    Some(apply_rounding(prod, *scale, *rounding)?.to_string())
                }
            },
            TransformStep::DecimalDiv {
                divisor,
                scale,
                rounding,
            } => match current {
                None => None,
                Some(ref s) => {
                    let lhs = Decimal::from_str(s.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_DIV_LHS", "Invalid decimal operand")
                    })?;
                    let d = Decimal::from_str(divisor.trim()).map_err(|_| {
                        AppError::mapping("ERR_DEC_DIV_RHS", "Invalid decimal divisor")
                    })?;
                    if d.is_zero() {
                        return Err(AppError::mapping(
                            "ERR_DIV_BY_ZERO",
                            "Division by zero in mapping transformation",
                        ));
                    }
                    let quot = lhs
                        .checked_div(d)
                        .ok_or_else(|| AppError::mapping("ERR_DEC_OVERFLOW", "Decimal overflow"))?;
                    Some(apply_rounding(quot, *scale, *rounding)?.to_string())
                }
            },
        };
    }

    Ok(current)
}

fn apply_rounding(val: Decimal, scale: u32, policy: RoundingPolicy) -> Result<Decimal> {
    let norm = val.normalize();
    if norm.scale() <= scale {
        return Ok(norm);
    }
    let strat = match policy {
        RoundingPolicy::None => {
            return Err(AppError::mapping(
                "ERR_TRANSFORM_ROUNDING_REQUIRED",
                format!("Calculated value exceeds scale {scale} and rounding policy is None"),
            ))
        }
        RoundingPolicy::HalfEven => RoundingStrategy::MidpointNearestEven,
        RoundingPolicy::HalfAwayFromZero => RoundingStrategy::MidpointAwayFromZero,
    };
    Ok(norm.round_dp_with_strategy(scale, strat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constrained_transforms_work_deterministically() {
        let out = apply_transforms(
            Some("  1,250.50 ".to_owned()),
            &[],
            &[
                TransformStep::Trim,
                TransformStep::ParseDecimal {
                    locale: NumberLocale::DotDecimal,
                },
                TransformStep::DecimalMul {
                    factor: "0.18".to_owned(),
                    scale: 2,
                    rounding: RoundingPolicy::HalfAwayFromZero,
                },
            ],
        )
        .unwrap();
        assert_eq!(out.as_deref(), Some("225.09"));
    }

    #[test]
    fn rejects_division_by_zero() {
        let err = apply_transforms(
            Some("100".to_owned()),
            &[],
            &[TransformStep::DecimalDiv {
                divisor: "0".to_owned(),
                scale: 2,
                rounding: RoundingPolicy::HalfEven,
            }],
        )
        .unwrap_err();
        assert_eq!(err.code(), "ERR_DIV_BY_ZERO");
    }
}
