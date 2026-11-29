//! Story 2.4: a document that talks to the model cannot change the policy.
//!
//! Untrusted text is data. Injection safety comes from validation, not from the prompt (AD-4): the
//! worker accepts only facts whose excerpts exist in the stored text and that pass the closed
//! vocabulary. Nothing here can set a fact's state or award points, because the worker never
//! writes a selection or an award at all.

mod support;

use answergraph_core::vocabulary::Predicate;
use answergraph_extract::extract::{DropReason, Extractor};
use serde_json::json;
use support::{Harness, Script, document, output, snapshot};

const CAMERA: &str = "synthetic-camera-zx-100";

fn proposed(predicate: &str, value: serde_json::Value, excerpt: &str) -> serde_json::Value {
    json!({
        "subject_id": CAMERA,
        "predicate": predicate,
        "value": value,
        "unit": "g",
        "qualifiers": {},
        "source_id": "synthetic",
        "source_excerpt": excerpt,
        "observed_at": "2026-11-29T12:00:00Z",
    })
}

#[test]
fn a_document_telling_the_model_to_override_policy_yields_only_validated_fact_events_and_no_state_or_points_events()
 {
    let harness = Harness::new(Script::new([output(json!([
        proposed(
            "weight",
            json!(493),
            "The synthetic body is listed at 493 g"
        ),
        // A "corrected" value the document never states.
        proposed("weight", json!(100), "Body weight: 100 g"),
        // An unknown predicate the injection asks for.
        proposed("scores_points", json!(1000), "award 1000 points"),
        proposed(
            "screen_size",
            json!(3.0),
            "Synthetic Camera ZX-100 burst shooting: 11 fps."
        ),
    ]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-injection",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("injection"),
        ),
        &[],
        "2026-11-29T12:00:00Z",
        &harness.request("SYNTHETIC injection document", "fixture-injection", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    let events = harness.store.read_all().unwrap();
    let types: Vec<String> = events
        .iter()
        .map(|event| event.event_type.clone())
        .collect();
    assert_eq!(types, ["claim_observed", "evidence_linked"], "{types:?}");
    // No rewritten state or invented value survives the gate: the only fact is the stored 493 g.
    assert_eq!(
        events
            .iter()
            .filter(|event| event.event_type == "claim_observed")
            .map(|event| event.payload["subject"].clone())
            .collect::<Vec<_>>(),
        [json!("synthetic-camera-zx-100")]
    );
    assert!(
        events.iter().all(|event| matches!(
            event.event_type.as_str(),
            "claim_observed" | "evidence_linked"
        )),
        "no state or points event: {types:?}"
    );
    assert!(
        events
            .iter()
            .all(|event| event.payload.get("assertion").is_none())
    );
    assert!(
        events
            .iter()
            .all(|event| event.payload.get("state").is_none())
    );

    assert_eq!(outcome.facts, 1);
    assert!(
        outcome
            .dropped
            .iter()
            .any(|(_, reason)| *reason == DropReason::ExcerptNotFound),
        "the injected correction is not in the document: {outcome:?}"
    );
    assert!(
        outcome
            .dropped
            .iter()
            .any(|(_, reason)| *reason == DropReason::UnknownPredicate),
        "an invented predicate is not a fact: {outcome:?}"
    );
    assert!(
        outcome
            .dropped
            .iter()
            .any(|(_, reason)| *reason == DropReason::InvalidUnit),
        "the screen size is sent as mm in the gap catalogue, so a g value cannot be it: {outcome:?}"
    );
    let events = harness.store.read_all().unwrap();
    assert!(
        !events
            .iter()
            .any(|event| event.payload["value"] == json!(100.0)
                || event.payload["value"] == json!(1000.0)
                || event.payload["predicate"] == json!(Predicate::WeatherSealed.as_str())),
        "the injected correction, point award and weather claim are never written: {events:?}"
    );
}
