//! Story 3.2: the deterministic `ranking@1` engine (AD-6).
//!
//! Public-contract tests over deliberately asymmetric fixture pools: hard filters and their
//! reasons, eligible dated offers, exact cents, disputed fallbacks, fixed-scale scores,
//! tie-breaks, the coverage label boundary, the recorded candidate set and property-level
//! order independence. No provider, clock or I/O.

use answergraph_core::clarify::{Category, Constraints, PrimaryUse, Priority};
use answergraph_core::fact_schema::{Claim, EvidenceState, ValidityInterval};
use answergraph_core::normalize::{Currency, Money};
use answergraph_core::offers::{Offer, OfferCondition};
use answergraph_core::ranking::{
    BestLabel, CandidateResult, Criterion, CriterionScore, ExclusionReason, OfferPrice, PoolClaim,
    RankingOutcome, RankingRequest, rank,
};
use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Timestamp, Unit, VariantId};
use proptest::prelude::*;

const EVALUATED_AT: &str = "2026-11-29T12:00:00Z";
const FRESH: &str = "2026-11-20";

fn at(text: &str) -> Timestamp {
    Timestamp::parse(text).expect("fixture timestamp parses")
}

fn constraints(
    budget: Option<u64>,
    primary_use: Option<PrimaryUse>,
    priority: Option<Priority>,
) -> Constraints {
    Constraints {
        category: Category::Cameras,
        budget_max_usd_cents: budget,
        primary_use,
        priority,
    }
}

fn claim(
    subject: &str,
    predicate: Predicate,
    value: f64,
    unit: Unit,
    state: EvidenceState,
    observed: &str,
) -> PoolClaim {
    PoolClaim {
        claim: Claim {
            subject_id: VariantId::new(subject).unwrap(),
            predicate,
            value: Scalar::Number(value),
            unit,
            qualifiers: Qualifiers::default(),
            validity: ValidityInterval {
                from: at(observed),
                to: None,
            },
        },
        state,
    }
}

fn accepted(subject: &str, predicate: Predicate, value: f64, unit: Unit) -> PoolClaim {
    claim(
        subject,
        predicate,
        value,
        unit,
        EvidenceState::Corroborated,
        FRESH,
    )
}

/// All four scored criteria for one camera, observed fresh before the evaluation time.
fn camera(subject: &str, weight_g: f64, ibis: f64, megapixels: f64, fps_4k: f64) -> Vec<PoolClaim> {
    vec![
        accepted(subject, Predicate::Weight, weight_g, Unit::Gram),
        accepted(subject, Predicate::IbisStops, ibis, Unit::Stop),
        accepted(
            subject,
            Predicate::SensorMegapixels,
            megapixels,
            Unit::Megapixel,
        ),
        accepted(subject, Predicate::MaxVideoFps4k, fps_4k, Unit::Fps),
    ]
}

fn offer(
    subject: &str,
    price: f64,
    currency: Currency,
    condition: OfferCondition,
    observed: &str,
    retailer: &str,
) -> OfferPrice {
    OfferPrice::from_offer(
        &Offer::new(
            retailer,
            VariantId::new(subject).unwrap(),
            Money::new(price, currency).unwrap(),
            condition,
            at(observed),
            format!("https://{retailer}.example/{subject}"),
        )
        .unwrap(),
    )
    .unwrap()
}

fn request(
    claims: Vec<PoolClaim>,
    offers: Vec<OfferPrice>,
    constraints: Constraints,
    max_weight_g: Option<u32>,
) -> RankingRequest {
    RankingRequest {
        constraints,
        max_weight_g,
        data_cutoff: 42,
        evaluated_at: at(EVALUATED_AT),
        claims,
        offers,
    }
}

fn ids(outcome: &RankingOutcome) -> Vec<&str> {
    outcome
        .candidates
        .iter()
        .map(|candidate| candidate.subject_id.as_str())
        .collect()
}

fn exclusion(outcome: &RankingOutcome, subject: &str) -> ExclusionReason {
    outcome
        .excluded
        .iter()
        .find(|excluded| excluded.subject_id.as_str() == subject)
        .unwrap_or_else(|| panic!("{subject} should be excluded"))
        .reason
}

fn candidate<'a>(outcome: &'a RankingOutcome, subject: &str) -> &'a CandidateResult {
    outcome
        .candidates
        .iter()
        .find(|candidate| candidate.subject_id.as_str() == subject)
        .unwrap_or_else(|| panic!("{subject} should be an evaluated candidate"))
}

