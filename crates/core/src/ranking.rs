//! AD-6 `rank(pool, constraints, ranking@1)`: hard filters first, then fixed-scale soft scores.
//!
//! Deterministic and offline: no provider, clock or I/O. `ranking@1` makes these choices,
//! each minimal and visible in the output rather than inferred from prose:
//!
//! - **Candidate set.** Every subject with at least one claim in the pool; offers alone never
//!   create a candidate. `data_cutoff` is the caller's event high-watermark and `evaluated_at`
//!   is the caller's clock, so a historical guide re-ranks at its recorded time.
//! - **Hard filters, in order.** A stated budget ceiling requires a new-condition USD offer
//!   inside the 48-hour price horizon; no such offer (missing, expired, other currency or
//!   condition) is `price unknown`, and a cheaper eligible offer above the ceiling is
//!   `over budget`. A stated weight limit then requires a current weight, else `weight unknown`
//!   or `over weight limit`. Money is compared in exact cents, so a $999.99 ceiling never
//!   admits a $1,000.00 offer. An unknown hard attribute always excludes.
//! - **Effective values.** The newest accepted (`Sourced`/`Corroborated`) claim in the
//!   unqualified scope. Disputed claims never supply a value: a disputed scope ranks on its
//!   last accepted value, and one with no accepted value is unknown. Claims past their
//!   predicate freshness horizon are unknown too, except product-lifetime specs.
//! - **Soft scores.** Four criteria on fixed reference scales: portability = weight
//!   (300 g scores 10000, 1200 g scores 0), low light = IBIS stops (0 to 8), image quality =
//!   sensor megapixels (12 to 50), video quality = 4K fps (24 to 120). Each is an integer
//!   0..=10000, weighted by priority (55% for the stated priority, 15% each otherwise) or by
//!   primary use when no priority is stated (40% for video or photos, 25% each for hybrid and
//!   for no preference). A missing value contributes nothing, never a bonus, and reduces
//!   coverage instead.
//! - **Coverage and labels.** Coverage is the weight share of known criteria. A best candidate
//!   below the 75% minimum keeps the truthful "best among N evaluated candidates" explanation
//!   but is labelled `IncompleteData`, never an unconditional top pick.
//! - **Order.** Score descending, then `subject_id` ascending; input order is irrelevant.
//!
//! Commercial metadata cannot enter: `rank` reads only `OfferPrice`, which drops retailer and
//! URL, and the output types carry no commission or payment field.
//!
//! shortcut: one criterion per predicate (IBIS for low light, megapixels for image quality);
//! add measured low-light and dynamic-range predicates before claiming more than a proxy.
//! shortcut: qualified claims (battery-included weight, measurement standard) are not merged
//! into the unqualified scope; ranking@1 leaves those scopes unknown.

use crate::clarify::{Constraints, PrimaryUse, Priority};
use crate::fact_schema::{Claim, ClaimIdentity, EvidenceState};
use crate::normalize::{Currency, NormalizeError};
use crate::offers::{Offer, OfferCondition};
use crate::vocabulary::{Predicate, Timestamp, VariantId};
use serde::Serialize;
use std::collections::BTreeSet;

pub const RANKING_VERSION: &str = "ranking@1";
pub const POLICY_VERSION: &str = "policy@1";
/// A best candidate below this weight share of known criteria is not an unconditional top pick.
pub const MIN_COVERAGE_PERCENT: u8 = 75;

