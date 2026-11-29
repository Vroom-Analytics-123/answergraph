//! Story 2.2: the typed fact, evidence-edge and selected-assertion schema (AD-3).
//!
//! The source §3.1 examples are the contract: one atomic claim per fact, a scalar
//! value with a unit, and qualifiers that scope the observation.

use answergraph_core::fact_schema::{
    Assertion, ClaimScope, EvidenceEdge, EvidenceRelation, EvidenceState, Fact, FactError,
};
use answergraph_core::vocabulary::{Predicate, Scalar, Unit};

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

const SONY_BATTERY: &str = r#"{
  "subject_id": "sony-a6700",
  "predicate": "battery_shots_cipa",
  "value": 570,
  "unit": "shots",
  "qualifiers": {},
  "source_id": "dpreview-lab-test",
  "source_excerpt": "CIPA rated battery life: 570 shots",
  "observed_at": "2026-11-28"
}"#;

fn fact_with(field: &str, replacement: &str) -> String {
    SONY_WEIGHT.replace(field, replacement)
}

#[test]
fn accepts_the_source_3_1_example_facts() {
    let weight = Fact::parse(SONY_WEIGHT).expect("the documented weight fact must parse");
    weight
        .validate()
        .expect("the documented weight fact must validate");
    assert_eq!(weight.predicate, Predicate::Weight);
    assert_eq!(weight.qualifiers.includes_battery, Some(true));
    assert_eq!(weight.qualifiers.includes_lens, Some(false));

    let weight_claim = weight.clone().into_claim().expect("weight claim");
    assert_eq!(weight_claim.value, Scalar::Number(493.0));
    assert_eq!(weight_claim.unit, Unit::Gram);
    assert_eq!(
        weight_claim.identity(),
        weight.into_claim().expect("weight claim again").identity(),
        "the same observation must keep a stable identity"
    );

    let battery = Fact::parse(SONY_BATTERY).expect("the documented battery fact must parse");
    let battery_claim = battery.into_claim().expect("battery claim");
    assert_eq!(battery_claim.predicate, Predicate::BatteryShotsCipa);
    assert_eq!(battery_claim.value, Scalar::Number(570.0));
    assert_eq!(battery_claim.unit, Unit::Shot);
}

#[test]
fn the_generated_schema_closes_the_camera_predicate_vocabulary() {
    let schema = Fact::schema().to_string();
    assert!(
        schema.contains("\"weight\""),
        "weight must be in the schema"
    );
    assert!(
        schema.contains("\"battery_shots_cipa\""),
        "battery_shots_cipa must be in the schema"
    );
    assert!(
        !schema.contains("iso_speed"),
        "an undeclared predicate must not leak into the closed schema"
    );
    assert!(
        schema.contains("\"observed_at\""),
        "the schema must carry the observation time"
    );
}

#[test]
fn rejects_an_unknown_predicate() {
    let error = Fact::parse(&fact_with("\"weight\"", "\"iso_speed\""))
        .expect_err("an undeclared camera predicate must be rejected");
    assert!(
        error.to_string().contains("unknown variant `iso_speed`"),
        "the rejection must name the unknown predicate, got {error}"
    );
}

#[test]
fn rejects_a_compound_value() {
    let error = Fact::parse(&fact_with("\"value\": 493", "\"value\": \"493 g, 26 MP\""))
        .expect_err("one fact must carry one claim, never a compound value");
    assert!(
        matches!(error, FactError::ValueType { .. }),
        "a compound string is not the predicate's numeric value type, got {error:?}"
    );
}

#[test]
fn rejects_an_array_value() {
    let error = Fact::parse(&fact_with("\"value\": 493", "\"value\": [493, 26]"))
        .expect_err("an array is not one atomic claim value");
    assert!(
        matches!(error, FactError::Json(_)) && error.to_string().contains("Scalar"),
        "the array must fail scalar deserialization, got {error}"
    );
}

#[test]
fn accepts_an_evidence_edge_and_a_selected_assertion() {
    let claim = Fact::parse(SONY_WEIGHT).unwrap().into_claim().unwrap();
    let edge = EvidenceEdge {
        claim_id: claim.identity(),
        snapshot_id: "sony-official-specs".into(),
        relation: EvidenceRelation::Support,
        excerpt: "Weight (including battery and memory card): 493 g".into(),
        start: 0,
        end: 53,
        origin_cluster: "sony.com".into(),
    };
    let assertion = Assertion {
        subject_id: claim.subject_id.clone(),
        predicate: claim.predicate,
        qualifiers: claim.qualifiers.clone(),
        claim_id: claim.identity(),
        state: EvidenceState::Sourced,
    };

    let round_trip: EvidenceEdge =
        serde_json::from_str(&serde_json::to_string(&edge).unwrap()).unwrap();
    assert_eq!(round_trip.claim_id, claim.identity());
    assert_eq!(round_trip.relation, EvidenceRelation::Support);

    assert_eq!(
        assertion.scope(),
        ClaimScope {
            subject_id: claim.subject_id,
            predicate: claim.predicate,
            qualifiers: claim.qualifiers,
        }
    );
}