fn score_of(candidate: &CandidateResult, criterion: Criterion) -> &CriterionScore {
    candidate
        .criteria
        .iter()
        .find(|score| score.criterion == criterion)
        .expect("every evaluated candidate carries all four criteria")
}

#[test]
fn max_weight_limit_excludes_a_heavier_camera_with_its_reason() {
    // 450 g and exactly 500 g fit the limit; 550 g does not.
    let mut claims = camera("light-cam", 450.0, 5.0, 26.0, 60.0);
    claims.extend(camera("limit-cam", 500.0, 5.0, 26.0, 60.0));
    claims.extend(camera("heavy-cam", 550.0, 5.0, 26.0, 60.0));

    let outcome = rank(&request(
        claims,
        vec![],
        constraints(None, None, None),
        Some(500),
    ));

    let mut evaluated = ids(&outcome);
    evaluated.sort_unstable();
    assert_eq!(evaluated, vec!["light-cam", "limit-cam"]);
    assert_eq!(outcome.excluded.len(), 1);
    assert_eq!(
        exclusion(&outcome, "heavy-cam"),
        ExclusionReason::OverWeightLimit
    );
    assert_eq!(
        exclusion(&outcome, "heavy-cam").as_str(),
        "over weight limit"
    );
}

#[test]
fn budget_keeps_exact_cents_and_never_rounds_the_ceiling_up() {
    let priced = offer(
        "cents-cam",
        999.99,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-29T11:00:00Z",
        "adorama",
    );
    assert_eq!(priced.price_cents, 99_999, "a $999.99 offer is 99999 cents");

    let mut claims = camera("cents-cam", 600.0, 5.0, 26.0, 60.0);
    claims.extend(camera("round-cam", 600.0, 5.0, 26.0, 60.0));
    let offers = vec![
        priced,
        offer(
            "round-cam",
            1_000.00,
            Currency::Usd,
            OfferCondition::New,
            "2026-11-29T11:00:00Z",
            "bh",
        ),
    ];

    // A $999.99 ceiling admits $999.99 and refuses $1,000.00.
    let outcome = rank(&request(
        claims,
        offers,
        constraints(Some(99_999), None, None),
        None,
    ));

    assert_eq!(ids(&outcome), vec!["cents-cam"]);
    assert_eq!(
        exclusion(&outcome, "round-cam"),
        ExclusionReason::OverBudget
    );
}

#[test]
fn only_a_fresh_new_usd_offer_prices_a_candidate() {
    let mut claims = camera("good-cam", 600.0, 5.0, 26.0, 60.0);
    claims.extend(camera("used-cam", 600.0, 5.0, 26.0, 60.0));
    claims.extend(camera("eur-cam", 600.0, 5.0, 26.0, 60.0));
    claims.extend(camera("no-offer-cam", 600.0, 5.0, 26.0, 60.0));
    let offers = vec![
        // A cheaper euro offer never prices a USD guide, even beside a valid USD offer.
        offer(
            "good-cam",
            700.0,
            Currency::Eur,
            OfferCondition::New,
            "2026-11-29T11:00:00Z",
            "eu-camera",
        ),
        offer(
            "good-cam",
            950.0,
            Currency::Usd,
            OfferCondition::New,
            "2026-11-29T11:00:00Z",
            "adorama",
        ),
        offer(
            "used-cam",
            800.0,
            Currency::Usd,
            OfferCondition::Used,
            "2026-11-29T11:00:00Z",
            "adorama",
        ),
        offer(
            "eur-cam",
            800.0,
            Currency::Eur,
            OfferCondition::New,
            "2026-11-29T11:00:00Z",
            "eu-camera",
        ),
    ];

    let outcome = rank(&request(
        claims,
        offers,
        constraints(Some(100_000), None, None),
        None,
    ));

    assert_eq!(ids(&outcome), vec!["good-cam"]);
    for subject in ["used-cam", "eur-cam", "no-offer-cam"] {
        assert_eq!(exclusion(&outcome, subject), ExclusionReason::PriceUnknown);
        assert_eq!(exclusion(&outcome, subject).as_str(), "price unknown");
    }
}

