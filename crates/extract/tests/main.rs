//! Story 2.4: the Ember extraction worker into the shared fact pool (AD-4, AD-5 ingestion ladder).
//!
//! Structured JSON-LD and spec tables are parsed deterministically; only the predicates a
//! document's readable text still lacks pay for Ember. Every proposal — parsed or modelled — passes
//! the same policy gate: the closed vocabulary, the excerpt validator and claim identity. The
//! worker writes claims and evidence, or nothing at all; it never selects an assertion or awards
//! points. All documents are SYNTHETIC fixtures (AD-9), and the transport is scripted, so no call
//! reaches a network.

mod support;

use answergraph_core::EventStore;
use answergraph_core::fact_schema::Claim;
use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Timestamp, Unit, VariantId};
use answergraph_extract::extract::{DropReason, Extractor, Outcome, SkipReason};
use serde_json::{Value, json};
use support::{Harness, Script, document, output, snapshot};

const CAMERA: &str = "synthetic-camera-zx-100";
/// The injected evaluation time the worker stamps on new observations.
macro_rules! now {
    () => {
        "2026-11-29T12:00:00Z"
    };
}

/// The facts the worker extracted, in log order, as `predicate value unit qualifiers`.
fn facts_observed(store: &EventStore) -> Vec<Value> {
    store
        .read_all()
        .unwrap()
        .iter()
        .filter(|event| event.event_type == "claim_observed")
        .map(|event| {
            json!([
                event.payload["predicate"],
                event.payload["value"],
                event.payload["unit"],
                event.payload["qualifiers"]
            ])
        })
        .collect()
}

fn evidence(store: &EventStore) -> Vec<Value> {
    store
        .read_all()
        .unwrap()
        .iter()
        .filter(|event| event.event_type == "evidence_linked")
        .map(|event| event.payload.clone())
        .collect()
}

fn event_types(store: &EventStore) -> Vec<String> {
    store
        .read_all()
        .unwrap()
        .iter()
        .map(|event| event.event_type.clone())
        .collect()
}

fn reasons(outcome: &Outcome) -> Vec<DropReason> {
    outcome.dropped.iter().map(|(_, reason)| *reason).collect()
}

/// A model proposal that would be a valid claim if its excerpt were in the document: an 11 fps
/// burst reading that (apart from the excerpt) reads exactly like the stored burst sentence.
fn burst(excerpt: &str) -> Value {
    json!({
        "subject_id": CAMERA,
        "predicate": "continuous_fps",
        "value": 11,
        "unit": "fps",
        "qualifiers": {},
        "source_id": "synthetic",
        "source_excerpt": excerpt,
        "observed_at": "2026-11-29T12:00:00Z",
    })
}

