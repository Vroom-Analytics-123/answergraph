//! Retailer offers are dated, conditioned price records, never global product facts.

use crate::normalize::{Currency, Money, NormalizeError};
use crate::stable_hash;
use crate::vocabulary::{FreshnessHorizon, Timestamp, VariantId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const PRICE_HORIZON_HOURS: u32 = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OfferCondition {
    New,
    Used,
    Refurbished,
}

impl OfferCondition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Used => "used",
            Self::Refurbished => "refurbished",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum OfferError {
    EmptyRetailer,
    InvalidUrl,
    Money(NormalizeError),
}

impl std::fmt::Display for OfferError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyRetailer => formatter.write_str("an offer needs a retailer"),
            Self::InvalidUrl => formatter.write_str("an offer needs an http(s) listing URL"),
            Self::Money(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for OfferError {}

impl From<NormalizeError> for OfferError {
    fn from(error: NormalizeError) -> Self {
        Self::Money(error)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub retailer: String,
    pub subject_id: VariantId,
    pub price: f64,
    pub currency: Currency,
    pub condition: OfferCondition,
    pub observed_at: Timestamp,
    pub url: String,
}

impl Offer {
    pub fn new(
        retailer: impl Into<String>,
        subject_id: VariantId,
        money: Money,
        condition: OfferCondition,
        observed_at: Timestamp,
        url: impl Into<String>,
    ) -> Result<Self, OfferError> {
        let money = Money::new(money.amount, money.currency)?;
        let offer = Self {
            retailer: retailer.into(),
            subject_id,
            price: money.amount,
            currency: money.currency,
            condition,
            observed_at,
            url: url.into(),
        };
        offer.validate()?;
        Ok(offer)
    }

    /// Re-check a deserialized or directly constructed record before it enters a guide.
    pub fn validate(&self) -> Result<(), OfferError> {
        if self.retailer.trim().is_empty() {
            return Err(OfferError::EmptyRetailer);
        }
        let url = self.url.trim();
        let listing = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"));
        if listing.is_none_or(|rest| rest.is_empty()) || url.contains(char::is_whitespace) {
            return Err(OfferError::InvalidUrl);
        }
        Money::new(self.price, self.currency)?;
        Ok(())
    }

    pub fn money(&self) -> Result<Money, NormalizeError> {
        Money::new(self.price, self.currency)
    }

    pub fn converted_price(&self, to: Currency, rate: f64) -> Result<Money, NormalizeError> {
        self.money()?.convert(to, rate)
    }

    pub const fn freshness() -> FreshnessHorizon {
        FreshnessHorizon::Hours(PRICE_HORIZON_HOURS)
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        Self::freshness().is_expired(self.observed_at, now)
    }

    /// Identity includes retailer, time and condition so equal prices never merge into a fact.
    pub fn identity(&self) -> String {
        let money = self.money().unwrap_or(Money {
            amount: self.price,
            currency: self.currency,
        });
        let price = format!(
            "{:.prec$}",
            money.amount,
            prec = money.currency.decimals() as usize
        );
        let observed_at = self.observed_at.millis().to_string();
        stable_hash(&[
            &self.retailer,
            self.subject_id.as_str(),
            &price,
            self.currency.as_str(),
            self.condition.as_str(),
            &observed_at,
            &self.url,
        ])
    }
}