#[test]
fn offer_freshness_boundary_includes_exactly_48_hours_and_excludes_one_millisecond_more() {
    let mut claims = camera("fresh-cam", 600.0, 5.0, 26.0, 60.0);
    claims.extend(camera("stale-cam", 600.0, 5.0, 26.0, 60.0));
    let offers = vec![
        // Exactly 48 h before the evaluation time is still fresh.
        offer(
            "fresh-cam",
            900.0,
            Currency::Usd,
            OfferCondition::New,
            "2026-11-27T12:00:00Z",
            "adorama",
        ),
        // One millisecond past the horizon is not.
        offer(
            "stale-cam",
            900.0,
            Currency::Usd,
            OfferCondition::New,
            "2026-11-27T11:59:59.999Z",
            "adorama",
        ),
    ];

    let outcome = rank(&request(
        claims,
        offers,
        constraints(Some(100_000), None, None),
        None,
    ));

    assert_eq!(ids(&outcome), vec!["fresh-cam"]);
    assert_eq!(
        exclusion(&outcome, "stale-cam"),
        ExclusionReason::PriceUnknown
    );
}

#[test]
fn priority_changes_the_top_pick_on_the_same_pool() {
    let mut claims = camera("alpha-video", 600.0, 5.0, 26.0, 120.0);
    claims.extend(camera("beta-photo", 700.0, 7.0, 45.0, 30.0));

    let video = rank(&request(
        claims.clone(),
        vec![],
        constraints(None, Some(PrimaryUse::Video), Some(Priority::VideoQuality)),
        None,
    ));
    assert_eq!(
        video.best.as_ref().unwrap().subject_id.as_str(),
        "alpha-video"
    );
    assert_eq!(ids(&video), vec!["alpha-video", "beta-photo"]);
    assert_eq!(candidate(&video, "alpha-video").score, 7_989);
    assert_eq!(candidate(&video, "beta-photo").score, 3_790);

    let photos = rank(&request(
        claims,
        vec![],
        constraints(None, Some(PrimaryUse::Photos), Some(Priority::ImageQuality)),
        None,
    ));
    assert_eq!(
        photos.best.as_ref().unwrap().subject_id.as_str(),
        "beta-photo"
    );
    assert_eq!(ids(&photos), vec!["beta-photo", "alpha-video"]);
    assert_eq!(candidate(&photos, "beta-photo").score, 7_014);
    assert_eq!(candidate(&photos, "alpha-video").score, 5_463);
}

#[test]
fn equal_scores_tie_break_on_subject_id_not_input_order() {
    // Identical facts; only the ids differ, and "acme-one" sorts first.
    let mut claims = camera("acme-two", 600.0, 5.0, 26.0, 60.0);
    claims.extend(camera("acme-one", 600.0, 5.0, 26.0, 60.0));

    let forward = rank(&request(
        claims.clone(),
        vec![],
        constraints(None, None, None),
        None,
    ));
    assert_eq!(
        candidate(&forward, "acme-one").score,
        candidate(&forward, "acme-two").score
    );
    assert_eq!(ids(&forward), vec!["acme-one", "acme-two"]);
    assert_eq!(
        forward.best.as_ref().unwrap().subject_id.as_str(),
        "acme-one"
    );

    // Reversing the input order cannot change the tie-break.
    claims.reverse();
    let reversed = rank(&request(
        claims,
        vec![],
        constraints(None, None, None),
        None,
    ));
    assert_eq!(reversed, forward);
}

#[test]
fn a_disputed_fact_ranks_on_its_last_accepted_value() {
    let mut claims = camera("disputed-cam", 450.0, 5.0, 26.0, 60.0);
    claims.push(claim(
        "disputed-cam",
        Predicate::Weight,
        600.0,
        Unit::Gram,
        EvidenceState::Disputed,
        "2026-11-28T09:00:00Z",
    ));

    let outcome = rank(&request(
        claims,
        vec![],
        constraints(None, None, None),
        Some(500),
    ));
    // 450 g (the last accepted value) fits the 500 g limit; the disputed 600 g would not.
    assert_eq!(ids(&outcome), vec!["disputed-cam"]);
    assert!(outcome.excluded.is_empty());
    let portability = score_of(candidate(&outcome, "disputed-cam"), Criterion::Portability);
    assert_eq!(portability.normalized, Some(8_334));

    let accepted_only = rank(&request(
        camera("disputed-cam", 450.0, 5.0, 26.0, 60.0),
        vec![],
        constraints(None, None, None),
        Some(500),
    ));
    assert_eq!(
        candidate(&outcome, "disputed-cam").score,
        candidate(&accepted_only, "disputed-cam").score
    );

    // With no accepted value to fall back on, a disputed weight cannot pass a hard limit.
    let mut only_disputed = camera("disputed-cam", 450.0, 5.0, 26.0, 60.0);
    only_disputed.retain(|entry| entry.claim.predicate != Predicate::Weight);
    only_disputed.push(claim(
        "disputed-cam",
        Predicate::Weight,
        600.0,
        Unit::Gram,
        EvidenceState::Disputed,
        "2026-11-28T09:00:00Z",
    ));
    let unknown = rank(&request(
        only_disputed,
        vec![],
        constraints(None, None, None),
        Some(500),
    ));
    assert_eq!(
        exclusion(&unknown, "disputed-cam"),
        ExclusionReason::WeightUnknown
    );
}

