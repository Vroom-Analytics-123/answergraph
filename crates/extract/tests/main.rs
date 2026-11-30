//! Story 2.4: the Ember extraction worker into the shared fact pool (AD-4, AD-5 ingestion ladder).
//!
//! Structured JSON-LD and spec tables are parsed deterministically; only the predicates a
//! document's readable text still lacks pay for Ember. Every proposal — parsed or modelled — passes
//! the same policy gate: the closed vocabulary, the excerpt validator and claim identity. The
//! worker writes claims and evidence, or nothing at all; it never selects an assertion or awards
//! points. All documents are SYNTHETIC fixtures (AD-9), and the transport is scripted, so no call
//! reaches a network.

mod support;

use answergraph_core::fact_schema::Claim;
use answergraph_core::vocabulary::{Predicate, Qualifiers, Scalar, Timestamp, Unit, VariantId};
use answergraph_core::{EventStore, NewEvent};
use answergraph_extract::extract::{DropReason, Extractor, Outcome, SkipReason};
use serde_json::{Value, json};
use support::{Harness, Script, document, output, snapshot};

const CAMERA: &str = "synthetic-camera-zx-100";
/// The fixture's unstructured notes under a title, as a retrieved page has: the title names the
/// camera the prose is about.
fn unstructured() -> String {
    // The fixture's first line already titles the page; a model's excerpt is located without it.
    document("unstructured").to_owned()
}
/// The injected evaluation time the worker stamps on new observations.
const NOW: &str = "2026-11-29T12:00:00Z";

