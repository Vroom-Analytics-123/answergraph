//! Story 2.2: canonical units, predicate precision, money normalization and claim identity.
//!
//! The risky contract is physical equivalence: two spellings of the same measurement must
//! produce one identity, while any variant or qualifier difference must keep them apart.

use answergraph_core::fact_schema::{Claim, Fact};
use answergraph_core::normalize::{Currency, Money, NormalizeError, normalize_quantity};
use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Timestamp, Unit, VariantId};
use proptest::prelude::*;

fn weight_fact(
    subject: &str,
    value: f64,
    unit: Unit,
    includes_battery: Option<bool>,
    includes_lens: Option<bool>,
) -> Fact {
    Fact {
        subject_id: VariantId::new(subject).unwrap(),
        predicate: Predicate::Weight,
        value: Scalar::Number(value),
        unit,
        qualifiers: Qualifiers {
            includes_battery,
            includes_lens,
            measurement_standard: None,
        },
        source_id: "test-source".into(),
        source_excerpt: "Weight: 493 g".into(),
        observed_at: Timestamp::parse("2026-11-28").unwrap(),
    }
}

fn weight_claim(
    subject: &str,
    grams: f64,
    includes_battery: Option<bool>,
    includes_lens: Option<bool>,
) -> Claim {
    weight_fact(subject, grams, Unit::Gram, includes_battery, includes_lens)
        .into_claim()
        .unwrap()
}

#[test]
fn converts_imperial_mass_and_length_to_canonical_units() {
    let ounces = normalize_quantity(17.4, Unit::Ounce, Predicate::Weight).unwrap();
    assert_eq!(ounces.value, 493.0);
    assert_eq!(ounces.unit, Unit::Gram);

    let pounds = normalize_quantity(1.09, Unit::Pound, Predicate::Weight).unwrap();
    assert_eq!(pounds.value, 494.0);

    let inches = normalize_quantity(4.8, Unit::Inch, Predicate::ScreenSize).unwrap();
    assert_eq!(inches.value, 122.0);
    assert_eq!(inches.unit, Unit::Millimeter);
}

#[test]
fn conversion_factors_match_independent_literals() {
    // 16 oz = 453.59237 g, 2.20462262 lb = 1 kg, 1 in = 25.4 mm, 1 ft = 304.8 mm.
    assert_eq!(
        normalize_quantity(16.0, Unit::Ounce, Predicate::Weight)
            .unwrap()
            .value,
        454.0
    );
    assert_eq!(
        normalize_quantity(2.204_622_62, Unit::Pound, Predicate::Weight)
            .unwrap()
            .value,
        1_000.0
    );
    assert_eq!(
        normalize_quantity(1.0, Unit::Inch, Predicate::ScreenSize)
            .unwrap()
            .value,
        25.0
    );
    assert_eq!(
        normalize_quantity(1.0, Unit::Foot, Predicate::ScreenSize)
            .unwrap()
            .value,
        305.0
    );
    assert_eq!(
        normalize_quantity(1.0, Unit::Kilogram, Predicate::Weight)
            .unwrap()
            .value,
        1_000.0
    );
    assert_eq!(
        normalize_quantity(1.0, Unit::Meter, Predicate::ScreenSize)
            .unwrap()
            .value,
        1_000.0
    );
}

#[test]
fn rounds_to_the_predicates_declared_precision() {
    assert_eq!(
        normalize_quantity(493.4, Unit::Gram, Predicate::Weight)
            .unwrap()
            .value,
        493.0
    );
    assert_eq!(
        normalize_quantity(26.04, Unit::Megapixel, Predicate::SensorMegapixels)
            .unwrap()
            .value,
        26.0
    );
    assert_eq!(
        normalize_quantity(26.06, Unit::Megapixel, Predicate::SensorMegapixels)
            .unwrap()
            .value,
        26.1
    );
    assert_eq!(
        normalize_quantity(11.04, Unit::Fps, Predicate::ContinuousFps)
            .unwrap()
            .value,
        11.0
    );
    assert_eq!(
        normalize_quantity(11.05, Unit::Fps, Predicate::ContinuousFps)
            .unwrap()
            .value,
        11.1
    );
}

#[test]
fn rejects_non_finite_results_after_conversion_or_rounding() {
    assert!(Money::new(1e308, Currency::Usd).is_err());
    assert!(normalize_quantity(1e308, Unit::Kilogram, Predicate::Weight).is_err());
    assert!(normalize_quantity(f64::MAX, Unit::Ounce, Predicate::Weight).is_err());
}

#[test]
fn rejects_ambiguous_or_malformed_money_grouping() {
    for text in [
        "1.234,56 EUR",
        "1,23 EUR",
        "1,234,56 EUR",
        "12,34.56 USD",
        "1234,567 USD",
        "1.234.56 USD",
        "1,234. USD",
    ] {
        assert!(Money::parse(text).is_err(), "{text} must be rejected");
    }
    assert_eq!(
        Money::parse("$1,299.99").unwrap(),
        Money::new(1299.99, Currency::Usd).unwrap()
    );
    assert_eq!(
        Money::parse("1,234,567.89 USD").unwrap(),
        Money::new(1_234_567.89, Currency::Usd).unwrap()
    );
    assert_eq!(
        Money::parse("1,234 USD").unwrap(),
        Money::new(1234.0, Currency::Usd).unwrap()
    );
}

