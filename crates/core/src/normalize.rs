//! Unit and money normalization. Canonical values are rounded to the predicate precision.

use crate::vocabulary::{Predicate, Unit, ValueType};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    pub value: f64,
    pub unit: Unit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NormalizeError {
    Unit { predicate: Predicate, unit: Unit },
    ValueType { predicate: Predicate },
    NonFinite,
    Negative,
    Money(String),
    Rate,
}

impl fmt::Display for NormalizeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unit { predicate, unit } => write!(
                formatter,
                "unit `{}` does not measure predicate `{}`",
                unit.as_str(),
                predicate.as_str()
            ),
            Self::ValueType { predicate } => write!(
                formatter,
                "predicate `{}` does not take a numeric value",
                predicate.as_str()
            ),
            Self::NonFinite => formatter.write_str("value must be finite"),
            Self::Negative => formatter.write_str("value must not be negative"),
            Self::Money(text) => write!(formatter, "invalid money `{text}`"),
            Self::Rate => formatter.write_str("conversion rate must be finite and positive"),
        }
    }
}

impl std::error::Error for NormalizeError {}

pub fn normalize_quantity(
    value: f64,
    unit: Unit,
    predicate: Predicate,
) -> Result<Quantity, NormalizeError> {
    let spec = predicate.spec();
    if spec.value_type != ValueType::Number {
        return Err(NormalizeError::ValueType { predicate });
    }
    if !value.is_finite() {
        return Err(NormalizeError::NonFinite);
    }
    if value < 0.0 {
        return Err(NormalizeError::Negative);
    }
    let canonical = unit
        .convert(value, spec.canonical_unit)
        .ok_or(NormalizeError::Unit { predicate, unit })?;
    Ok(Quantity {
        value: round_to(canonical, spec.precision),
        unit: spec.canonical_unit,
    })
}

pub fn round_to(value: f64, precision: u32) -> f64 {
    let scale = 10_f64.powi(precision as i32);
    let rounded = (value * scale).round() / scale;
    if rounded == 0.0 { 0.0 } else { rounded }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "UPPERCASE")]
pub enum Currency {
    Usd,
    Eur,
    Gbp,
    Cad,
}

impl Currency {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Usd => "USD",
            Self::Eur => "EUR",
            Self::Gbp => "GBP",
            Self::Cad => "CAD",
        }
    }

    pub const fn decimals(self) -> u32 {
        2
    }

    fn from_code(code: &str) -> Option<Self> {
        match code.to_ascii_uppercase().as_str() {
            "USD" => Some(Self::Usd),
            "EUR" => Some(Self::Eur),
            "GBP" => Some(Self::Gbp),
            "CAD" => Some(Self::Cad),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Money {
    pub amount: f64,
    pub currency: Currency,
}

impl Money {
    pub fn new(amount: f64, currency: Currency) -> Result<Self, NormalizeError> {
        if !amount.is_finite() {
            return Err(NormalizeError::NonFinite);
        }
        if amount < 0.0 {
            return Err(NormalizeError::Negative);
        }
        Ok(Self {
            amount: round_to(amount, currency.decimals()),
            currency,
        })
    }

    /// Accepts `$999.99`, `999.99 USD`, `USD 999.99` and a bare decimal as USD.
    pub fn parse(text: &str) -> Result<Self, NormalizeError> {
        let text = text.trim();
        if let Some(amount) = text.strip_prefix('$') {
            return Self::new(parse_amount(amount)?, Currency::Usd);
        }

        let mut parts = text.split_whitespace();
        let first = parts
            .next()
            .ok_or_else(|| NormalizeError::Money(text.into()))?;
        let second = parts.next();
        if parts.next().is_some() {
            return Err(NormalizeError::Money(text.into()));
        }
        match second {
            Some(second) => {
                if let Some(currency) = Currency::from_code(first) {
                    Self::new(parse_amount(second)?, currency)
                } else {
                    let currency = Currency::from_code(second)
                        .ok_or_else(|| NormalizeError::Money(text.into()))?;
                    Self::new(parse_amount(first)?, currency)
                }
            }
            None => match Currency::from_code(first) {
                Some(_) => Err(NormalizeError::Money(text.into())),
                None => Self::new(parse_amount(first)?, Currency::Usd),
            },
        }
    }

    /// Returns a new value; the original evidence keeps its amount and currency.
    pub fn convert(&self, to: Currency, rate: f64) -> Result<Self, NormalizeError> {
        if !rate.is_finite() || rate <= 0.0 {
            return Err(NormalizeError::Rate);
        }
        if self.currency == to {
            return Ok(*self);
        }
        Self::new(self.amount * rate, to)
    }
}

fn parse_amount(text: &str) -> Result<f64, NormalizeError> {
    text.replace(',', "")
        .parse()
        .map_err(|_| NormalizeError::Money(text.into()))
}
