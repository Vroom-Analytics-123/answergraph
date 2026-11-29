//! Story 3.2: the deterministic `ranking@1` engine (AD-6).
//!
//! Public-contract tests over deliberately asymmetric fixture pools: policy-selected
//! assertions (not observation history), the documented qualifier scopes, hard filters and
//! their reasons, eligible dated offers, exact cents, disputed fallbacks, fixed-scale scores,
//! tie-breaks, the coverage label boundary, evaluation-time bounds, the recorded candidate set
//! and property-level order independence. No provider, clock or I/O.

use answergraph_core::clarify::{Category, Constraints, PrimaryUse, Priority};
use answergraph_core::fact_schema::{
    Assertion, Claim, ClaimIdentity, EvidenceState, Fact, ValidityInterval,
};
use answergraph_core::normalize::{Currency, Money};
use answergraph_core::offers::{Offer, OfferCondition};
use answergraph_core::ranking::{
    BestLabel, CandidateResult, Criterion, CriterionScore, ExclusionReason, OfferPrice,
    PoolAssertion, RankingOutcome, RankingRequest, rank,
};
use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Timestamp, Unit, VariantId};
use proptest::prelude::*;

const EVALUATED_AT: &str = "2026-11-29T12:00:00Z";
const FRESH: &str = "2026-11-20";

/// The documented source §3.1 weight fact from story 2.2: battery in, lens out, 493 g.
const SONY_WEIGHT: &str = r#"{
  "subject_id": "sony-a6700",
  "predicate": "weight",
  "value": 493,
  "unit": "g",
  "qualifiers": {"includes_battery": true, "includes_lens": false},
  "source_id": "sony-official-specs",
  "source_excerpt": "Weight (including battery and memory card): 493 g",
  "observed_at": "2026-11-28"
}"#;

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

/// The documented body weight scope: battery included, lens excluded.
fn weight_scope() -> Qualifiers {
    Qualifiers {
        includes_battery: Some(true),
        includes_lens: Some(false),
        measurement_standard: None,
    }
}

fn standard(name: &str) -> Qualifiers {
    Qualifiers {
        measurement_standard: Some(name.into()),
        ..Qualifiers::default()
    }
}

fn fact(
    subject: &str,
    predicate: Predicate,
    value: f64,
    unit: Unit,
    qualifiers: Qualifiers,
    observed: &str,
) -> Claim {
    Claim {
        subject_id: VariantId::new(subject).unwrap(),
        predicate,
        value: Scalar::Number(value),
        unit,
        qualifiers,
        validity: ValidityInterval {
            from: at(observed),
            to: None,
        },
    }
}

fn assertion(claim: &Claim, state: EvidenceState, last_accepted: Option<&Claim>) -> PoolAssertion {
    PoolAssertion {
        assertion: Assertion {
            subject_id: claim.subject_id.clone(),
            predicate: claim.predicate,
            qualifiers: claim.qualifiers.clone(),
            claim_id: claim.identity(),
            state,
        },
        last_accepted: last_accepted.map(Claim::identity),
    }
}