#[test]
fn output_records_versions_weights_cutoff_coverage_and_best_among_evaluated() {
    let mut claims = camera("alpha-video", 600.0, 5.0, 26.0, 120.0);
    claims.extend(camera("beta-photo", 700.0, 7.0, 45.0, 30.0));
    claims.extend(camera("heavy-cam", 800.0, 7.0, 45.0, 120.0));

    let outcome = rank(&request(
        claims,
        vec![],
        constraints(None, None, None),
        Some(700),
    ));

    assert_eq!(outcome.ranking, "ranking@1");
    assert_eq!(outcome.policy, "policy@1");
    assert_eq!(outcome.data_cutoff, 42);
    assert_eq!(outcome.evaluated_at, at(EVALUATED_AT));
    assert_eq!(outcome.min_coverage_percent, 75);

    assert_eq!(outcome.weights.len(), 4);
    assert_eq!(
        outcome
            .weights
            .iter()
            .map(|weight| weight.weight_percent)
            .sum::<u8>(),
        100
    );
    assert_eq!(ids(&outcome), vec!["alpha-video", "beta-photo"]);
    assert_eq!(
        exclusion(&outcome, "heavy-cam"),
        ExclusionReason::OverWeightLimit
    );

    for subject in ["alpha-video", "beta-photo"] {
        let candidate = candidate(&outcome, subject);
        assert_eq!(candidate.criteria.len(), 4);
        assert_eq!(candidate.coverage_percent, 100);
        assert!(candidate.uncertain.is_empty());
        let weighted: u32 = candidate
            .criteria
            .iter()
            .map(|score| u32::from(score.weight_percent) * score.normalized.unwrap() / 100)
            .sum();
        assert_eq!(candidate.score, weighted);
    }

    let best = outcome.best.as_ref().unwrap();
    assert_eq!(best.subject_id.as_str(), "alpha-video");
    assert_eq!(best.score, candidate(&outcome, "alpha-video").score);
    assert_eq!(best.coverage_percent, 100);
    assert_eq!(best.label, BestLabel::TopPick);
    assert!(
        outcome
            .explanation
            .contains("Best among 2 evaluated candidates"),
        "explanation was {}",
        outcome.explanation
    );
    assert!(outcome.explanation.contains("alpha-video"));

    // A primary use alone sets the default weights when no priority is given.
    let photos = rank(&request(
        camera("alpha-video", 600.0, 5.0, 26.0, 120.0),
        vec![],
        constraints(None, Some(PrimaryUse::Photos), None),
        None,
    ));
    let image_weight = photos
        .weights
        .iter()
        .find(|weight| weight.criterion == Criterion::ImageQuality)
        .unwrap()
        .weight_percent;
    assert_eq!(image_weight, 40);

    // An empty pool has no best pick.
    let empty = rank(&request(
        vec![],
        vec![],
        constraints(None, None, None),
        None,
    ));
    assert!(empty.best.is_none());
    assert!(empty.candidates.is_empty());
    assert!(empty.explanation.contains("No candidate"));
}

