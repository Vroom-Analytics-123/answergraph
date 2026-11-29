//! AD-3 immutable claim observations, evidence edges and selected assertions.

use crate::normalize::{NormalizeError, normalize_quantity};
use crate::stable_hash;
use crate::vocabulary::{
    Predicate, QualifierError, Qualifiers, Scalar, Timestamp, Unit, ValueType, VariantId,
};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt;

/// One extracted source §3.1 fact. It becomes a claim only after validation and normalization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub subject_id: VariantId,
    pub predicate: Predicate,
    pub value: Scalar,
    pub unit: Unit,
    pub qualifiers: Qualifiers,
    pub source_id: String,
    pub source_excerpt: String,
    pub observed_at: Timestamp,
}

impl Fact {
    pub fn parse(json: &str) -> Result<Self, FactError> {
        let fact: Self = serde_json::from_str(json)?;
        fact.validate()?;
        Ok(fact)
    }

    pub fn validate(&self) -> Result<(), FactError> {
        if self.source_id.trim().is_empty() {
            return Err(FactError::EmptySource);
        }
        if self.source_excerpt.trim().is_empty() {
            return Err(FactError::EmptyExcerpt);
        }
        self.qualifiers.validate_for(self.predicate)?;

        let expected = self.predicate.value_type();
        if self.value.value_type() != expected {
            return Err(FactError::ValueType {
                predicate: self.predicate,
                expected,
            });
        }
        match &self.value {
            Scalar::Number(value) => {
                normalize_quantity(*value, self.unit, self.predicate)?;
            }
            Scalar::Bool(_) | Scalar::Text(_) => {
                if self.unit != Unit::None {
                    return Err(FactError::Unit {
                        predicate: self.predicate,
                        unit: self.unit,
                    });
                }
                if matches!(&self.value, Scalar::Text(text) if text.trim().is_empty()) {
                    return Err(FactError::EmptyText {
                        predicate: self.predicate,
                    });
                }
            }
        }
        Ok(())
    }

    pub fn into_claim(self) -> Result<Claim, FactError> {
        self.validate()?;
        let (value, unit) = match self.value {
            Scalar::Number(value) => {
                let quantity = normalize_quantity(value, self.unit, self.predicate)?;
                (Scalar::Number(quantity.value), quantity.unit)
            }
            Scalar::Bool(value) => (Scalar::Bool(value), Unit::None),
            Scalar::Text(value) => (Scalar::Text(value), Unit::None),
        };
        Ok(Claim {
            subject_id: self.subject_id,
            predicate: self.predicate,
            value,
            unit,
            qualifiers: self.qualifiers,
            validity: ValidityInterval {
                from: self.observed_at,
                to: None,
            },
        })
    }

    /// Structural extraction schema; `validate` enforces the predicate value type,
    /// unit and qualifier scope after the proposal is parsed.
    pub fn schema() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(Fact)).expect("the fact schema serializes")
    }
}

#[derive(Debug)]
pub enum FactError {
    Json(serde_json::Error),
    ValueType {
        predicate: Predicate,
        expected: ValueType,
    },
    Unit {
        predicate: Predicate,
        unit: Unit,
    },
    Qualifier(QualifierError),
    Normalize(NormalizeError),
    EmptySource,
    EmptyExcerpt,
    EmptyText {
        predicate: Predicate,
    },
}

impl fmt::Display for FactError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => error.fmt(formatter),
            Self::ValueType {
                predicate,
                expected,
            } => write!(
                formatter,
                "predicate `{}` expects a {} value",
                predicate.as_str(),
                expected.as_str()
            ),
            Self::Unit { predicate, unit } => write!(
                formatter,
                "unit `{}` does not measure predicate `{}`",
                unit.as_str(),
                predicate.as_str()
            ),
            Self::Qualifier(error) => error.fmt(formatter),
            Self::Normalize(error) => error.fmt(formatter),
            Self::EmptySource => formatter.write_str("a fact needs a source id"),
            Self::EmptyExcerpt => formatter.write_str("a fact needs a supporting excerpt"),
            Self::EmptyText { predicate } => write!(
                formatter,
                "predicate `{}` needs a non-empty text value",
                predicate.as_str()
            ),
        }
    }
}

impl std::error::Error for FactError {}

impl From<serde_json::Error> for FactError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<QualifierError> for FactError {
    fn from(error: QualifierError) -> Self {
        Self::Qualifier(error)
    }
}

impl From<NormalizeError> for FactError {
    fn from(error: NormalizeError) -> Self {
        Self::Normalize(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ValidityInterval {
    pub from: Timestamp,
    pub to: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub subject_id: VariantId,
    pub predicate: Predicate,
    pub value: Scalar,
    pub unit: Unit,
    pub qualifiers: Qualifiers,
    pub validity: ValidityInterval,
}

impl Claim {
    pub fn observed_at(&self) -> Timestamp {
        self.validity.from
    }

    /// AD-3 dedup identity: subject, predicate, normalized value, unit and sorted qualifiers.
    pub fn identity(&self) -> ClaimIdentity {
        let qualifiers =
            serde_json::to_string(&self.qualifiers).expect("qualifiers are serializable");
        let value = self.value.canonical_string();
        ClaimIdentity(stable_hash(&[
            self.subject_id.as_str(),
            self.predicate.as_str(),
            &value,
            self.unit.as_str(),
            &qualifiers,
        ]))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClaimIdentity(String);

impl ClaimIdentity {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ClaimIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl JsonSchema for ClaimIdentity {
    fn schema_name() -> Cow<'static, str> {
        "ClaimIdentity".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        <String as JsonSchema>::json_schema(generator)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceRelation {
    Support,
    Refute,
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceState {
    Sourced,
    Corroborated,
    Disputed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvidenceEdge {
    pub claim_id: ClaimIdentity,
    pub snapshot_id: String,
    pub relation: EvidenceRelation,
    pub excerpt: String,
    pub start: u32,
    pub end: u32,
    pub origin_cluster: String,
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct ClaimScope {
    pub subject_id: VariantId,
    pub predicate: Predicate,
    pub qualifiers: Qualifiers,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Assertion {
    pub subject_id: VariantId,
    pub predicate: Predicate,
    pub qualifiers: Qualifiers,
    pub claim_id: ClaimIdentity,
    pub state: EvidenceState,
}

impl Assertion {
    pub fn scope(&self) -> ClaimScope {
        ClaimScope {
            subject_id: self.subject_id.clone(),
            predicate: self.predicate,
            qualifiers: self.qualifiers.clone(),
        }
    }
}