#[test]
fn rejects_a_unit_from_another_dimension() {
    assert!(matches!(
        normalize_quantity(4.8, Unit::Inch, Predicate::Weight),
        Err(NormalizeError::Unit { .. })
    ));
}

#[test]
fn currency_text_and_numeric_money_normalize_identically() {
    let parsed = Money::parse("$999.99").unwrap();
    let numeric = Money::new(999.99, Currency::Usd).unwrap();
    assert_eq!(parsed, numeric);
    assert_eq!(Money::parse("999.99 USD").unwrap(), numeric);
    assert_eq!(parsed.amount, 999.99);
    assert_eq!(parsed.currency, Currency::Usd);
}

#[test]
fn qualifier_scope_separates_with_and_without_battery_weights() {
    let with_battery = weight_claim("sony-a6700", 493.0, Some(true), Some(false));
    let without_battery = weight_claim("sony-a6700", 449.0, Some(false), Some(false));
    assert_ne!(with_battery.identity(), without_battery.identity());
}

#[test]
fn qualifier_and_variant_scope_never_merge_identical_measurements() {
    let with_battery = weight_claim("sony-a6700", 493.0, Some(true), Some(false));
    let without_battery = weight_claim("sony-a6700", 493.0, Some(false), Some(false));
    let unspecified_battery = weight_claim("sony-a6700", 493.0, None, Some(false));
    let kit = weight_claim("sony-a6700-kit", 493.0, Some(true), Some(false));

    assert_ne!(with_battery.identity(), without_battery.identity());
    assert_ne!(with_battery.identity(), unspecified_battery.identity());
    assert_ne!(without_battery.identity(), unspecified_battery.identity());
    assert_ne!(with_battery.identity(), kit.identity());
}

#[test]
fn equivalent_units_share_an_identity() {
    let grams = weight_claim("sony-a6700", 493.0, Some(true), Some(false));
    let ounces = weight_fact("sony-a6700", 17.4, Unit::Ounce, Some(true), Some(false))
        .into_claim()
        .unwrap();
    assert_eq!(grams.identity(), ounces.identity());
}

proptest! {
    #[test]
    fn mass_conversion_round_trips_within_the_weight_precision(
        grams in 1u32..100_000,
        use_pounds in any::<bool>(),
    ) {
        let unit = if use_pounds { Unit::Pound } else { Unit::Ounce };
        let source = Unit::Gram.convert(grams as f64, unit).unwrap();
        let normalized = normalize_quantity(source, unit, Predicate::Weight).unwrap();
        prop_assert!((normalized.value - grams as f64).abs() <= 0.5 + 1e-9);
        prop_assert_eq!(normalized.unit, Unit::Gram);
    }

    #[test]
    fn length_conversion_round_trips_within_the_dimension_precision(mm in 1u32..20_000) {
        let inches = Unit::Millimeter.convert(mm as f64, Unit::Inch).unwrap();
        let normalized = normalize_quantity(inches, Unit::Inch, Predicate::ScreenSize).unwrap();
        prop_assert!((normalized.value - mm as f64).abs() <= 0.5 + 1e-9);
        prop_assert_eq!(normalized.unit, Unit::Millimeter);
    }

    #[test]
    fn rounding_stays_within_half_the_predicate_precision(ounces in 0.01f64..2_000.0) {
        let exact = Unit::Ounce.convert(ounces, Unit::Gram).unwrap();
        let normalized = normalize_quantity(ounces, Unit::Ounce, Predicate::Weight).unwrap();
        prop_assert!((normalized.value - exact).abs() <= 0.5 + 1e-9);
        prop_assert_eq!(normalized.value.fract(), 0.0);
    }

    #[test]
    fn distinct_variants_values_and_qualifiers_never_share_an_identity(
        subject_a in "[a-z]{2,10}",
        subject_b in "[a-z]{2,10}",
        value_a in 1u32..20_000,
        value_b in 1u32..20_000,
        battery_a in any::<Option<bool>>(),
        battery_b in any::<Option<bool>>(),
        lens_a in any::<Option<bool>>(),
        lens_b in any::<Option<bool>>(),
    ) {
        let a = weight_claim(&subject_a, value_a as f64, battery_a, lens_a);
        let b = weight_claim(&subject_b, value_b as f64, battery_b, lens_b);
        let identical = subject_a == subject_b
            && value_a == value_b
            && battery_a == battery_b
            && lens_a == lens_b;
        if identical {
            prop_assert_eq!(a.identity(), b.identity());
        } else {
            prop_assert_ne!(a.identity(), b.identity());
        }
    }
}