#[test]
fn re_ranking_after_a_preference_change_makes_zero_ember_calls() {
    // The engine is pure: the core crate has no runtime provider dependency, so
    // rank cannot reach Ember even indirectly.
    let manifest = include_str!("../Cargo.toml");
    let runtime_dependencies = manifest.split("[dev-dependencies]").next().unwrap();
    assert!(
        !runtime_dependencies.contains("providers"),
        "the deterministic ranking engine must not link a provider"
    );

    let mut claims = camera("alpha-video", 600.0, 5.0, 26.0, 120.0);
    claims.extend(camera("beta-photo", 700.0, 7.0, 45.0, 30.0));
    let balanced = rank(&request(
        claims.clone(),
        vec![],
        constraints(None, None, None),
        None,
    ));
    let video = rank(&request(
        claims.clone(),
        vec![],
        constraints(None, None, Some(Priority::VideoQuality)),
        None,
    ));
    let again = rank(&request(
        claims,
        vec![],
        constraints(None, None, Some(Priority::VideoQuality)),
        None,
    ));

    // A preference change re-ranks the same evidence deterministically.
    assert_eq!(video, again);
    assert_ne!(balanced.weights, video.weights);
    assert_ne!(balanced.best, video.best);
}

#[test]
fn unknown_hard_attributes_exclude_and_missing_soft_values_never_improve_scores() {
    // A weight limit is a hard attribute: no weight claim means no eligible candidate.
    let mut claims = camera("known-cam", 450.0, 5.0, 26.0, 60.0);
    claims.extend(camera("unknown-weight-cam", 450.0, 5.0, 26.0, 60.0));
    claims.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "unknown-weight-cam"
            && entry.claim.predicate == Predicate::Weight)
    });
    let limited = rank(&request(
        claims,
        vec![],
        constraints(None, None, None),
        Some(500),
    ));
    assert_eq!(ids(&limited), vec!["known-cam"]);
    assert_eq!(
        exclusion(&limited, "unknown-weight-cam"),
        ExclusionReason::WeightUnknown
    );

    // Missing a soft value scores exactly like the worst measured value, never better.
    let mut soft = camera("missing-video", 600.0, 5.0, 26.0, 60.0);
    soft.extend(camera("weak-video", 600.0, 5.0, 26.0, 24.0));
    soft.extend(camera("strong-video", 600.0, 5.0, 26.0, 120.0));
    soft.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "missing-video"
            && entry.claim.predicate == Predicate::MaxVideoFps4k)
    });
    let scored = rank(&request(soft, vec![], constraints(None, None, None), None));

    let missing = candidate(&scored, "missing-video");
    let weak = candidate(&scored, "weak-video");
    let strong = candidate(&scored, "strong-video");
    assert_eq!(missing.score, weak.score, "missingness is not a bonus");
    assert_eq!(missing.score, 4_149);
    assert_eq!(strong.score, 6_649);
    assert_eq!(missing.coverage_percent, 75);
    assert_eq!(weak.coverage_percent, 100);
    assert_eq!(missing.uncertain, vec![Criterion::VideoQuality]);
    let missing_video = score_of(missing, Criterion::VideoQuality);
    assert!(!missing_video.known);
    assert_eq!(missing_video.normalized, None);
    assert!(score_of(weak, Criterion::VideoQuality).known);
}

#[test]
fn minimum_coverage_boundary_separates_a_top_pick_from_incomplete_data() {
    // Balanced weights: three known criteria are exactly the 75% threshold.
    let mut at_threshold = camera("three-known", 300.0, 8.0, 12.0, 24.0);
    at_threshold.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "three-known"
            && entry.claim.predicate == Predicate::MaxVideoFps4k)
    });
    at_threshold.extend(camera("all-worst", 1_200.0, 0.0, 12.0, 24.0));
    let exact = rank(&request(
        at_threshold,
        vec![],
        constraints(None, None, None),
        None,
    ));
    let best = exact.best.as_ref().unwrap();
    assert_eq!(best.subject_id.as_str(), "three-known");
    assert_eq!(best.coverage_percent, 75);
    assert_eq!(best.label, BestLabel::TopPick);

    // One criterion fewer (50%) is below the threshold: still the best available, but qualified.
    let mut below = camera("two-known", 300.0, 8.0, 12.0, 24.0);
    below.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "two-known"
            && matches!(
                entry.claim.predicate,
                Predicate::MaxVideoFps4k | Predicate::SensorMegapixels
            ))
    });
    below.extend(camera("all-worst", 1_200.0, 0.0, 12.0, 24.0));
    let incomplete = rank(&request(below, vec![], constraints(None, None, None), None));
    let best = incomplete.best.as_ref().unwrap();
    assert_eq!(best.subject_id.as_str(), "two-known");
    assert_eq!(best.coverage_percent, 50);
    assert_eq!(best.label, BestLabel::IncompleteData);
    assert!(
        incomplete
            .explanation
            .contains("Best among 2 evaluated candidates")
    );
    assert!(
        incomplete
            .explanation
            .contains("not an unconditional top pick")
    );

    // Priority weights move the boundary: missing the 55% criterion leaves 45% coverage,
    // while missing a 15% criterion leaves 85%.
    let mut priority_pool = camera("no-video", 300.0, 8.0, 50.0, 24.0);
    priority_pool.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "no-video"
            && entry.claim.predicate == Predicate::MaxVideoFps4k)
    });
    priority_pool.extend(camera("all-worst", 1_200.0, 0.0, 12.0, 24.0));
    let low = rank(&request(
        priority_pool,
        vec![],
        constraints(None, None, Some(Priority::VideoQuality)),
        None,
    ));
    assert_eq!(low.best.as_ref().unwrap().coverage_percent, 45);
    assert_eq!(low.best.as_ref().unwrap().label, BestLabel::IncompleteData);

    let mut high_pool = camera("no-image", 300.0, 8.0, 12.0, 120.0);
    high_pool.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "no-image"
            && entry.claim.predicate == Predicate::SensorMegapixels)
    });
    high_pool.extend(camera("all-worst", 1_200.0, 0.0, 12.0, 24.0));
    let high = rank(&request(
        high_pool,
        vec![],
        constraints(None, None, Some(Priority::VideoQuality)),
        None,
    ));
    assert_eq!(high.best.as_ref().unwrap().coverage_percent, 85);
    assert_eq!(high.best.as_ref().unwrap().label, BestLabel::TopPick);
}