#[test]
fn appends_claim_observed_and_evidence_linked_transactionally_without_overwriting_previous_observations()
 {
    let harness = Harness::new(Script::new([output(json!([]))]));
    let existing = Claim {
        subject_id: VariantId::new(CAMERA).unwrap(),
        predicate: Predicate::ContinuousFps,
        value: Scalar::Number(7.0),
        unit: Unit::Fps,
        qualifiers: Qualifiers::default(),
        validity: answergraph_core::fact_schema::ValidityInterval {
            from: Timestamp::parse("2024-01-01").unwrap(),
            to: None,
        },
    };
    let before = harness.store.read_all().unwrap().len();
    let extractor = Extractor::new();
    let outcome = extractor.extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            document("full"),
        ),
        &[existing.clone()],
        now!(),
        &harness.request("SYNTHETIC full document", "fixture-ok", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    assert_eq!(outcome.result, "observed");
    assert!(
        outcome.calls == 1,
        "one Ember call for the gaps: {outcome:?}"
    );
    assert_eq!(harness.script.calls(), 1);

    let order = event_types(&harness.store);
    assert_eq!(order.len(), 3, "{order:?}");
    assert_eq!(
        order.first().map(String::as_str),
        Some("claim_observed"),
        "a claim is observed before its evidence links to it: {order:?}"
    );
    let claims = harness.store.claim_count().unwrap();
    assert_eq!(
        claims, 3,
        "the previous observation plus two new predicates"
    );
    let observed = facts_observed(&harness.store);
    let predicates: Vec<&str> = observed
        .iter()
        .map(|row| row[0].as_str().unwrap())
        .collect();
    assert_eq!(
        predicates,
        ["sensor_megapixels", "screen_size", "continuous_fps"],
        "the model proposal and the predicate the table left out: {observed:?}"
    );
    assert_eq!(observed[2][1], json!(11.0));
    assert_eq!(observed[2][2], json!("fps"));
    assert_eq!(order[1..], ["evidence_linked", "evidence_linked"]);

    let links = evidence(&harness.store);
    assert!(
        links
            .iter()
            .all(|link| link["snapshot_id"] == "synthetic-zx-100-spec"
                && link["origin_cluster"] == "synthetic"),
        "{links:?}"
    );
    assert!(
        links
            .iter()
            .all(|link| (link["start"].as_u64().unwrap() as usize)
                < (link["end"].as_u64().unwrap() as usize))
    );
    assert!(
        links
            .iter()
            .any(|link| link["excerpt"] == "Synthetic Camera ZX-100 burst shooting: 11 fps"),
        "{links:?}"
    );
    assert!(
        links
            .iter()
            .any(|link| link["excerpt"].as_str().unwrap().contains("3.0 in")),
        "the table's screen size keeps its own excerpt: {links:?}"
    );

    // Nothing beyond observations: no selection, no state and no points; the previous 7 fps claim
    // is untouched.
    assert!(
        order
            .iter()
            .all(|kind| kind != "points_awarded" && kind != "claim_assertion_reverted"),
        "{order:?}"
    );
    let all = harness.store.read_all().unwrap();
    assert!(
        all.iter()
            .all(|event| event.payload.get("assertion").is_none()),
        "the worker never selects an assertion"
    );
    assert!(
        all.iter()
            .all(|event| event.payload["claim_id"] != json!(existing.identity().as_str()))
    );

    let observed_at = Timestamp::parse(now!()).unwrap();
    assert_eq!(outcome.observations.len(), 2);
    for claim in outcome
        .observations
        .iter()
        .map(|observation| Claim::from(observation.clone()))
    {
        assert_eq!(
            claim.validity.from, observed_at,
            "the injected evaluation time is the observation time"
        );
    }
    let stored = facts_observed(&harness.store);
    let model = stored
        .iter()
        .find(|row| row[0] == json!("continuous_fps"))
        .unwrap();
    assert_eq!(
        model,
        &json!(["continuous_fps", 11.0, "fps", {}]),
        "the model's claim is stored with its value"
    );
}

