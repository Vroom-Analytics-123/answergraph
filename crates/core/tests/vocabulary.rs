//! Story 2.2: the closed camera vocabulary, canonical units and freshness horizons.

use answergraph_core::normalize::{Currency, Money};
use answergraph_core::offers::{Offer, OfferCondition};
use answergraph_core::vocabulary::{
    Entity, FreshnessHorizon, Predicate, Timestamp, Unit, ValueType, VariantId,
};

#[test]
fn offers_expire_on_the_price_horizon_while_weight_uses_the_product_lifetime() {
    let observed = Timestamp::parse("2026-11-28T00:00:00Z").unwrap();
    let within = Timestamp::parse("2026-11-29T00:00:00Z").unwrap();
    let beyond = Timestamp::parse("2026-11-30T01:00:00Z").unwrap();
    let offer = Offer::new(
        "adorama",
        VariantId::new("sony-a6700").unwrap(),
        Money::new(999.99, Currency::Usd).unwrap(),
        OfferCondition::New,
        observed,
        "https://adorama.example/sony-a6700",
    )
    .unwrap();

    assert!(!offer.is_expired(within));
    assert!(offer.is_expired(beyond));
    assert_eq!(Offer::freshness(), FreshnessHorizon::Hours(48));

    assert_eq!(
        Predicate::Weight.freshness(),
        FreshnessHorizon::ProductLifetime
    );
    let ten_years_later = Timestamp::parse("2036-11-28T00:00:00Z").unwrap();
    assert!(!Predicate::Weight.is_expired(observed, ten_years_later));
}

#[test]
fn variant_ids_are_stable_and_never_merge_similar_configurations() {
    let body = Entity::variant_id("Sony", "A6700", Some("US"), Some("body only"));
    let body_again = Entity::variant_id("Sony", "A6700", Some("US"), Some("body only"));
    let kit = Entity::variant_id("Sony", "A6700", Some("US"), Some("kit lens"));
    let eu = Entity::variant_id("Sony", "A6700", Some("EU"), Some("body only"));

    assert_eq!(body, body_again);
    assert_ne!(body, kit);
    assert_ne!(body, eu);
    assert_eq!(body.as_str(), "sony-a6700-us-body-only");
}

#[test]
fn the_camera_vocabulary_declares_canonical_units_and_precision() {
    assert_eq!(Predicate::Weight.canonical_unit(), Unit::Gram);
    assert_eq!(Predicate::Weight.precision(), 0);
    assert_eq!(Predicate::BatteryShotsCipa.canonical_unit(), Unit::Shot);
    assert_eq!(Predicate::SensorMegapixels.precision(), 1);
    assert_eq!(Predicate::ScreenSize.canonical_unit(), Unit::Millimeter);
    assert_eq!(Predicate::LensMount.value_type(), ValueType::Text);
    assert_eq!(Predicate::WeatherSealed.value_type(), ValueType::Bool);
}