/// All four scored criteria for one camera, observed fresh before the evaluation time.
fn camera_claims(
    subject: &str,
    weight_g: f64,
    ibis: f64,
    megapixels: f64,
    fps_4k: f64,
) -> [Claim; 4] {
    [
        fact(
            subject,
            Predicate::Weight,
            weight_g,
            Unit::Gram,
            weight_scope(),
            FRESH,
        ),
        fact(
            subject,
            Predicate::IbisStops,
            ibis,
            Unit::Stop,
            Qualifiers::default(),
            FRESH,
        ),
        fact(
            subject,
            Predicate::SensorMegapixels,
            megapixels,
            Unit::Megapixel,
            Qualifiers::default(),
            FRESH,
        ),
        fact(
            subject,
            Predicate::MaxVideoFps4k,
            fps_4k,
            Unit::Fps,
            Qualifiers::default(),
            FRESH,
        ),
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

/// A claim store plus the policy-selected assertions ranking reads.
#[derive(Clone, Default)]
struct Pool {
    claims: Vec<Claim>,
    assertions: Vec<PoolAssertion>,
    offers: Vec<OfferPrice>,
    scopes: Vec<(Predicate, Qualifiers)>,
}

impl Pool {
    fn observe(&mut self, claim: Claim) -> ClaimIdentity {
        let identity = claim.identity();
        self.claims.push(claim);
        identity
    }

    fn select(&mut self, claim: Claim) -> &mut Self {
        let entry = assertion(&claim, EvidenceState::Corroborated, None);
        self.claims.push(claim);
        self.assertions.push(entry);
        self
    }

    fn select_state(
        &mut self,
        claim: Claim,
        state: EvidenceState,
        last_accepted: Option<&Claim>,
    ) -> &mut Self {
        let entry = assertion(&claim, state, last_accepted);
        self.claims.push(claim);
        self.assertions.push(entry);
        self
    }

    fn camera_without(
        &mut self,
        subject: &str,
        weight_g: f64,
        ibis: f64,
        megapixels: f64,
        fps_4k: f64,
        skip: &[Predicate],
    ) -> &mut Self {
        for claim in camera_claims(subject, weight_g, ibis, megapixels, fps_4k) {
            if !skip.contains(&claim.predicate) {
                self.select(claim);
            }
        }
        self
    }

    fn camera(
        &mut self,
        subject: &str,
        weight_g: f64,
        ibis: f64,
        megapixels: f64,
        fps_4k: f64,
    ) -> &mut Self {
        self.camera_without(subject, weight_g, ibis, megapixels, fps_4k, &[])
    }

    fn offer(
        &mut self,
        subject: &str,
        price: f64,
        currency: Currency,
        condition: OfferCondition,
        observed: &str,
        retailer: &str,
    ) -> &mut Self {
        self.offers.push(offer(
            subject, price, currency, condition, observed, retailer,
        ));
        self
    }

    fn input(&self, constraints: Constraints, max_weight_g: Option<u32>) -> RankingRequest {
        let mut request = RankingRequest::new(
            constraints,
            max_weight_g,
            42,
            at(EVALUATED_AT),
            self.claims.clone(),
            self.assertions.clone(),
            self.offers.clone(),
        );
        for (predicate, qualifiers) in &self.scopes {
            request = request.with_scope(*predicate, qualifiers.clone());
        }
        request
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
fn selected_assertion_wins_over_a_newer_observation() {
    // The policy selected the older 450 g observation (for example after a compensation);
    // a newer 500 g observation is stored but not selected.
    let mut pool = Pool::default();
    let [selected_weight, ibis, megapixels, fps] =
        camera_claims("compensated-cam", 450.0, 5.0, 26.0, 60.0);
    pool.observe(fact(
        "compensated-cam",
        Predicate::Weight,
        500.0,
        Unit::Gram,
        weight_scope(),
        "2026-11-28T10:00:00Z",
    ));
    pool.select(selected_weight);
    for claim in [ibis, megapixels, fps] {
        pool.select(claim);
    }

    let outcome = rank(&pool.input(constraints(None, None, None), Some(480)));
    assert_eq!(ids(&outcome), vec!["compensated-cam"]);
    assert_eq!(
        score_of(
            candidate(&outcome, "compensated-cam"),
            Criterion::Portability
        )
        .normalized,
        Some(8_334)
    );

    // The control selects the newer observation, and only then is it over the limit.
    let mut newer = Pool::default();
    let [older, ibis, megapixels, fps] = camera_claims("compensated-cam", 450.0, 5.0, 26.0, 60.0);
    newer.observe(older);
    let selected = fact(
        "compensated-cam",
        Predicate::Weight,
        500.0,
        Unit::Gram,
        weight_scope(),
        "2026-11-28T10:00:00Z",
    );
    newer.select(selected);
    for claim in [ibis, megapixels, fps] {
        newer.select(claim);
    }
    let control = rank(&newer.input(constraints(None, None, None), Some(480)));
    assert_eq!(
        exclusion(&control, "compensated-cam"),
        ExclusionReason::OverWeightLimit
    );
}

#[test]
fn the_documented_scoped_weight_fact_is_ranked_and_incompatible_scopes_are_not_merged() {
    let documented = Fact::parse(SONY_WEIGHT)
        .expect("the documented weight fact parses")
        .into_claim()
        .expect("the documented weight fact becomes a claim");
    assert_eq!(documented.qualifiers, weight_scope());

    let mut pool = Pool::default();
    pool.select(documented);
    let [_, ibis, megapixels, fps] = camera_claims("sony-a6700", 493.0, 5.0, 26.0, 60.0);
    for claim in [ibis, megapixels, fps] {
        pool.select(claim);
    }

    // The same 493 g measured without the battery, and with the lens, are different scopes.
    pool.camera_without(
        "sony-body-only",
        493.0,
        5.0,
        26.0,
        60.0,
        &[Predicate::Weight],
    );
    pool.select(fact(
        "sony-body-only",
        Predicate::Weight,
        493.0,
        Unit::Gram,
        Qualifiers {
            includes_battery: Some(false),
            includes_lens: Some(false),
            measurement_standard: None,
        },
        FRESH,
    ));
    pool.camera_without("sony-kit", 493.0, 5.0, 26.0, 60.0, &[Predicate::Weight]);
    pool.select(fact(
        "sony-kit",
        Predicate::Weight,
        493.0,
        Unit::Gram,
        Qualifiers {
            includes_battery: Some(true),
            includes_lens: Some(true),
            measurement_standard: None,
        },
        FRESH,
    ));

    let outcome = rank(&pool.input(constraints(None, None, None), Some(500)));
    assert_eq!(ids(&outcome), vec!["sony-a6700"]);
    assert_eq!(
        score_of(candidate(&outcome, "sony-a6700"), Criterion::Portability).normalized,
        Some(7_856)
    );
    for incompatible in ["sony-body-only", "sony-kit"] {
        assert_eq!(
            exclusion(&outcome, incompatible),
            ExclusionReason::WeightUnknown,
            "{incompatible} must not borrow the documented scope"
        );
    }

    // A scope that is not allowed for the predicate is unknown, never a silent fallback,
    // even when a claim in that invalid scope exists.
    pool.select(fact(
        "sony-a6700",
        Predicate::Weight,
        493.0,
        Unit::Gram,
        standard("CIPA"),
        FRESH,
    ));
    pool.scopes.push((Predicate::Weight, standard("CIPA")));
    let invalid = rank(&pool.input(constraints(None, None, None), Some(500)));
    for subject in ["sony-a6700", "sony-body-only", "sony-kit"] {
        assert_eq!(
            exclusion(&invalid, subject),
            ExclusionReason::WeightUnknown,
            "{subject} must not fall back to a convenient weight scope"
        );
    }
}

#[test]
fn a_declared_measurement_standard_is_compared_and_other_standards_are_not_merged() {
    let mut pool = Pool::default();
    for (subject, ibis, measured_by) in [
        ("cipa-cam", 8.0, "CIPA"),
        ("other-cam", 4.0, "manufacturer"),
    ] {
        pool.camera_without(subject, 600.0, ibis, 26.0, 60.0, &[Predicate::IbisStops]);
        pool.select(fact(
            subject,
            Predicate::IbisStops,
            ibis,
            Unit::Stop,
            standard(measured_by),
            FRESH,
        ));
    }

    // Without a declared standard, standard-qualified measurements are a different scope.
    let default = rank(&pool.input(constraints(None, None, None), None));
    assert!(!score_of(candidate(&default, "cipa-cam"), Criterion::LowLight).known);
    assert_eq!(candidate(&default, "cipa-cam").coverage_percent, 75);

    pool.scopes.push((Predicate::IbisStops, standard("CIPA")));
    let cipa = rank(&pool.input(constraints(None, None, None), None));
    let measured = score_of(candidate(&cipa, "cipa-cam"), Criterion::LowLight);
    assert!(measured.known);
    assert_eq!(measured.normalized, Some(10_000));
    // A different standard is not merged into the CIPA comparison.
    assert!(!score_of(candidate(&cipa, "other-cam"), Criterion::LowLight).known);
    assert_eq!(candidate(&cipa, "other-cam").coverage_percent, 75);
    // The outcome records the effective scope it compared on.
    let recorded = serde_json::to_value(&cipa).expect("the outcome serializes");
    assert_eq!(
        recorded["scopes"]["ibis_stops"]["measurement_standard"], "CIPA",
        "the applied comparison scopes are recorded"
    );
}

#[test]
fn future_claims_and_offers_are_excluded_at_the_evaluation_time() {
    let mut pool = Pool::default();
    for (subject, observed) in [
        ("before-cam", "2026-11-29T11:00:00Z"),
        ("at-cam", EVALUATED_AT),
        ("after-cam", "2026-11-29T12:00:00.001Z"),
    ] {
        pool.camera_without(subject, 450.0, 5.0, 26.0, 60.0, &[Predicate::Weight]);
        pool.select(fact(
            subject,
            Predicate::Weight,
            450.0,
            Unit::Gram,
            weight_scope(),
            observed,
        ));
    }
    let claims = rank(&pool.input(constraints(None, None, None), Some(500)));
    let mut evaluated = ids(&claims);
    evaluated.sort_unstable();
    assert_eq!(evaluated, vec!["at-cam", "before-cam"]);
    assert_eq!(
        exclusion(&claims, "after-cam"),
        ExclusionReason::WeightUnknown
    );

    let mut priced = Pool::default();
    for (subject, observed) in [
        ("offer-before", "2026-11-29T11:00:00Z"),
        ("offer-at", EVALUATED_AT),
        ("offer-after", "2026-11-29T12:00:00.001Z"),
    ] {
        priced.camera(subject, 600.0, 5.0, 26.0, 60.0);
        priced.offer(
            subject,
            900.0,
            Currency::Usd,
            OfferCondition::New,
            observed,
            "shop",
        );
    }
    let offers = rank(&priced.input(constraints(Some(100_000), None, None), None));
    let mut eligible = ids(&offers);
    eligible.sort_unstable();
    assert_eq!(eligible, vec!["offer-at", "offer-before"]);
    assert_eq!(
        exclusion(&offers, "offer-after"),
        ExclusionReason::PriceUnknown
    );
}

#[test]
fn max_weight_limit_excludes_a_heavier_camera_with_its_reason() {
    // 450 g and exactly 500 g fit the limit; 550 g does not.
    let mut pool = Pool::default();
    pool.camera("light-cam", 450.0, 5.0, 26.0, 60.0);
    pool.camera("limit-cam", 500.0, 5.0, 26.0, 60.0);
    pool.camera("heavy-cam", 550.0, 5.0, 26.0, 60.0);

    let outcome = rank(&pool.input(constraints(None, None, None), Some(500)));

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

    let mut pool = Pool::default();
    pool.camera("cents-cam", 600.0, 5.0, 26.0, 60.0);
    pool.camera("round-cam", 600.0, 5.0, 26.0, 60.0);
    pool.offers.push(priced);
    pool.offer(
        "round-cam",
        1_000.00,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-29T11:00:00Z",
        "bh",
    );

    // A $999.99 ceiling admits $999.99 and refuses $1,000.00.
    let outcome = rank(&pool.input(constraints(Some(99_999), None, None), None));

    assert_eq!(ids(&outcome), vec!["cents-cam"]);
    assert_eq!(
        exclusion(&outcome, "round-cam"),
        ExclusionReason::OverBudget
    );
}

#[test]
fn only_a_fresh_new_usd_offer_prices_a_candidate() {
    let mut pool = Pool::default();
    for subject in ["good-cam", "used-cam", "eur-cam", "no-offer-cam"] {
        pool.camera(subject, 600.0, 5.0, 26.0, 60.0);
    }
    // A cheaper euro offer never prices a USD guide, even beside a valid USD offer.
    pool.offer(
        "good-cam",
        700.0,
        Currency::Eur,
        OfferCondition::New,
        "2026-11-29T11:00:00Z",
        "eu-camera",
    );
    pool.offer(
        "good-cam",
        950.0,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-29T11:00:00Z",
        "adorama",
    );
    pool.offer(
        "used-cam",
        800.0,
        Currency::Usd,
        OfferCondition::Used,
        "2026-11-29T11:00:00Z",
        "adorama",
    );
    pool.offer(
        "eur-cam",
        800.0,
        Currency::Eur,
        OfferCondition::New,
        "2026-11-29T11:00:00Z",
        "eu-camera",
    );

    let outcome = rank(&pool.input(constraints(Some(100_000), None, None), None));

    assert_eq!(ids(&outcome), vec!["good-cam"]);
    for subject in ["used-cam", "eur-cam", "no-offer-cam"] {
        assert_eq!(exclusion(&outcome, subject), ExclusionReason::PriceUnknown);
        assert_eq!(exclusion(&outcome, subject).as_str(), "price unknown");
    }
}

#[test]
fn offer_freshness_boundary_includes_exactly_48_hours_and_excludes_one_millisecond_more() {
    let mut pool = Pool::default();
    pool.camera("fresh-cam", 600.0, 5.0, 26.0, 60.0);
    pool.camera("stale-cam", 600.0, 5.0, 26.0, 60.0);
    // Exactly 48 h before the evaluation time is still fresh.
    pool.offer(
        "fresh-cam",
        900.0,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-27T12:00:00Z",
        "adorama",
    );
    // One millisecond past the horizon is not.
    pool.offer(
        "stale-cam",
        900.0,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-27T11:59:59.999Z",
        "adorama",
    );

    let outcome = rank(&pool.input(constraints(Some(100_000), None, None), None));

    assert_eq!(ids(&outcome), vec!["fresh-cam"]);
    assert_eq!(
        exclusion(&outcome, "stale-cam"),
        ExclusionReason::PriceUnknown
    );
}

#[test]
fn priority_changes_the_top_pick_on_the_same_pool() {
    let mut pool = Pool::default();
    pool.camera("alpha-video", 600.0, 5.0, 26.0, 120.0);
    pool.camera("beta-photo", 700.0, 7.0, 45.0, 30.0);

    let video = rank(&pool.input(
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

    let photos = rank(&pool.input(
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
    let mut forward = Pool::default();
    forward.camera("acme-two", 600.0, 5.0, 26.0, 60.0);
    forward.camera("acme-one", 600.0, 5.0, 26.0, 60.0);

    let ordered = rank(&forward.input(constraints(None, None, None), None));
    assert_eq!(
        candidate(&ordered, "acme-one").score,
        candidate(&ordered, "acme-two").score
    );
    assert_eq!(ids(&ordered), vec!["acme-one", "acme-two"]);
    assert_eq!(
        ordered.best.as_ref().unwrap().subject_id.as_str(),
        "acme-one"
    );

    // Reversing the input order cannot change the tie-break.
    let mut reversed = Pool::default();
    reversed.camera("acme-one", 600.0, 5.0, 26.0, 60.0);
    reversed.camera("acme-two", 600.0, 5.0, 26.0, 60.0);
    let again = rank(&reversed.input(constraints(None, None, None), None));
    assert_eq!(again, ordered);
}

#[test]
fn a_disputed_fact_ranks_on_its_last_accepted_value() {
    let mut pool = Pool::default();
    let [accepted_weight, ibis, megapixels, fps] =
        camera_claims("disputed-cam", 450.0, 5.0, 26.0, 60.0);
    pool.observe(accepted_weight.clone());
    let disputed = fact(
        "disputed-cam",
        Predicate::Weight,
        600.0,
        Unit::Gram,
        weight_scope(),
        "2026-11-28T09:00:00Z",
    );
    pool.select_state(
        disputed.clone(),
        EvidenceState::Disputed,
        Some(&accepted_weight),
    );
    for claim in [ibis, megapixels, fps] {
        pool.select(claim);
    }

    // 450 g (the last accepted value) fits the 500 g limit; the disputed 600 g would not.
    let outcome = rank(&pool.input(constraints(None, None, None), Some(500)));
    assert_eq!(ids(&outcome), vec!["disputed-cam"]);
    assert!(outcome.excluded.is_empty());
    assert_eq!(
        score_of(candidate(&outcome, "disputed-cam"), Criterion::Portability).normalized,
        Some(8_334)
    );

    let mut accepted_only = Pool::default();
    accepted_only.camera("disputed-cam", 450.0, 5.0, 26.0, 60.0);
    let control = rank(&accepted_only.input(constraints(None, None, None), Some(500)));
    assert_eq!(
        candidate(&outcome, "disputed-cam").score,
        candidate(&control, "disputed-cam").score
    );

    // With no accepted value to fall back on, a disputed weight cannot pass a hard limit.
    let mut unaccepted = Pool::default();
    let [_, ibis, megapixels, fps] = camera_claims("disputed-cam", 450.0, 5.0, 26.0, 60.0);
    unaccepted.select_state(disputed.clone(), EvidenceState::Disputed, None);
    for claim in [ibis, megapixels, fps] {
        unaccepted.select(claim);
    }
    let unknown = rank(&unaccepted.input(constraints(None, None, None), Some(500)));
    assert_eq!(
        exclusion(&unknown, "disputed-cam"),
        ExclusionReason::WeightUnknown
    );
}

#[test]
fn output_records_versions_weights_scopes_cutoff_coverage_and_best_among_evaluated() {
    let mut pool = Pool::default();
    pool.camera("alpha-video", 600.0, 5.0, 26.0, 120.0);
    pool.camera("beta-photo", 700.0, 7.0, 45.0, 30.0);
    pool.camera("heavy-cam", 800.0, 7.0, 45.0, 120.0);

    let outcome = rank(&pool.input(constraints(None, None, None), Some(700)));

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
    // The applied scopes are recorded, including the documented weight scope.
    let recorded = serde_json::to_value(&outcome).expect("the outcome serializes");
    assert_eq!(
        recorded["scopes"]["weight"],
        serde_json::json!({"includes_battery": true, "includes_lens": false}),
        "the documented weight scope is recorded"
    );
    assert_eq!(
        recorded["scopes"]["sensor_megapixels"],
        serde_json::json!({}),
        "an unqualified predicate records an empty scope"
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
    let mut photos_pool = Pool::default();
    photos_pool.camera("alpha-video", 600.0, 5.0, 26.0, 120.0);
    let photos = rank(&photos_pool.input(constraints(None, Some(PrimaryUse::Photos), None), None));
    let image_weight = photos
        .weights
        .iter()
        .find(|weight| weight.criterion == Criterion::ImageQuality)
        .unwrap()
        .weight_percent;
    assert_eq!(image_weight, 40);

    // An empty pool has no best pick.
    let empty = rank(&Pool::default().input(constraints(None, None, None), None));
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

    let mut pool = Pool::default();
    pool.camera("alpha-video", 600.0, 5.0, 26.0, 120.0);
    pool.camera("beta-photo", 700.0, 7.0, 45.0, 30.0);
    let balanced = rank(&pool.input(constraints(None, None, None), None));
    let video = rank(&pool.input(constraints(None, None, Some(Priority::VideoQuality)), None));
    let again = rank(&pool.input(constraints(None, None, Some(Priority::VideoQuality)), None));

    // A preference change re-ranks the same evidence deterministically.
    assert_eq!(video, again);
    assert_ne!(balanced.weights, video.weights);
    assert_ne!(balanced.best, video.best);
}

#[test]
fn unknown_hard_attributes_exclude_and_missing_soft_values_never_improve_scores() {
    // A weight limit is a hard attribute: no selected weight means no eligible candidate.
    let mut pool = Pool::default();
    pool.camera("known-cam", 450.0, 5.0, 26.0, 60.0);
    pool.camera_without(
        "unknown-weight-cam",
        450.0,
        5.0,
        26.0,
        60.0,
        &[Predicate::Weight],
    );
    let limited = rank(&pool.input(constraints(None, None, None), Some(500)));
    assert_eq!(ids(&limited), vec!["known-cam"]);
    assert_eq!(
        exclusion(&limited, "unknown-weight-cam"),
        ExclusionReason::WeightUnknown
    );

    // Missing a soft value scores exactly like the worst measured value, never better.
    let mut soft = Pool::default();
    soft.camera_without(
        "missing-video",
        600.0,
        5.0,
        26.0,
        60.0,
        &[Predicate::MaxVideoFps4k],
    );
    soft.camera("weak-video", 600.0, 5.0, 26.0, 24.0);
    soft.camera("strong-video", 600.0, 5.0, 26.0, 120.0);
    let scored = rank(&soft.input(constraints(None, None, None), None));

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
    let mut at_threshold = Pool::default();
    at_threshold.camera_without(
        "three-known",
        300.0,
        8.0,
        12.0,
        24.0,
        &[Predicate::MaxVideoFps4k],
    );
    at_threshold.camera("all-worst", 1_200.0, 0.0, 12.0, 24.0);
    let exact = rank(&at_threshold.input(constraints(None, None, None), None));
    let best = exact.best.as_ref().unwrap();
    assert_eq!(best.subject_id.as_str(), "three-known");
    assert_eq!(best.coverage_percent, 75);
    assert_eq!(best.label, BestLabel::TopPick);

    // One criterion fewer (50%) is below the threshold: still the best available, but qualified.
    let mut below = Pool::default();
    below.camera_without(
        "two-known",
        300.0,
        8.0,
        12.0,
        24.0,
        &[Predicate::MaxVideoFps4k, Predicate::SensorMegapixels],
    );
    below.camera("all-worst", 1_200.0, 0.0, 12.0, 24.0);
    let incomplete = rank(&below.input(constraints(None, None, None), None));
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
    let mut priority_pool = Pool::default();
    priority_pool.camera_without(
        "no-video",
        300.0,
        8.0,
        50.0,
        24.0,
        &[Predicate::MaxVideoFps4k],
    );
    priority_pool.camera("all-worst", 1_200.0, 0.0, 12.0, 24.0);
    let low =
        rank(&priority_pool.input(constraints(None, None, Some(Priority::VideoQuality)), None));
    assert_eq!(low.best.as_ref().unwrap().coverage_percent, 45);
    assert_eq!(low.best.as_ref().unwrap().label, BestLabel::IncompleteData);

    let mut high_pool = Pool::default();
    high_pool.camera_without(
        "no-image",
        300.0,
        8.0,
        12.0,
        120.0,
        &[Predicate::SensorMegapixels],
    );
    high_pool.camera("all-worst", 1_200.0, 0.0, 12.0, 24.0);
    let high = rank(&high_pool.input(constraints(None, None, Some(Priority::VideoQuality)), None));
    assert_eq!(high.best.as_ref().unwrap().coverage_percent, 85);
    assert_eq!(high.best.as_ref().unwrap().label, BestLabel::TopPick);
}

#[test]
fn stale_measured_claims_are_unknown_at_the_predicate_horizon() {
    // The measured horizon is six 30-day months: exactly 180 days old is still current.
    let mut pool = Pool::default();
    for (subject, observed) in [
        ("fresh-measure", "2026-06-02T12:00:00Z"),
        ("stale-measure", "2026-06-02T11:59:59.999Z"),
    ] {
        pool.camera_without(subject, 600.0, 5.0, 26.0, 60.0, &[Predicate::IbisStops]);
        pool.select(fact(
            subject,
            Predicate::IbisStops,
            4.0,
            Unit::Stop,
            Qualifiers::default(),
            observed,
        ));
    }

    let outcome = rank(&pool.input(constraints(None, None, Some(Priority::LowLight)), None));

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

    let mut plain_pool = Pool::default();
    plain_pool.camera("same-cam", 600.0, 5.0, 26.0, 60.0);
    plain_pool.offers.push(priced_plain);
    let mut tracked_pool = Pool::default();
    tracked_pool.camera("same-cam", 600.0, 5.0, 26.0, 60.0);
    tracked_pool.offers.push(priced_tracked);

    let plain_input = plain_pool.input(constraints(Some(100_000), None, None), None);
    let tracked_input = tracked_pool.input(constraints(Some(100_000), None, None), None);
    let serialized_input = serde_json::to_string(&plain_input).unwrap();
    for absent in ["url", "retailer", "commission", "affiliate", "payment"] {
        assert!(
            !serialized_input.contains(absent),
            "ranking input leaked `{absent}`"
        );
    }
    assert_eq!(rank(&plain_input), rank(&tracked_input));
}

fn pool_for(values: &[(u16, u8, u16, u8)]) -> Pool {
    let mut pool = Pool::default();
    for (index, (grams, ibis_tenths, megapixel_tenths, fps)) in values.iter().enumerate() {
        pool.camera(
            &format!("cam-{index}"),
            f64::from(*grams),
            f64::from(*ibis_tenths) / 10.0,
            f64::from(*megapixel_tenths) / 10.0,
            f64::from(*fps),
        );
        pool.offer(
            &format!("cam-{index}"),
            900.0,
            Currency::Usd,
            OfferCondition::New,
            "2026-11-29T10:00:00Z",
            "shop",
        );
    }
    pool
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
        let pool = pool_for(&values);
        let base = rank(&pool.input(constraints(None, None, None), None));
        let reordered_pool = Pool {
            claims: shuffled(&pool.claims, &key),
            assertions: shuffled(&pool.assertions, &key),
            offers: shuffled(&pool.offers, &key),
            scopes: pool.scopes.clone(),
        };
        let reordered = rank(&reordered_pool.input(constraints(None, None, None), None));
        assert_ranked_order(&base);
        prop_assert_eq!(reordered, base);
    }

    #[test]
    fn an_unrelated_candidate_does_not_change_scores_or_tie_breaks(
        values in prop::collection::vec((200u16..1400, 0u8..=80, 100u16..=600, 20u8..=130), 1..6),
        extra in (200u16..1400, 0u8..=80, 100u16..=600, 20u8..=130),
    ) {
        let pool = pool_for(&values);
        let base = rank(&pool.input(constraints(None, None, None), None));

        let mut extended = values;
        extended.push(extra);
        let more = rank(&pool_for(&extended).input(constraints(None, None, None), None));

        let base_ids: Vec<&str> = ids(&base);
        for original in &base.candidates {
            let same = candidate(&more, original.subject_id.as_str());
            prop_assert_eq!(same.score, original.score);
            prop_assert_eq!(same.coverage_percent, original.coverage_percent);
            prop_assert_eq!(&same.criteria, &original.criteria);
        }
        let kept: Vec<&str> = more
            .candidates
            .iter()
            .map(|candidate| candidate.subject_id.as_str())
            .filter(|subject| base_ids.contains(subject))
            .collect();
        prop_assert_eq!(kept, base_ids);
        assert_ranked_order(&more);
    }
}