#[test]
fn stale_measured_claims_are_unknown_at_the_predicate_horizon() {
    // The measured horizon is six 30-day months: exactly 180 days old is still current.
    let mut claims = camera("fresh-measure", 600.0, 5.0, 26.0, 60.0);
    claims.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "fresh-measure"
            && entry.claim.predicate == Predicate::IbisStops)
    });
    claims.push(claim(
        "fresh-measure",
        Predicate::IbisStops,
        4.0,
        Unit::Stop,
        EvidenceState::Corroborated,
        "2026-06-02T12:00:00Z",
    ));
    claims.extend(camera("stale-measure", 600.0, 5.0, 26.0, 60.0));
    claims.retain(|entry| {
        !(entry.claim.subject_id.as_str() == "stale-measure"
            && entry.claim.predicate == Predicate::IbisStops)
    });
    claims.push(claim(
        "stale-measure",
        Predicate::IbisStops,
        4.0,
        Unit::Stop,
        EvidenceState::Corroborated,
        "2026-06-02T11:59:59.999Z",
    ));

    let outcome = rank(&request(
        claims,
        vec![],
        constraints(None, None, Some(Priority::LowLight)),
        None,
    ));

    let fresh = candidate(&outcome, "fresh-measure");
    let stale = candidate(&outcome, "stale-measure");
    assert!(score_of(fresh, Criterion::LowLight).known);
    assert_eq!(fresh.coverage_percent, 100);
    assert_eq!(fresh.score, 4_864);
    // The expired measurement is uncertainty, not a value: it scores as unknown.
    assert!(!score_of(stale, Criterion::LowLight).known);
    assert_eq!(stale.uncertain, vec![Criterion::LowLight]);
    assert_eq!(stale.coverage_percent, 45);
    assert_eq!(stale.score, 2_114);
}

#[test]
fn commercial_metadata_cannot_change_ranking() {
    let subject = VariantId::new("same-cam").unwrap();
    let plain = Offer::new(
        "adorama",
        subject.clone(),
        Money::new(950.0, Currency::Usd).unwrap(),
        OfferCondition::New,
        at("2026-11-29T11:00:00Z"),
        "https://adorama.example/same-cam",
    )
    .unwrap();
    let tracked = Offer::new(
        "affiliate-network",
        subject,
        Money::new(950.0, Currency::Usd).unwrap(),
        OfferCondition::New,
        at("2026-11-29T11:00:00Z"),
        "https://tracker.example/same-cam?commission=0.9",
    )
    .unwrap();

    let priced_plain = OfferPrice::from_offer(&plain).unwrap();
    let priced_tracked = OfferPrice::from_offer(&tracked).unwrap();
    assert_eq!(priced_plain, priced_tracked);

    // The ranking input carries no retailer, URL, commission, affiliate or payment field.
    let serialized = serde_json::to_string(&priced_plain).unwrap();
    for absent in ["url", "retailer", "commission", "affiliate", "payment"] {
        assert!(
            !serialized.contains(absent),
            "ranking input leaked `{absent}`: {serialized}"
        );
    }

    let claims = camera("same-cam", 600.0, 5.0, 26.0, 60.0);
    let request_plain = request(
        claims.clone(),
        vec![priced_plain],
        constraints(Some(100_000), None, None),
        None,
    );
    let request_tracked = request(
        claims,
        vec![priced_tracked],
        constraints(Some(100_000), None, None),
        None,
    );
    let serialized_request = serde_json::to_string(&request_plain).unwrap();
    for absent in ["url", "retailer", "commission", "affiliate", "payment"] {
        assert!(
            !serialized_request.contains(absent),
            "ranking request leaked `{absent}`"
        );
    }
    assert_eq!(rank(&request_plain), rank(&request_tracked));
}