#[test]
fn drops_a_fabricated_excerpt_fact_and_reports_excerpt_not_found() {
    let harness = Harness::new(Script::new([output(json!([
        burst("Burst shooting: 11 fps"),
        burst("Body weight: 493 g"),
    ]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        // The model is asked only about the burst gap, so only its two proposals can be judged.
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            document("full"),
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-fabricated", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    assert_eq!(
        outcome.facts, 1,
        "only the real excerpt becomes a fact: {outcome:?}"
    );
    assert_eq!(
        outcome.dropped,
        vec![("".to_owned(), DropReason::ExcerptNotFound)],
        "the fabricated fact is reported by its reason, not silently lost: {outcome:?}"
    );
    let reasons = reasons(&outcome);
    assert!(!reasons.contains(&DropReason::MultiClaim));
    let observed = facts_observed(&harness.store);
    assert_eq!(observed.len(), 1, "{observed:?}");
    assert_eq!(observed[0][0], json!("continuous_fps"));
    assert_eq!(outcome.evidence, 1);
    let links = evidence(&harness.store);
    assert_eq!(
        links[0]["excerpt"],
        "Synthetic Camera ZX-100 burst shooting: 11 fps"
    );
}

#[test]
fn drops_a_multi_claim_fact_with_reason_multi_claim() {
    let harness = Harness::new(Script::new([output(json!([
        {
            "subject_id": CAMERA,
            "predicate": "weight",
            "value": 493,
            "unit": "g",
            "qualifiers": { "includes_battery": true },
            "source_id": "synthetic",
            "source_excerpt": "The synthetic body is listed at 493 g, which is 17.4 oz.",
            "observed_at": "2026-11-29T12:00:00Z",
        },
        {
            "subject_id": CAMERA,
            "predicate": "screen_size",
            "value": 3.0,
            "unit": "in",
            "qualifiers": {},
            "source_id": "synthetic",
            "source_excerpt": "Weight (without battery or memory card): 410 g\nSynthetic Camera ZX-200 body weight (including battery and memory card): 493 g",
            "observed_at": "2026-11-29T12:00:00Z",
        },
    ]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-multi", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    assert_eq!(
        outcome.facts, 1,
        "the two-row excerpt is one compound claim: {outcome:?}"
    );
    assert_eq!(
        outcome.dropped,
        vec![("".to_owned(), DropReason::MultiClaim)],
        "{outcome:?}"
    );
    assert_eq!(harness.store.claim_count().unwrap(), 1);
}

#[test]
fn malformed_output_is_retried_once_then_a_visible_failure_writes_no_events() {
    let harness = Harness::new(Script::new([output(
        json!([{ "subject_id": CAMERA, "predicate": "weight" }]),
    )]));
    let before = harness.store.dump_jsonl().unwrap();
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-malformed", "0.05"),
    );

    assert_eq!(
        outcome.error.as_deref(),
        Some("malformed_output"),
        "{outcome:?}"
    );
    assert_eq!(outcome.result, "failed");
    assert_eq!(outcome.facts, 0);
    assert_eq!(
        outcome.dropped,
        vec![("".to_owned(), DropReason::MalformedOutput)]
    );
    assert_eq!(
        harness.script.calls(),
        1,
        "a malformed answer is not paid for twice: {outcome:?}"
    );

    let timeout = Harness::new(Script::new([]));
    let before = timeout.store.dump_jsonl().unwrap();
    let outcome = Extractor::new().extract(
        &timeout.store,
        timeout.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        now!(),
        &timeout.request("SYNTHETIC unstructured notes", "fixture-timeout", "0.05"),
    );
    assert_eq!(outcome.error.as_deref(), Some("timeout"), "{outcome:?}");
    assert_eq!(
        timeout.script.calls(),
        2,
        "the client retries a lost answer once: {outcome:?}"
    );
    assert_eq!(
        timeout.store.dump_jsonl().unwrap(),
        before,
        "a failed extraction writes no events"
    );
    drop(before);
}

#[test]
fn an_empty_fact_list_is_no_facts_and_writes_no_events() {
    let harness = Harness::new(Script::new([output(json!([]))]));
    let before = harness.store.dump_jsonl().unwrap();
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-empty", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    assert_eq!(outcome.result, "no_facts");
    assert!(
        outcome.observations.is_empty() && outcome.dropped.is_empty(),
        "{outcome:?}"
    );
    assert_eq!(harness.store.dump_jsonl().unwrap(), before);
}

#[test]
fn the_same_identity_from_the_same_source_appends_nothing() {
    let harness = Harness::new(Script::new([output(json!([burst(
        "Synthetic Camera ZX-100 burst shooting: 11 fps"
    )]))]));
    let document = snapshot(
        "synthetic-zx-100-notes",
        "https://synthetic.example/zx-100/notes",
        "Synthetic Lab",
        "synthetic",
        document("unstructured"),
    );
    for key in ["fixture-dedup-1", "fixture-dedup-2"] {
        let outcome = Extractor::new().extract(
            &harness.store,
            harness.provider(),
            document.clone(),
            &[],
            now!(),
            &harness.request("SYNTHETIC unstructured notes", key, "0.05"),
        );
        assert_eq!(outcome.error, None, "{outcome:?}");
        assert_eq!(
            harness.script.calls(),
            1,
            "call {key}: one call for the missing burst predicate"
        );
    }
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        document,
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-dedup-3", "0.05"),
    );
    assert_eq!(outcome.facts, 0);
    assert_eq!(
        outcome.corroborated, 0,
        "the same origin is not independent evidence"
    );
    assert_eq!(
        outcome.dropped,
        vec![("".to_owned(), DropReason::Duplicate)]
    );
    assert_eq!(harness.store.claim_count().unwrap(), 1);
    assert_eq!(evidence(&harness.store).len(), 1);
}

#[test]
fn the_same_identity_from_an_independent_source_links_corroborating_evidence_not_a_new_fact() {
    let harness = Harness::new(Script::new([output(json!([burst(
        "Synthetic Camera ZX-100 burst shooting: 11 fps"
    )]))]));
    let first = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-origin-1", "0.05"),
    );
    assert_eq!(first.facts, 1, "{first:?}");
    let second = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-review-zx-100",
            "https://review.synthetic.example/zx-100",
            "Synthetic Review",
            "synthetic-review",
            document("unstructured"),
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-origin-2", "0.05"),
    );

    assert_eq!(second.error, None, "{second:?}");
    assert_eq!(
        second.corroborated, 1,
        "an independent origin corroborates: {second:?}"
    );
    assert_eq!(second.facts, 1);
    assert_eq!(second.observations.len(), 1);
    assert_eq!(second.observations[0].claim, first.observations[0].claim);
    assert_eq!(
        harness.store.claim_count().unwrap(),
        1,
        "no second fact for one identity"
    );
    let links = evidence(&harness.store);
    assert_eq!(links.len(), 2);
    assert_eq!(links[1]["snapshot_id"], "synthetic-review-zx-100");
    assert_eq!(links[1]["origin_cluster"], "synthetic-review");
    assert_eq!(links[1]["relation"], "support");
    assert_ne!(links[0]["claim_id"], json!(""));
    assert_eq!(links[0]["claim_id"], links[1]["claim_id"]);
}

#[test]
fn an_unchanged_document_hash_makes_zero_ember_calls_on_a_rerun() {
    let harness = Harness::new(Script::new([output(json!([]))]));
    let document = snapshot(
        "synthetic-zx-100-spec",
        "https://synthetic.example/zx-100",
        "Synthetic Lab",
        "synthetic",
        document("full"),
    );
    let first = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        document.clone(),
        &[],
        now!(),
        &harness.request("SYNTHETIC full document", "fixture-hash-1", "0.05"),
    );
    assert_eq!(first.calls, 1, "{first:?}");
    let events = harness.store.dump_jsonl().unwrap();
    let rerun = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        document,
        &[],
        now!(),
        &harness.request("SYNTHETIC full document", "fixture-hash-2", "0.05"),
    );
    assert_eq!(rerun.error, None, "{rerun:?}");
    assert_eq!(rerun.result, "unchanged");
    assert_eq!(rerun.calls, 0);
    assert_eq!(
        harness.script.calls(),
        1,
        "an unchanged document is never sent to Ember"
    );
    assert_eq!(
        harness.store.dump_jsonl().unwrap(),
        events,
        "a rerun of the same snapshot writes nothing"
    );
}

#[test]
fn a_full_spec_table_makes_zero_calls_and_a_partial_table_sends_only_the_gaps() {
    let covered = format!(
        "Synthetic Camera ZX-100 — specification sheet\n\n{}",
        document("full")
    );
    let harness = Harness::new(Script::new([output(json!([]))]));
    let full = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            &covered,
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC full document", "fixture-covered", "0.05"),
    );
    assert_eq!(full.error, None, "{full:?}");
    assert_eq!(
        full.parsed.len(),
        2,
        "both predicates come from structured markup: {full:?}"
    );
    assert!(
        full.parsed[0] < full.parsed[1] && full.parsed[1] < full.parsed[2],
        "{:?}",
        full.parsed
    );
    assert!(
        full.skipped
            .iter()
            .any(|(predicate, reason)| *predicate == Predicate::Weight
                && *reason == SkipReason::Structured),
        "{:?}",
        full.skipped
    );
    assert!(
        full.skipped
            .iter()
            .any(|(predicate, reason)| *predicate == Predicate::Weight
                && *reason == SkipReason::Covered),
        "{:?}",
        full.skipped
    );
    assert_eq!(
        full.calls, 0,
        "fully structured facts never pay for inference: {full:?}"
    );
    assert_eq!(harness.script.calls(), 0);

    let partial = Harness::new(Script::new([output(json!([]))]));
    let document = document("full")
        .replace("<td>3.0 in</td>", "<td>—</td>")
        .replace("<td>410 g</td>", "<td>—</td>");
    let gaps = Extractor::new().extract(
        &partial.store,
        partial.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            &document,
        ),
        &[],
        now!(),
        &partial.request("SYNTHETIC partial document", "fixture-gaps", "0.05"),
    );
    assert_eq!(gaps.error, None, "{gaps:?}");
    let gaps = gaps
        .skipped
        .iter()
        .filter(|(_, reason)| *reason == SkipReason::Missing)
        .map(|(predicate, _)| *predicate)
        .collect::<Vec<_>>();
    assert_eq!(
        gaps,
        [Predicate::ScreenSize, Predicate::ContinuousFps],
        "only the missing predicates are sent"
    );
    assert_eq!(partial.script.calls(), 1);
    let sent = &partial.script.bodies()[0];
    let request = sent["input"].as_str().unwrap();
    let schema = &sent["text"]["format"]["schema"];
    for (predicate, wanted) in [
        (Predicate::ScreenSize, true),
        (Predicate::ContinuousFps, true),
        (Predicate::Weight, false),
        (Predicate::SensorMegapixels, false),
        (Predicate::WeatherSealed, false),
        (Predicate::LensMount, false),
    ] {
        let branch = schema
            .pointer("/properties/facts/items/anyOf")
            .and_then(Value::as_array)
            .and_then(|branches| {
                branches.iter().find(|branch| {
                    branch.pointer("/properties/predicate/const")
                        == Some(&json!(predicate.as_str()))
                })
            });
        assert_eq!(
            branch.is_some(),
            wanted,
            "the schema offers exactly the gaps, {predicate:?}: {schema}"
        );
        assert_eq!(
            request.contains(predicate.as_str()),
            wanted,
            "the request names {predicate:?} only when missing: {request}"
        );
    }
    assert_eq!(
        sent["text"]["format"]["schema"]["properties"]["facts"]["items"]["anyOf"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "two branch schemas, one per missing predicate"
    );
}

#[test]
fn structured_markup_with_wrong_units_or_variant_is_rejected_by_the_same_gate_as_model_output() {
    let harness = Harness::new(Script::new([output(json!([]))]));
    let source = document("full")
        .replace(
            "\"value\":\"493\",\"unitCode\":\"GRM\"",
            "\"value\":\"493\",\"unitCode\":\"C62\"",
        )
        .replace(
            "\"name\":\"Synthetic Camera ZX-100\"",
            "\"name\":\"Synthetic Camera ZX-200\"",
        );
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            &source,
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC full document", "fixture-gate", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    let observed = facts_observed(&harness.store);
    assert!(
        observed.is_empty(),
        "wrong-unit and wrong-variant markup writes no facts: {observed:?}"
    );
    assert!(outcome.evidence == 0);
    let wrong = |reason: DropReason| {
        outcome
            .dropped
            .iter()
            .any(|(_, dropped)| *dropped == reason)
    };
    assert!(
        wrong(DropReason::InvalidUnit),
        "the piece value has no mass unit: {outcome:?}"
    );
    assert!(
        wrong(DropReason::WrongSubject),
        "the namesake model is not this camera: {outcome:?}"
    );
    assert!(
        outcome.dropped.iter().all(|(_, reason)| matches!(
            reason,
            DropReason::InvalidUnit | DropReason::WrongSubject
        )),
        "{outcome:?}"
    );
    let _ = reasons(&outcome);

    // The same policy gate rejects invalid unit and mismatched qualifier scopes in model output.
    let modelled = Harness::new(Script::new([output(json!([
        {
            "subject_id": CAMERA,
            "predicate": "weight",
            "value": 493,
            "unit": "fps",
            "qualifiers": { "includes_battery": false },
            "source_id": "synthetic",
            "source_excerpt": "The synthetic body is listed at 493 g",
            "observed_at": "2026-11-29T12:00:00Z",
        },
        {
            "subject_id": CAMERA,
            "predicate": "weight",
            "value": 410,
            "unit": "g",
            "qualifiers": { "includes_battery": true },
            "source_id": "synthetic",
            "source_excerpt": "Weight (without battery or memory card): 410 g",
            "observed_at": "2026-11-29T12:00:00Z",
        },
    ]))]));
    let modelled = Extractor::new().extract(
        &modelled.store,
        modelled.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        now!(),
        &modelled.request("SYNTHETIC unstructured notes", "fixture-scope", "0.05"),
    );
    assert_eq!(modelled.error, None, "{modelled:?}");
    assert!(
        modelled.facts == 0,
        "neither proposal may be written: {modelled:?}"
    );
    assert!(
        modelled
            .dropped
            .iter()
            .any(|(_, reason)| *reason == DropReason::InvalidUnit),
        "{modelled:?}"
    );
    assert!(
        modelled
            .dropped
            .iter()
            .any(|(_, reason)| *reason == DropReason::WrongQualifierScope),
        "the stored row states a battery-included weight, not a battery-free one: {modelled:?}"
    );
}

#[test]
fn an_untrusted_dry_run_never_spends_and_a_refused_call_writes_nothing() {
    let harness = Harness::new(Script::new([output(json!([burst(
        "Synthetic Camera ZX-100 burst shooting: 11 fps"
    )]))]));
    let before = harness.store.dump_jsonl().unwrap();
    let outcome = Extractor::new().dry_run().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        now!(),
        &harness.request("SYNTHETIC unstructured notes", "fixture-dry", "0.05"),
    );
    assert_eq!(outcome.error.as_deref(), Some("dry_run"), "{outcome:?}");
    assert_eq!(harness.script.calls(), 0);
    assert_eq!(harness.store.dump_jsonl().unwrap(), before);
    assert_eq!(harness.committed(), "0.000000");

    // A live approval on a scripted transport is refused at the client boundary: zero calls.
    let refused = Harness::new(Script::new([output(json!([]))]));
    let mut request = refused.request("SYNTHETIC full document", "fixture-refused", "0.05");
    request.approval = answergraph_providers::ember_client::Approval::Live;
    let outcome = Extractor::new().extract(
        &refused.store,
        refused.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            document("full"),
        ),
        &[],
        now!(),
        &request,
    );
    assert_eq!(
        outcome.error.as_deref(),
        Some("approval_required"),
        "{outcome:?}"
    );
    assert_eq!(refused.script.calls(), 0);
    assert_eq!(refused.store.dump_jsonl().unwrap(), before);
}
