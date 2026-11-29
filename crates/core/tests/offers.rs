//! Story 2.2: offers are dated retailer records, never global product-price facts.

use answergraph_core::normalize::{Currency, Money};
use answergraph_core::offers::{Offer, OfferCondition};
use answergraph_core::vocabulary::{Timestamp, VariantId};

fn offer(
    retailer: &str,
    price: f64,
    currency: Currency,
    condition: OfferCondition,
    observed_at: &str,
) -> Offer {
    Offer::new(
        retailer,
        VariantId::new("sony-a6700").unwrap(),
        Money::new(price, currency).unwrap(),
        condition,
        Timestamp::parse(observed_at).unwrap(),
        format!("https://{retailer}.example/sony-a6700"),
    )
    .unwrap()
}

#[test]
fn identical_prices_at_different_retailers_times_or_conditions_stay_distinct() {
    let base = offer(
        "adorama",
        999.99,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-28T12:00:00Z",
    );
    let same = offer(
        "adorama",
        999.99,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-28T12:00:00Z",
    );
    let other_retailer = offer(
        "bh",
        999.99,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-28T12:00:00Z",
    );
    let other_time = offer(
        "adorama",
        999.99,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-29T12:00:00Z",
    );
    let other_condition = offer(
        "adorama",
        999.99,
        Currency::Usd,
        OfferCondition::Used,
        "2026-11-28T12:00:00Z",
    );

    assert_eq!(base.identity(), same.identity());
    assert_ne!(base.identity(), other_retailer.identity());
    assert_ne!(base.identity(), other_time.identity());
    assert_ne!(base.identity(), other_condition.identity());
}

#[test]
fn currency_conversion_never_rewrites_original_evidence() {
    let original = offer(
        "eu-camera",
        999.99,
        Currency::Eur,
        OfferCondition::New,
        "2026-11-28T12:00:00Z",
    );
    let identity_before = original.identity();
    let converted = original
        .converted_price(Currency::Usd, 1.1)
        .expect("a finite positive rate converts");

    assert_eq!(original.price, 999.99);
    assert_eq!(original.currency, Currency::Eur);
    assert_eq!(original.identity(), identity_before);
    assert_eq!(converted.amount, 1099.99);
    assert_eq!(converted.currency, Currency::Usd);
    assert_ne!(converted, original.money().unwrap());
}

#[test]
fn rejects_an_offer_without_a_retailer_url_or_valid_price() {
    let subject = VariantId::new("sony-a6700").unwrap();
    let money = Money::new(999.99, Currency::Usd).unwrap();
    let observed = Timestamp::parse("2026-11-28").unwrap();

    assert!(
        Offer::new(
            "",
            subject.clone(),
            money,
            OfferCondition::New,
            observed,
            "https://example.com/listing"
        )
        .is_err()
    );
    assert!(
        Offer::new(
            "bh",
            subject.clone(),
            money,
            OfferCondition::New,
            observed,
            "file:///etc/passwd"
        )
        .is_err()
    );
    assert!(
        Offer::new(
            "bh",
            subject.clone(),
            Money {
                amount: -1.0,
                currency: Currency::Usd
            },
            OfferCondition::New,
            observed,
            "https://example.com/listing"
        )
        .is_err()
    );
    assert!(
        Offer::new(
            "bh",
            subject,
            Money {
                amount: f64::NAN,
                currency: Currency::Usd
            },
            OfferCondition::New,
            observed,
            "https://example.com/listing"
        )
        .is_err()
    );
}

#[test]
fn offer_identity_uses_the_same_canonical_price_as_money() {
    let constructed = offer(
        "bh",
        2.675,
        Currency::Usd,
        OfferCondition::New,
        "2026-11-28T12:00:00Z",
    );
    let mut field_built = constructed.clone();
    field_built.price = 2.675;
    field_built
        .validate()
        .expect("2.675 is finite and non-negative");

    assert_ne!(field_built.price, constructed.price);
    assert_eq!(field_built.money().unwrap(), constructed.money().unwrap());
    assert_eq!(field_built.identity(), constructed.identity());
}