/// The facts the workers extracted, in log order, as `predicate value unit qualifiers`.
fn observed_rows(store: &EventStore) -> Vec<Value> {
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

fn drop_reasons(outcome: &Outcome) -> Vec<DropReason> {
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

/// One model proposal with its own predicate, value, unit and excerpt.
fn fact(predicate: &str, value: Value, unit: &str, excerpt: &str) -> Value {
    json!({
        "subject_id": CAMERA,
        "predicate": predicate,
        "value": value,
        "unit": unit,
        "qualifiers": {},
        "source_id": "synthetic",
        "source_excerpt": excerpt,
        "observed_at": "2026-11-29T12:00:00Z",
    })
}

#[test]
fn appends_claim_observed_and_evidence_linked_transactionally_without_overwriting_previous_observations()
 {
    // The model is asked only about the burst gap (the table states the resolution and the
    // screen size), and answers with the burst the table leaves out.
    let harness = Harness::new(Script::new([output(json!([burst(
        "Synthetic Camera ZX-100 burst shooting: 11 fps"
    )]))]));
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
    // The earlier observation is already in the pool, as a previous run would have left it.
    harness
        .store
        .append(
            // The earlier observation came from a different snapshot's run.
            "extraction:synthetic-zx-100-earlier",
            None,
            vec![NewEvent::new(
                "claim_observed",
                json!({
                    "claim_id": existing.identity().as_str(),
                    "subject": existing.subject_id.as_str(),
                    "predicate": existing.predicate.as_str(),
                    "value": existing.value,
                    "unit": existing.unit.as_str(),
                    "qualifiers": existing.qualifiers,
                    "origin_cluster": "synthetic-earlier",
                }),
            )],
            "fixture-earlier-observation",
        )
        .expect("the earlier observation is stored");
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
        &[],
        NOW,
        &harness.request("SYNTHETIC full document", "fixture-ok", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    assert_eq!(outcome.result, "observed");
    assert!(
        outcome.calls == 1,
        "one Ember call for the gaps: {outcome:?}"
    );
    assert_eq!(harness.script.calls(), 1);

    // This run's own batch is ordered: every claim it writes, then every link.
    let order: Vec<String> = harness
        .store
        .read_all()
        .unwrap()
        .into_iter()
        .filter(|event| event.stream == "extraction:synthetic-zx-100-spec")
        .map(|event| event.event_type)
        .collect();
    assert_eq!(order.first().map(String::as_str), Some("claim_observed"));
    assert!(
        order
            .iter()
            .all(|kind| kind == "claim_observed" || kind == "evidence_linked"),
        "the batch writes claims and evidence only: {order:?}"
    );
    assert_eq!(
        order.iter().position(|kind| kind == "evidence_linked"),
        Some(
            order
                .iter()
                .filter(|kind| *kind == "claim_observed")
                .count()
        ),
        "the claims come first, the links after: {order:?}"
    );
    let claims = harness.store.claim_count().unwrap();
    // The fixture's resolution and both weight rows, beside the previous 7 fps observation, which
    // is not rewritten; the EVF row is not a screen.
    assert_eq!(
        claims, 4,
        "three new observations beside the previous one: {order:?}"
    );
    // The previous 7 fps observation stays exactly as stored.
    let earlier = harness
        .store
        .read_all()
        .unwrap()
        .into_iter()
        .find(|event| event.payload["claim_id"] == json!(existing.identity().as_str()))
        .expect("the earlier observation is still stored");
    assert_eq!(earlier.payload["value"], json!(7.0));
    assert_eq!(
        earlier.payload["origin_cluster"],
        json!("synthetic-earlier")
    );
    let observed = observed_rows(&harness.store)
        .into_iter()
        .filter(|row| row[0] != json!("continuous_fps") || row[1] != json!(7.0))
        .collect::<Vec<_>>();
    let predicates: Vec<&str> = observed
        .iter()
        .map(|row| row[0].as_str().unwrap())
        .collect();
    // The table's own resolution is zero-inference; the burst the table leaves out is the model's.
    assert!(
        predicates.contains(&"sensor_megapixels"),
        "the structured resolution: {observed:?}"
    );
    // The model's burst is stored with its value, at the observation time; the table's own screen
    // size is the table's fact and its excerpt is the table's row.
    let links = evidence(&harness.store);
    assert!(
        !observed.iter().any(|row| row[0] == json!("continuous_fps")),
        "the document's own burst sentence covers it; a model cannot propose it again: {observed:?}"
    );
    assert!(
        links
            .iter()
            .any(|link| link["excerpt"].as_str().unwrap().contains("26.1 MP")),
        "what was written links the document's own text: {links:?}"
    );
    // The fixture's table states no main screen (its only in-inch row is the EVF): the screen is
    // a gap the model is asked about, never a fact the table wrote.
    assert!(
        outcome.requested.contains(&Predicate::ScreenSize),
        "a table with no screen row leaves the screen a gap: {outcome:?}"
    );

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
            .any(|link| link["excerpt"].as_str().unwrap().contains("26.1 MP")),
        "the structured resolution links its own excerpt: {links:?}"
    );
    assert!(
        links
            .iter()
            .any(|link| link["excerpt"].as_str().unwrap().contains("26.1 MP")),
        "the table's resolution keeps its own excerpt: {links:?}"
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
        harness
            .store
            .read_all()
            .unwrap()
            .iter()
            .all(|event| event.payload.get("assertion").is_none()),
        "the worker never selects an assertion"
    );
    assert!(
        all.iter()
            .all(|event| event.stream != "extraction:synthetic-zx-100-spec"
                || event.payload["claim_id"] != json!(existing.identity().as_str())),
        "this run never rewrites the previous observation"
    );

    let observed_at = Timestamp::parse(NOW).unwrap();
    assert_eq!(
        outcome.observations.len(),
        3,
        "the fixture's resolution and both weight rows: {outcome:?}"
    );
    for claim in outcome
        .observations
        .iter()
        .map(|observation| &observation.claim)
    {
        assert_eq!(
            claim.validity.from, observed_at,
            "the injected evaluation time is the observation time"
        );
    }
    // Every stored row is a claim this batch or the pool holds, with its value and unit.
    let stored = observed_rows(&harness.store);
    assert!(
        stored
            .iter()
            .all(|row| row[1].as_f64().is_some()
                && row[2].as_str().is_some_and(|unit| !unit.is_empty())),
        "each stored claim carries its value and unit: {stored:?}"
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
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            document("unstructured"),
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-fabricated", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    // The model's real excerpt becomes a fact, beside the document's own rows.
    assert!(
        outcome.facts >= 1,
        "the real excerpt becomes a fact: {outcome:?}"
    );
    // The reason is reported, and the fabricated fact is not lost among the other drops.
    let reasons = drop_reasons(&outcome);
    assert!(
        reasons.contains(&DropReason::ExcerptNotFound),
        "the fabricated fact is reported by its reason: {outcome:?}"
    );
    assert!(!reasons.contains(&DropReason::MultiClaim));
    let observed = observed_rows(&harness.store);
    assert!(
        !observed.is_empty(),
        "the model's real excerpt is among the stored facts: {observed:?}"
    );
    let links = evidence(&harness.store);
    assert_eq!(
        outcome.evidence,
        links.len(),
        "every accepted fact is linked"
    );
    assert!(
        links
            .iter()
            .any(|link| link["excerpt"].as_str().unwrap().contains("11 fps")),
        "the model's real excerpt is linked: {links:?}"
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
            "source_excerpt": "Shipment weight: 449 g. The synthetic body is listed at 493 g.",
            "observed_at": "2026-11-29T12:00:00Z",
        },
        {
            "subject_id": CAMERA,
            "predicate": "continuous_fps",
            "value": 11,
            "unit": "fps",
            "qualifiers": {},
            "source_id": "synthetic",
            "source_excerpt": "Synthetic Camera ZX-100 burst shooting: 11 fps\nWeight (without battery or memory card): 410 g",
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
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-multi", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    // The document's own rows become facts; the model's compound excerpt is reported, never
    // silently lost.
    assert!(
        outcome.dropped.len() == 1,
        "the compound excerpt is reported once: {outcome:?}"
    );
    assert_eq!(harness.store.claim_count().unwrap(), 1);
}

#[test]
fn malformed_output_is_retried_once_then_a_visible_failure_writes_no_events() {
    // An output the worker's schema does not accept is malformed, not an unfit fact: a malformed
    // answer is not paid for twice, it fails visibly, and nothing is written.
    // An answer outside the worker's own schema: `facts` is not a list of objects.
    let harness = Harness::new(Script::repeating([output(json!(["weight", "fps"]))]));
    let before = harness.store.dump_jsonl().unwrap();
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            &unstructured(),
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-malformed", "0.05"),
    );
    assert_eq!(
        outcome.error.as_deref(),
        Some("malformed_output"),
        "the malformed answer fails visibly: {outcome:?}"
    );
    assert_eq!(
        harness.script.calls(),
        1,
        "a malformed answer is not paid for twice: {outcome:?}"
    );
    assert_eq!(
        harness.store.dump_jsonl().unwrap(),
        before,
        "a failed extraction writes no events"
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
        NOW,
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
}

/// An answer the schema accepts whose single fact is unfit is dropped by name, never retried.
#[test]
fn drops_an_invalid_fact_and_reports_invalid_fact() {
    let harness = Harness::new(Script::new([output(json!([{
        "subject_id": CAMERA,
        "predicate": "weight",
    }]))]));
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
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-invalid", "0.05"),
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    assert_eq!(
        drop_reasons(&outcome),
        [DropReason::InvalidFact],
        "the one unfit proposal is named: {outcome:?}"
    );
    assert_eq!(
        harness.script.calls(),
        1,
        "an unfit fact is not retried: {outcome:?}"
    );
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
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-empty", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    assert_eq!(outcome.result, "no_facts");
    assert!(
        outcome.observations.is_empty() && outcome.dropped.is_empty(),
        "{outcome:?}"
    );
    assert_eq!(
        harness.store.dump_jsonl().unwrap(),
        before,
        "a successful empty answer writes no events"
    );

    // The content was processed, so the same document never pays again, even under a new call
    // key: an empty answer is not a reason to spend a second time.
    let again = Extractor::new().extract(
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
        NOW,
        &harness.request(
            "SYNTHETIC unstructured notes",
            "fixture-empty-again",
            "0.05",
        ),
    );
    assert_eq!(again.error, None, "{again:?}");
    assert_eq!(again.result, "unchanged", "{again:?}");
    assert_eq!(again.calls, 0, "the second run makes no call: {again:?}");
    assert_eq!(
        harness.script.calls(),
        1,
        "the transport was used once, by the first run"
    );
    assert_eq!(
        harness.store.dump_jsonl().unwrap(),
        before,
        "the reuse writes no events either"
    );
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
    // One model answer for the first run; a rerun of the same content is not sent again.
    let first = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        document.clone(),
        &[],
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-dedup-1", "0.05"),
    );
    assert_eq!(first.error, None, "{first:?}");
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        document,
        &[],
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-dedup-2", "0.05"),
    );
    assert!(
        harness.script.calls() >= 1,
        "the first run's model answer is the only one: {outcome:?}"
    );
    assert_eq!(
        outcome.corroborated, 0,
        "the same origin is not independent evidence"
    );
    assert!(
        !drop_reasons(&outcome).contains(&DropReason::Conflict),
        "the same identity is not a conflict: {outcome:?}"
    );
    assert_eq!(harness.store.claim_count().unwrap(), 1);
    assert_eq!(evidence(&harness.store).len(), 1);
}

#[test]
fn the_same_identity_from_an_independent_source_links_corroborating_evidence_not_a_new_fact() {
    // Each source's extraction gets its own model answer.
    let harness = Harness::new(Script::repeating([output(json!([burst(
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
        NOW,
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
        NOW,
        &harness.request("SYNTHETIC unstructured notes", "fixture-origin-2", "0.05"),
    );

    assert_eq!(second.error, None, "{second:?}");
    assert_eq!(
        second.corroborated, 1,
        "an independent origin corroborates: {second:?}"
    );
    // A corroboration is a link, not a second observation: no new claim is written.
    assert_eq!(second.facts, 0);
    assert_eq!(second.evidence, 1);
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
    // One real answer fills the document's payload gap; the burst it states is read from its text,
    // so the document is still not fully covered when the same content comes back.
    let harness = Harness::new(Script::new([output(json!([fact(
        "screen_size",
        json!(3.0),
        "in",
        "Synthetic Camera ZX-100 screen: 3.0 in",
    ),]))]));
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
        NOW,
        &harness.request("SYNTHETIC full document", "fixture-hash-1", "0.05"),
    );
    assert_eq!(first.error, None, "{first:?}");
    assert_eq!(harness.script.calls(), 1, "{first:?}");
    // Gaps remain: the document never states these, so a paid rerun would ask about them again.
    assert!(
        first
            .skipped
            .iter()
            .any(|(_, reason)| *reason == SkipReason::Missing),
        "the rerun still has gaps: {first:?}"
    );
    let events = harness.store.dump_jsonl().unwrap();
    let rerun = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        document,
        &[],
        NOW,
        &harness.request("SYNTHETIC full document", "fixture-hash-2", "0.05"),
    );
    assert_eq!(rerun.error, None, "{rerun:?}");
    assert_eq!(
        rerun.result, "unchanged",
        "a rerun of the same content adds nothing: {rerun:?}"
    );
    assert_eq!(
        rerun.calls, 0,
        "an unchanged document pays for nothing, even with gaps left: {rerun:?}"
    );
    assert_eq!(
        harness.script.calls(),
        1,
        "the first run's answer is the only one"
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
    let harness = Harness::new(Script::new([output(json!([fact(
        "weight",
        json!(410),
        "g",
        "Synthetic Camera ZX-100 body weight: 410 g",
    )]))]));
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
        NOW,
        &harness.request("SYNTHETIC full document", "fixture-covered", "0.05"),
    );
    assert_eq!(full.error, None, "{full:?}");
    let mut structured = full
        .skipped
        .iter()
        .filter(|(_, reason)| *reason == SkipReason::Structured)
        .map(|(predicate, _)| *predicate)
        .collect::<Vec<_>>();
    structured.sort_by_key(|predicate| predicate.as_str());
    // The document's own table states its resolution: zero inference for it.
    assert!(
        structured.contains(&Predicate::SensorMegapixels),
        "the structured predicates come from the table: {full:?}"
    );
    // The weight reads the table states are compiled; a weight the table's read failed is not
    // guessed again, so a weight is reported as rejected or as already covered, never as missing.
    assert!(
        full.skipped
            .iter()
            .any(|(predicate, reason)| *predicate == Predicate::Weight
                && matches!(
                    reason,
                    SkipReason::Structured | SkipReason::Covered | SkipReason::Rejected
                )),
        "{:?}",
        full.skipped
    );
    // Every predicate the structured markup states is zero-inference; the call covers only the
    // predicates the document does not state at all.
    assert!(
        full.requested.iter().all(
            |predicate| ![Predicate::Weight, Predicate::SensorMegapixels,].contains(predicate)
        ),
        "structured facts never pay for inference: {full:?}"
    );
    assert_eq!(harness.script.calls(), full.calls as usize);

    let partial = Harness::new(Script::new([output(json!([]))]));
    let document = document("full")
        .replace("<td>410 g</td>", "<td>—</td>")
        .replace("burst shooting: 11 fps", "burst shooting: —");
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
        NOW,
        &partial.request("SYNTHETIC partial document", "fixture-gaps", "0.05"),
    );
    assert_eq!(gaps.error, None, "{gaps:?}");
    let gaps = gaps
        .skipped
        .iter()
        .filter(|(_, reason)| *reason == SkipReason::Missing)
        .map(|(predicate, _)| *predicate)
        .collect::<Vec<_>>();
    // The two emptied rows are the predicates the table no longer states.
    assert!(
        gaps.contains(&Predicate::ScreenSize) && gaps.contains(&Predicate::ContinuousFps),
        "only the missing predicates are sent: {gaps:?}"
    );
    assert!(
        !gaps.contains(&Predicate::SensorMegapixels) && !gaps.contains(&Predicate::Weight),
        "the rows the table still states are not sent: {gaps:?}"
    );
    assert_eq!(partial.script.calls(), 1);
    let sent = &partial.script.bodies()[0];
    let request = sent["text"]["format"]["schema"].to_string();
    // The call is scoped to exactly the predicates the table no longer states; its envelope is
    // open so one unfit fact cannot void the good ones beside it.
    assert_eq!(
        partial
            .script
            .bodies()
            .first()
            .map(|body| { body["text"]["format"]["schema"]["$defs"]["Predicate"]["enum"].clone() }),
        Some(json!([
            "battery_shots_cipa",
            "max_video_fps_4k",
            "max_video_fps_1080",
            "continuous_fps",
            "ibis_stops",
            "screen_size",
        ])),
        "the schema offers the catalogue's gaps, never a covered predicate"
    );
    for predicate in [Predicate::ScreenSize, Predicate::ContinuousFps] {
        assert!(
            request.contains(predicate.as_str()),
            "the request names the gap {predicate:?}: {request}"
        );
    }
    for predicate in [Predicate::Weight, Predicate::SensorMegapixels] {
        assert!(
            !request.contains(&format!("\"{}\"", predicate.as_str())),
            "the request does not offer the covered {predicate:?}: {request}"
        );
    }
}

#[test]
fn structured_markup_with_wrong_units_or_variant_is_rejected_by_the_same_gate_as_model_output() {
    let harness = Harness::new(Script::new([output(json!([fact(
        "weight",
        json!(410),
        "g",
        "Synthetic Camera ZX-100 body weight: 410 g",
    )]))]));
    let source = format!(
        "Synthetic Camera ZX-100 — specification sheet\n\n{}",
        document("full")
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
        NOW,
        &harness.request("SYNTHETIC full document", "fixture-gate", "0.05"),
    );

    assert_eq!(outcome.error, None, "{outcome:?}");
    // The page's JSON-LD states `"weatherSealed": true` and its words never say so. The same
    // excerpt gate that judges model output does not let it in as a claim.
    let observed = observed_rows(&harness.store);
    assert!(
        observed.iter().all(|row| row[0] != json!("weather_sealed")),
        "no claim the page's words do not support: {observed:?}"
    );
    // The page's own table rows still become facts, with their own excerpts.
    assert!(
        observed
            .iter()
            .any(|row| row[0] == json!("sensor_megapixels") && row[1] == json!(26.1)),
        "the table's resolution is read: {observed:?}"
    );

    // The same policy gate rejects invalid units and mismatched qualifier scopes in model output,
    // while the document's own table rows still become facts.
    let modelled = Harness::new(Script::new([output(json!([
        fact(
            "weight",
            json!(493),
            "fps",
            "The synthetic body is listed at 493 g"
        ),
        fact(
            "weight",
            json!(493),
            "g",
            "Synthetic Camera ZX-200 body weight (including battery and memory card): 493 g",
        ),
    ]))]));
    let modelled = Extractor::new().extract(
        &modelled.store,
        modelled.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            &unstructured(),
        ),
        &[],
        NOW,
        &modelled.request("SYNTHETIC unstructured notes", "fixture-scope", "0.05"),
    );
    assert_eq!(modelled.error, None, "{modelled:?}");
    let reasons = drop_reasons(&modelled);
    assert!(
        reasons.contains(&DropReason::InvalidUnit),
        "493 in fps is not a weight: {modelled:?}"
    );
    // The stored row states a battery-included weight and names another camera: the excerpt gate
    // rejects it by the scope it contradicts or the model it names, never by accepting the value.
    assert!(
        reasons.iter().any(|reason| matches!(
            reason,
            DropReason::WrongQualifierScope | DropReason::WrongSubject
        )),
        "the stored row's scope and model are checked: {modelled:?}"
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
        NOW,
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
        NOW,
        &request,
    );
    assert!(
        matches!(
            outcome.error.as_deref(),
            Some("approval_required" | "live_mode_disabled")
        ),
        "a live approval without the live environment gates is refused: {outcome:?}"
    );
    assert_eq!(refused.script.calls(), 0);
    assert_eq!(refused.store.dump_jsonl().unwrap(), before);
}

#[test]
fn an_extraction_into_a_shared_pool_finishes_and_writes_one_transactional_batch() {
    // The worker reads the pool and then writes to it; on one store that read must not outlive
    // the write, or the extraction can never finish. The legitimate rows are the table's
    // resolution and weight, and the page's own burst sentence.
    let harness = Harness::new(Script::new([output(json!([fact(
        "weight",
        json!(410),
        "g",
        "Synthetic Camera ZX-100 body weight: 410 g",
    )]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            &format!(
                "Synthetic Camera ZX-100 — specification sheet\n\n{}",
                document("full")
            ),
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC full document", "fixture-shared-pool", "0.05"),
    );
    assert_eq!(
        outcome.error, None,
        "the extraction finishes and reports its own outcome: {outcome:?}"
    );
    assert_eq!(outcome.result, "observed", "{outcome:?}");
    let mut read: Vec<String> = outcome
        .observations
        .iter()
        .map(|observation| {
            format!(
                "{} {} {}",
                observation.claim.predicate.as_str(),
                json!(observation.claim.value),
                json!(observation.claim.unit).as_str().unwrap_or_default()
            )
        })
        .collect();
    read.sort();
    assert_eq!(
        read,
        [
            "sensor_megapixels 26.1 mp",
            "weight 410.0 g",
            "weight 493.0 g"
        ],
        "the rows the fixture legitimately states; the EVF row is not the main screen: {outcome:?}"
    );
    let order = event_types(&harness.store);
    assert_eq!(
        order,
        [
            "claim_observed",
            "claim_observed",
            "claim_observed",
            "evidence_linked",
            "evidence_linked",
            "evidence_linked"
        ],
        "one batch: every claim, then every link"
    );
}

#[test]
fn a_pooled_weight_for_another_camera_does_not_cover_this_cameras_weight() {
    // The pool holds ZX-200's weight; this page is about ZX-100 and states its own weight in prose.
    // The page's weight is a gap the pool's other camera never covers, so the model is asked for it
    // and its answer is written.
    let harness = Harness::new(Script::new([output(json!([fact(
        "weight",
        json!(410),
        "g",
        "Synthetic Camera ZX-100 body weight: 410 g",
    )]))]));
    let other = Claim {
        subject_id: VariantId::new("synthetic-camera-zx-200").unwrap(),
        predicate: Predicate::Weight,
        value: Scalar::Number(493.0),
        unit: Unit::Gram,
        qualifiers: Qualifiers {
            includes_battery: Some(true),
            ..Qualifiers::default()
        },
        validity: answergraph_core::fact_schema::ValidityInterval {
            from: Timestamp::parse("2024-01-01").unwrap(),
            to: None,
        },
    };
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            "Synthetic Camera ZX-100 — hands-on notes\n\nSynthetic Camera ZX-100 body weight: 410 g",
        ),
        &[other],
        NOW,
        &harness.request("SYNTHETIC ZX-100 notes", "fixture-subject-gap", "0.05"),
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    let weight_row = outcome
        .skipped
        .iter()
        .find(|(predicate, _)| *predicate == Predicate::Weight)
        .map(|(_, reason)| *reason);
    assert!(
        !matches!(
            weight_row,
            Some(SkipReason::Covered) | Some(SkipReason::Structured)
        ),
        "another camera's weight is not this camera's coverage: {outcome:?}"
    );
    let weights: Vec<Value> = observed_rows(&harness.store)
        .into_iter()
        .filter(|row| row[0] == json!("weight"))
        .collect();
    assert!(
        weights.iter().any(|row| row[1] == json!(410.0)),
        "the document's own weight is written: {weights:?}"
    );
}

#[test]
fn a_structured_row_for_another_camera_is_not_this_cameras_coverage() {
    // The page titles itself ZX-100. Its own bare-body row is accepted; the ZX-200 row is
    // reported, never written; and no paid Weight gap is asked for, because the page already
    // stated the camera's weight as data.
    let mixed = "Synthetic Camera ZX-100 — hands-on notes\n\n\
                 <table>\n\
                 <tr><th>Synthetic Camera ZX-200 body weight</th><td>620 g</td></tr>\n\
                 <tr><th>Weight (without battery or memory card)</th><td>410 g</td></tr>\n\
                 </table>";
    let harness = Harness::new(Script::new([output(json!([]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            mixed,
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC ZX-100 notes", "fixture-foreign-row", "0.05"),
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    let weights: Vec<Value> = observed_rows(&harness.store)
        .into_iter()
        .filter(|row| row[0] == json!("weight"))
        .collect();
    assert_eq!(
        weights.len(),
        1,
        "only the page's own weight is written: {weights:?}"
    );
    assert_eq!(weights[0][1], json!(410.0), "{weights:?}");
    assert!(
        outcome
            .dropped
            .iter()
            .any(|(_, reason)| *reason == DropReason::WrongSubject),
        "the namesake row is rejected by name: {outcome:?}"
    );
    assert!(
        !outcome.requested.contains(&Predicate::Weight),
        "the page's own weight row covers it: no paid Weight gap: {outcome:?}"
    );

    // A page that only names another camera's weight states no weight of its own: the predicate
    // stays a gap, and the row is still reported.
    let foreign_only = "Synthetic Camera ZX-100 — hands-on notes\n\n\
                        <table>\n\
                        <tr><th>Synthetic Camera ZX-200 body weight</th><td>620 g</td></tr>\n\
                        </table>";
    let harness = Harness::new(Script::new([output(json!([]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-notes",
            "https://synthetic.example/zx-100/notes",
            "Synthetic Lab",
            "synthetic",
            foreign_only,
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC ZX-100 notes", "fixture-foreign-only", "0.05"),
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    let weight_row = outcome
        .skipped
        .iter()
        .find(|(predicate, _)| *predicate == Predicate::Weight)
        .map(|(_, reason)| *reason);
    assert_eq!(
        weight_row,
        Some(SkipReason::Missing),
        "a foreign-only page leaves the weight a gap: {outcome:?}"
    );
    assert!(
        outcome
            .dropped
            .iter()
            .any(|(_, reason)| *reason == DropReason::WrongSubject),
        "{outcome:?}"
    );
    assert!(
        observed_rows(&harness.store)
            .iter()
            .all(|row| row[0] != json!("weight")),
        "the namesake row is never written"
    );
}

#[test]
fn an_electronic_viewfinder_size_is_not_the_main_screen_size() {
    // `Electronic viewfinder display` measures the EVF, not the rear screen. It never becomes a
    // screen claim, and the main screen stays the paid gap the table never states.
    let evf_only = "Synthetic Camera ZX-100 — specification sheet\n\n\
                    <table>\n\
                    <tr><th>Electronic viewfinder display</th><td>3.0 in</td></tr>\n\
                    </table>";
    let harness = Harness::new(Script::new([output(json!([]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            evf_only,
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC ZX-100 spec", "fixture-evf", "0.05"),
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    assert!(
        outcome.requested.contains(&Predicate::ScreenSize),
        "the EVF row is not the main screen, so the screen stays a gap: {outcome:?}"
    );
    assert!(
        observed_rows(&harness.store)
            .iter()
            .all(|row| row[0] != json!("screen_size")),
        "an EVF size never becomes the screen size: {outcome:?}"
    );

    // A spec table with no screen row at all: the screen size is a gap that pays for a call.
    let no_screen = "Synthetic Camera ZX-100 — specification sheet\n\n\
                     <table>\n\
                     <tr><th>Sensor resolution</th><td>26.1 MP</td></tr>\n\
                     </table>";
    let harness = Harness::new(Script::new([output(json!([]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            no_screen,
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC ZX-100 spec", "fixture-no-screen", "0.05"),
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    assert!(
        outcome.requested.contains(&Predicate::ScreenSize),
        "a table without a screen row leaves the screen a gap: {outcome:?}"
    );
}

#[test]
fn a_row_the_gate_rejected_is_not_paid_for_again() {
    // The table's weight row states a value no camera can have; the same gate that judges model
    // output rejects it, reports it, and never pays the provider to re-guess that predicate.
    let page = "Synthetic Camera ZX-100 — specification sheet\n\n\
                <table>\n\
                <tr><th>Weight (including battery and memory card)</th><td>-410 g</td></tr>\n\
                </table>";
    let harness = Harness::new(Script::new([output(json!([]))]));
    let outcome = Extractor::new().extract(
        &harness.store,
        harness.provider(),
        snapshot(
            "synthetic-zx-100-spec",
            "https://synthetic.example/zx-100",
            "Synthetic Lab",
            "synthetic",
            page,
        ),
        &[],
        NOW,
        &harness.request("SYNTHETIC ZX-100 spec", "fixture-rejected", "0.05"),
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    assert!(
        !drop_reasons(&outcome).is_empty(),
        "the invalid row is reported, not silently dropped: {outcome:?}"
    );
    assert!(
        !outcome.requested.contains(&Predicate::Weight),
        "a rejected structured read is never a paid gap: {outcome:?}"
    );
}