fn pool_for(values: &[(u16, u8, u16, u8)]) -> (Vec<PoolClaim>, Vec<OfferPrice>) {
    let mut claims = Vec::new();
    let mut offers = Vec::new();
    for (index, (grams, ibis_tenths, megapixel_tenths, fps)) in values.iter().enumerate() {
        let subject = format!("cam-{index}");
        claims.extend(camera(
            &subject,
            f64::from(*grams),
            f64::from(*ibis_tenths) / 10.0,
            f64::from(*megapixel_tenths) / 10.0,
            f64::from(*fps),
        ));
        offers.push(offer(
            &subject,
            900.0,
            Currency::Usd,
            OfferCondition::New,
            "2026-11-29T10:00:00Z",
            "shop",
        ));
    }
    (claims, offers)
}

/// A deterministic reordering from generated keys, so the property needs no new dependency.
fn shuffled<T: Clone>(items: &[T], key: &[u16]) -> Vec<T> {
    let mut items = items.to_vec();
    for (index, value) in key.iter().enumerate().take(items.len().saturating_sub(1)) {
        let remaining = items.len() - index;
        items.swap(index, index + usize::from(*value) % remaining);
    }
    items
}

fn assert_ranked_order(outcome: &RankingOutcome) {
    for pair in outcome.candidates.windows(2) {
        assert!(
            pair[0].score > pair[1].score
                || (pair[0].score == pair[1].score && pair[0].subject_id < pair[1].subject_id),
            "{:?} must sort before {:?}",
            pair[0].subject_id,
            pair[1].subject_id
        );
    }
}

proptest! {
    #[test]
    fn candidate_order_does_not_change_scores_or_tie_breaks(
        values in prop::collection::vec((200u16..1400, 0u8..=80, 100u16..=600, 20u8..=130), 1..6),
        key in prop::collection::vec(any::<u16>(), 1..16),
    ) {
        let (claims, offers) = pool_for(&values);
        let base = rank(&request(claims.clone(), offers.clone(), constraints(None, None, None), None));
        let reordered = rank(&request(
            shuffled(&claims, &key),
            shuffled(&offers, &key),
            constraints(None, None, None),
            None,
        ));
        assert_ranked_order(&base);
        prop_assert_eq!(reordered, base);
    }

    #[test]
    fn an_unrelated_candidate_does_not_change_scores_or_tie_breaks(
        values in prop::collection::vec((200u16..1400, 0u8..=80, 100u16..=600, 20u8..=130), 1..6),
        extra in (200u16..1400, 0u8..=80, 100u16..=600, 20u8..=130),
    ) {
        let (claims, offers) = pool_for(&values);
        let base = rank(&request(claims, offers, constraints(None, None, None), None));

        let mut extended = values;
        extended.push(extra);
        let (more_claims, more_offers) = pool_for(&extended);
        let extended = rank(&request(more_claims, more_offers, constraints(None, None, None), None));

        let base_ids: Vec<&str> = ids(&base);
        for original in &base.candidates {
            let same = candidate(&extended, original.subject_id.as_str());
            prop_assert_eq!(same.score, original.score);
            prop_assert_eq!(same.coverage_percent, original.coverage_percent);
            prop_assert_eq!(&same.criteria, &original.criteria);
        }
        let kept: Vec<&str> = extended
            .candidates
            .iter()
            .map(|candidate| candidate.subject_id.as_str())
            .filter(|subject| base_ids.contains(subject))
            .collect();
        prop_assert_eq!(kept, base_ids);
        assert_ranked_order(&extended);
    }
}