const CRITERIA: [Criterion; 4] = [
    Criterion::Portability,
    Criterion::LowLight,
    Criterion::ImageQuality,
    Criterion::VideoQuality,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Criterion {
    Portability,
    LowLight,
    ImageQuality,
    VideoQuality,
}

impl Criterion {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Portability => "portability",
            Self::LowLight => "low_light",
            Self::ImageQuality => "image_quality",
            Self::VideoQuality => "video_quality",
        }
    }

    const fn predicate(self) -> Predicate {
        match self {
            Self::Portability => Predicate::Weight,
            Self::LowLight => Predicate::IbisStops,
            Self::ImageQuality => Predicate::SensorMegapixels,
            Self::VideoQuality => Predicate::MaxVideoFps4k,
        }
    }

    /// Fixed reference scale in tenths of the canonical unit: (low, high, lower is better).
    const fn scale(self) -> (i64, i64, bool) {
        match self {
            Self::Portability => (3_000, 12_000, true),
            Self::LowLight => (0, 80, false),
            Self::ImageQuality => (120, 500, false),
            Self::VideoQuality => (240, 1_200, false),
        }
    }
}

/// One dated price observation, reduced so ranking cannot see retailer or URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OfferPrice {
    pub subject_id: VariantId,
    pub price_cents: u64,
    pub currency: Currency,
    pub condition: OfferCondition,
    pub observed_at: Timestamp,
}

impl OfferPrice {
    /// Drops retailer and URL: commercial metadata cannot reach `rank`.
    pub fn from_offer(offer: &Offer) -> Result<Self, NormalizeError> {
        let money = offer.money()?;
        Ok(Self {
            subject_id: offer.subject_id.clone(),
            price_cents: (money.amount * 100.0).round() as u64,
            currency: offer.currency,
            condition: offer.condition,
            observed_at: offer.observed_at,
        })
    }
}

