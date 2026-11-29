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
    ) -> Self {
        Self {
            retailer: retailer.into(),
            subject_id,
            price: money.amount,
            currency: money.currency,
            condition,
            observed_at,
            url: url.into(),
        }
    }

    pub fn money(&self) -> Money {
        Money {
            amount: self.price,
            currency: self.currency,
        }
    }

    pub fn converted_price(&self, to: Currency, rate: f64) -> Result<Money, NormalizeError> {
        self.money().convert(to, rate)
    }

    pub const fn freshness() -> FreshnessHorizon {
        FreshnessHorizon::Hours(PRICE_HORIZON_HOURS)
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        Self::freshness().is_expired(self.observed_at, now)
    }

    /// Identity includes retailer, time and condition so equal prices never merge into a fact.
    pub fn identity(&self) -> String {
        let price = format!(
            "{:.prec$}",
            self.price,
            prec = self.currency.decimals() as usize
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