/// One observed claim and its evidence state; the pool is the claim history ranking reads.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PoolClaim {
    pub claim: Claim,
    pub state: EvidenceState,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RankingRequest {
    pub constraints: Constraints,
    /// A caller-supplied hard ceiling in grams; the soft Portability priority never implies one.
    pub max_weight_g: Option<u32>,
    /// Event high-watermark this ranking is based on.
    pub data_cutoff: u64,
    /// Explicit clock for offer and claim freshness.
    pub evaluated_at: Timestamp,
    pub claims: Vec<PoolClaim>,
    pub offers: Vec<OfferPrice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CriterionWeight {
    pub criterion: Criterion,
    pub weight_percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CriterionScore {
    pub criterion: Criterion,
    pub weight_percent: u8,
    /// False when the value is missing, stale or unaccepted; it then contributes nothing.
    pub known: bool,
    /// Integer 0..=10000 on the criterion's fixed scale, present only when known.
    pub normalized: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CandidateResult {
    pub subject_id: VariantId,
    /// Weighted basis points, 0..=10000.
    pub score: u32,
    /// Weight share of known criteria, 0..=100.
    pub coverage_percent: u8,
    pub criteria: Vec<CriterionScore>,
    pub uncertain: Vec<Criterion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionReason {
    OverBudget,
    PriceUnknown,
    OverWeightLimit,
    WeightUnknown,
}

impl ExclusionReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OverBudget => "over budget",
            Self::PriceUnknown => "price unknown",
            Self::OverWeightLimit => "over weight limit",
            Self::WeightUnknown => "weight unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExcludedCandidate {
    pub subject_id: VariantId,
    pub reason: ExclusionReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BestLabel {
    TopPick,
    IncompleteData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BestPick {
    pub subject_id: VariantId,
    pub score: u32,
    pub coverage_percent: u8,
    pub label: BestLabel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RankingOutcome {
    pub ranking: &'static str,
    pub policy: &'static str,
    pub data_cutoff: u64,
    pub evaluated_at: Timestamp,
    pub weights: Vec<CriterionWeight>,
    pub min_coverage_percent: u8,
    /// Eligible candidates in rank order.
    pub candidates: Vec<CandidateResult>,
    /// Candidates a hard filter removed, with the reason.
    pub excluded: Vec<ExcludedCandidate>,
    pub best: Option<BestPick>,
    pub explanation: String,
}

pub fn rank(request: &RankingRequest) -> RankingOutcome {
    let weights = weights_for(&request.constraints);
    let subjects: BTreeSet<VariantId> = request
        .claims
        .iter()
        .map(|entry| entry.claim.subject_id.clone())
        .collect();

    let mut candidates = Vec::new();
    let mut excluded = Vec::new();
    for subject in subjects {
        let weight = effective_value(request, &subject, Predicate::Weight);
        if let Some(reason) = exclusion_reason(request, &subject, weight) {
            excluded.push(ExcludedCandidate {
                subject_id: subject,
                reason,
            });
            continue;
        }
        let values: Vec<Option<f64>> = CRITERIA
            .iter()
            .map(|criterion| effective_value(request, &subject, criterion.predicate()))
            .collect();
        let (score, coverage_percent, criteria) = score_candidate(&values, &weights);
        let uncertain = criteria
            .iter()
            .filter(|criterion| !criterion.known)
            .map(|criterion| criterion.criterion)
            .collect();
        candidates.push(CandidateResult {
            subject_id: subject,
            score,
            coverage_percent,
            criteria,
            uncertain,
        });
    }

    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.subject_id.cmp(&right.subject_id))
    });
    excluded.sort_by(|left, right| left.subject_id.cmp(&right.subject_id));

    let best = candidates.first().map(|candidate| BestPick {
        subject_id: candidate.subject_id.clone(),
        score: candidate.score,
        coverage_percent: candidate.coverage_percent,
        label: if candidate.coverage_percent >= MIN_COVERAGE_PERCENT {
            BestLabel::TopPick
        } else {
            BestLabel::IncompleteData
        },
    });
    let explanation = explain(&candidates, &excluded, best.as_ref());

    RankingOutcome {
        ranking: RANKING_VERSION,
        policy: POLICY_VERSION,
        data_cutoff: request.data_cutoff,
        evaluated_at: request.evaluated_at,
        weights,
        min_coverage_percent: MIN_COVERAGE_PERCENT,
        candidates,
        excluded,
        best,
        explanation,
    }
}

/// The newest accepted claim's value, or `None` when the scope is unknown.
fn effective_value(
    request: &RankingRequest,
    subject: &VariantId,
    predicate: Predicate,
) -> Option<f64> {
    let mut best: Option<(Timestamp, ClaimIdentity, f64)> = None;
    for entry in &request.claims {
        let claim = &entry.claim;
        if &claim.subject_id != subject || claim.predicate != predicate {
            continue;
        }
        if !matches!(
            entry.state,
            EvidenceState::Sourced | EvidenceState::Corroborated
        ) {
            continue;
        }
        // Qualifiers are part of claim identity; ranking@1 never merges them into this scope.
        if !claim.qualifiers.keys().is_empty() {
            continue;
        }
        if claim
            .validity
            .to
            .is_some_and(|to| request.evaluated_at > to)
        {
            continue;
        }
        if predicate.is_expired(claim.observed_at(), request.evaluated_at) {
            continue;
        }
        let Some(value) = claim.value.as_number() else {
            continue;
        };
        let key = (claim.observed_at(), claim.identity());
        let newer = best
            .as_ref()
            .is_none_or(|(observed_at, identity, _)| key > (*observed_at, identity.clone()));
        if newer {
            best = Some((key.0, key.1, value));
        }
    }
    best.map(|(_, _, value)| value)
}

fn exclusion_reason(
    request: &RankingRequest,
    subject: &VariantId,
    weight: Option<f64>,
) -> Option<ExclusionReason> {
    if let Some(ceiling) = request.constraints.budget_max_usd_cents {
        match cheapest_offer(request, subject) {
            None => return Some(ExclusionReason::PriceUnknown),
            Some(price_cents) if price_cents > ceiling => return Some(ExclusionReason::OverBudget),
            Some(_) => {}
        }
    }
    if let Some(limit_g) = request.max_weight_g {
        match weight {
            None => return Some(ExclusionReason::WeightUnknown),
            Some(grams) if grams > f64::from(limit_g) => {
                return Some(ExclusionReason::OverWeightLimit);
            }
            Some(_) => {}
        }
    }
    None
}

/// `ranking@1` prices new-condition USD offers inside the price horizon; the cheapest wins.
fn cheapest_offer(request: &RankingRequest, subject: &VariantId) -> Option<u64> {
    request
        .offers
        .iter()
        .filter(|offer| &offer.subject_id == subject)
        .filter(|offer| offer.currency == Currency::Usd && offer.condition == OfferCondition::New)
        .filter(|offer| !Offer::freshness().is_expired(offer.observed_at, request.evaluated_at))
        .map(|offer| offer.price_cents)
        .min()
}

fn score_candidate(
    values: &[Option<f64>],
    weights: &[CriterionWeight],
) -> (u32, u8, Vec<CriterionScore>) {
    let mut score = 0;
    let mut coverage_percent = 0;
    let mut criteria = Vec::with_capacity(CRITERIA.len());
    for (index, criterion) in CRITERIA.iter().enumerate() {
        let weight_percent = weights[index].weight_percent;
        let normalized = values[index].map(|value| normalize(*criterion, value));
        if let Some(normalized) = normalized {
            score += u32::from(weight_percent) * normalized / 100;
            coverage_percent += weight_percent;
        }
        criteria.push(CriterionScore {
            criterion: *criterion,
            weight_percent,
            known: normalized.is_some(),
            normalized,
        });
    }
    (score, coverage_percent, criteria)
}

/// Maps a value onto its fixed reference scale as integer basis points.
fn normalize(criterion: Criterion, value: f64) -> u32 {
    let (low, high, lower_is_better) = criterion.scale();
    let span = high - low;
    let tenths = (value * 10.0).round() as i64;
    let scaled = ((tenths - low).clamp(0, span) * 10_000 / span) as u32;
    if lower_is_better {
        10_000 - scaled
    } else {
        scaled
    }
}

fn weights_for(constraints: &Constraints) -> Vec<CriterionWeight> {
    let percent = match (constraints.priority, constraints.primary_use) {
        (Some(Priority::Portability), _) => [55, 15, 15, 15],
        (Some(Priority::LowLight), _) => [15, 55, 15, 15],
        (Some(Priority::ImageQuality), _) => [15, 15, 55, 15],
        (Some(Priority::VideoQuality), _) => [15, 15, 15, 55],
        (None, Some(PrimaryUse::Video)) => [20, 20, 20, 40],
        (None, Some(PrimaryUse::Photos)) => [20, 20, 40, 20],
        (None, Some(PrimaryUse::Hybrid)) | (None, None) => [25, 25, 25, 25],
    };
    CRITERIA
        .iter()
        .zip(percent)
        .map(|(criterion, weight_percent)| CriterionWeight {
            criterion: *criterion,
            weight_percent,
        })
        .collect()
}

fn explain(
    candidates: &[CandidateResult],
    excluded: &[ExcludedCandidate],
    best: Option<&BestPick>,
) -> String {
    let Some(best) = best else {
        return format!(
            "No candidate met the hard constraints under {RANKING_VERSION}: {} excluded.",
            excluded.len()
        );
    };
    let mut text = format!(
        "Best among {} evaluated candidates: {} scores {}/10000 with {}% data coverage under {}.",
        candidates.len(),
        best.subject_id,
        best.score,
        best.coverage_percent,
        RANKING_VERSION
    );
    if !excluded.is_empty() {
        text.push_str(&format!(
            " {} excluded by a hard constraint.",
            excluded.len()
        ));
    }
    if best.label == BestLabel::IncompleteData {
        text.push_str(&format!(
            " Data coverage is below the {MIN_COVERAGE_PERCENT}% minimum, so this is not an unconditional top pick."
        ));
    }
    text
}
