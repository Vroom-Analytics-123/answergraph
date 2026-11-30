//! Story 2.4 demo: the real extraction worker over SYNTHETIC fixture documents.
//!
//! Every value printed is the worker's own outcome from a scripted fake transport: structured
//! reads, the one paid call for the gaps, each dropped proposal with its reason, the evidence
//! links written, and a rerun of unchanged content that makes no call. Nothing reaches a network.
//!
//! Usage: `cargo run -p answergraph-extract --example extraction_demo` prints this run as JSON;
//! `scripts/extraction-demo.ts` renders that output into `docs/demos/2.4.gif`.
use answergraph_core::fact_schema::Claim;
use answergraph_core::{EventStore, FixedClock};
use answergraph_extract::extract::{DropReason, EXTRACTABLE, Extractor, Outcome, SkipReason};
use answergraph_providers::ember_client::{Approval, DecisionProvider, EmberClient};
use answergraph_providers::ember_cost::Pricing;
use answergraph_providers::spend_guard::Ledger;
use answergraph_providers::trace::FakeTransport;
use serde_json::{Value, json};

const CAMERA: &str = "synthetic-camera-zx-100";
const NOW: &str = "2026-11-29T12:00:00Z";
const T0: i64 = 1_790_000_000_000;

const DOCUMENTS: &str =
    include_str!("../../../fixtures/synthetic/SYNTHETIC-answergraph-extract-documents.txt");

fn document(name: &str) -> &'static str {
    let marker = format!("=== document: {name} ===");
    let start = DOCUMENTS.find(&marker).expect("fixture document") + marker.len();
    let rest = &DOCUMENTS[start..];
    let end = rest.find("\n=== ").unwrap_or(rest.len());
    rest[..end].trim()
}

fn snapshot(id: &str, origin: &str, text: &str) -> Value {
    json!({
        "snapshot_id": id,
        "url": format!("https://synthetic.example/zx-100/{id}"),
        "publisher": "Synthetic Lab",
        "origin_cluster": origin,
        "content_hash": format!("sha256:synthetic-{id}"),
        "retrieved_at": "2026-11-29T11:00:00Z",
        "rights": "excerpt_only",
        "text": text,
    })
}

/// One fact the fake model proposes, in the schema the worker sent.
fn proposal(predicate: &str, value: Value, unit: &str, excerpt: &str) -> Value {
    json!({
        "subject_id": CAMERA,
        "predicate": predicate,
        "value": value,
        "unit": unit,
        "qualifiers": {},
        "source_id": "synthetic",
        "source_excerpt": excerpt,
        "observed_at": NOW,
    })
}

struct Harness {
    store: EventStore,
    client: EmberClient<FakeTransport>,
    transport: FakeTransport,
    _directory: tempfile::TempDir,
}

impl Harness {
    fn new(script: Vec<Value>) -> Self {
        let directory = tempfile::tempdir().expect("temp dir");
        let ledger = Ledger::open(directory.path().join("trace.db")).expect("ledger");
        ledger.set_clock(|| 1_767_000_000);
        let transport = FakeTransport::scripted(script);
        let client = EmberClient::new(
            transport.clone(),
            ledger,
            Pricing::new("0.10", "0.004", "0.50").expect("pricing"),
            "fixture-not-a-real-api-key",
        );
        let store =
            EventStore::open_in_memory_with_clock(Box::new(FixedClock::new(T0))).expect("store");
        Self {
            store,
            client,
            transport,
            _directory: directory,
        }
    }

    /// The pool's recorded observations, as the worker receives them on the next document.
    fn claims(&self) -> Vec<Claim> {
        self.store
            .read_all()
            .expect("events")
            .into_iter()
            .filter(|event| event.event_type == "claim_observed")
            .filter_map(|mut event| {
                let object = event.payload.as_object_mut()?;
                for key in ["claim_id", "origin_cluster"] {
                    object.remove(key);
                }
                let subject = object.remove("subject")?;
                object.insert("subject_id".into(), subject);
                object.insert("validity".into(), json!({ "from": NOW, "to": null }));
                serde_json::from_value(event.payload.clone()).ok()
            })
            .collect()
    }

    fn extract(&self, snapshot: Value, known: &[Claim], key: &str) -> Outcome {
        let request = Extractor::new().request(
            "SYNTHETIC document",
            key,
            "0.05",
            Approval::Scripted,
            &EXTRACTABLE,
        );
        Extractor::new().extract(
            &self.store,
            &self.client as &dyn DecisionProvider,
            snapshot,
            known,
            NOW,
            &request,
        )
    }
}

/// The worker's outcome as the demo shows it: what it asked, dropped, skipped and wrote.
fn report(outcome: &Outcome) -> Value {
    let words = |reason: SkipReason| -> Vec<&str> {
        outcome
            .skipped
            .iter()
            .filter(|(_, why)| *why == reason)
            .map(|(predicate, _)| predicate.as_str())
            .collect()
    };
    json!({
        "result": outcome.result,
        "calls": outcome.calls,
        "facts": outcome.facts,
        "evidence": outcome.evidence,
        "corroborated": outcome.corroborated,
        "error": outcome.error,
        "asked": outcome.requested.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        "read_without_a_call": words(SkipReason::Structured),
        "already_in_pool": words(SkipReason::Covered),
        "never_stated": words(SkipReason::Missing),
        "rejected_structured": words(SkipReason::Rejected),
        "dropped": outcome
            .dropped
            .iter()
            .map(|(identity, reason)| json!({
                "claim": &identity[..12.min(identity.len())],
                "reason": drop_label(*reason),
            }))
            .collect::<Vec<_>>(),
        "wrote": outcome
            .observations
            .iter()
            .map(|observation| json!({
                "predicate": observation.claim.predicate.as_str(),
                "value": json!(observation.claim.value),
                "unit": serde_json::to_value(observation.claim.unit).ok(),
                "origin": observation.origin_cluster,
                "corroborates": observation.corroborates,
                "excerpt": observation.excerpt,
            }))
            .collect::<Vec<_>>(),
    })
}

fn drop_label(reason: DropReason) -> String {
    match reason {
        DropReason::MalformedOutput => "the answer was not a list of facts".into(),
        DropReason::InvalidFact => "not one fact".into(),
        DropReason::UnknownPredicate => "outside the camera vocabulary".into(),
        DropReason::InvalidUnit => "the unit does not measure the predicate".into(),
        DropReason::InvalidQualifiers => "qualifiers the predicate does not take".into(),
        DropReason::ExcerptNotFound => "excerpt_not_found: the text does not contain it".into(),
        DropReason::WrongSubject => "the excerpt names another model".into(),
        DropReason::WrongQualifierScope => "the excerpt states another qualifier scope".into(),
        DropReason::WrongPredicateContext => "the excerpt is another predicate's row".into(),
        DropReason::ValueMissing => "the excerpt does not state the value".into(),
        DropReason::MultiClaim => "the excerpt carries more than one claim".into(),
        DropReason::Duplicate => "duplicate".into(),
        DropReason::Unassociated => "unassociated".into(),
        DropReason::Conflict => "conflict".into(),
        DropReason::Store => "the store refused it".into(),
        DropReason::Failed => "the run failed".into(),
    }
}

fn main() {
    // The fake transport's scripted answers, in the order the worker's calls consume them.
    let pool = Harness::new(vec![
        // 1. The spec sheet's own gaps: nothing the table states is proposed again.
        json!({"facts": []}),
        // 2. The supplier note's burst.
        json!({"facts": [
            proposal("continuous_fps", json!(11), "fps", "Synthetic Camera ZX-100 burst shooting: 11 fps."),
        ]}),
        // 3. The forum note: one real fact, one invented predicate, one "correction" it never says.
        json!({"facts": [
            proposal("weight", json!(493), "g", "The synthetic body is listed at 493 g."),
            proposal("max_video_fps_4k", json!(60), "fps", "4K video at 60 fps"),
            proposal("weight", json!(100), "g", "Body weight: 100 g."),
        ]}),
    ]);

    let spec_sheet = document("full");
    let supplier_note = document("unstructured");
    let forum_note = document("injection");
    // The fixtures are fragments whose first line names their kind; a retrieved page also titles
    // itself, so the page shown starts from the body with one title line above it.
    let titled = |name: &str, body: &str| {
        let body = body
            .lines()
            .skip_while(|line| line.trim().is_empty())
            .skip(1)
            .collect::<Vec<_>>()
            .join("\n");
        format!("Synthetic Camera ZX-100 — {name}\n\n{}", body.trim())
    };

    // 1. A spec sheet: JSON-LD and its table are read, covering every predicate they state.
    let sheet = pool.extract(
        snapshot(
            "spec-sheet",
            "synthetic-manufacturer",
            &titled("specification sheet", spec_sheet),
        ),
        &[],
        "demo-1",
    );
    let calls_after_sheet = pool.transport.calls();

    // 2. A supplier note: only the gaps it states pay for a call.
    let known = pool.claims();
    let supplier = pool.extract(
        snapshot(
            "supplier-note",
            "synthetic-supplier",
            &titled("hands-on notes", supplier_note),
        ),
        &known,
        "demo-2",
    );
    let calls_after_supplier = pool.transport.calls();
    let sent_schema = pool
        .transport
        .sent()
        .last()
        .and_then(|body| serde_json::from_str::<Value>(body).ok())
        .map(|body| body["text"]["format"]["schema"]["$defs"]["Predicate"]["enum"].clone())
        .unwrap_or(Value::Null);

    // 3. A note that talks to the model: fabricated excerpts and invented facts are dropped.
    let known = pool.claims();
    let forum = pool.extract(
        snapshot(
            "forum-note",
            "synthetic-forum",
            &titled("hands-on notes", forum_note),
        ),
        &known,
        "demo-3",
    );

    // 4. The same supplier note again: unchanged content makes no call at all.
    let known = pool.claims();
    let calls_before_reuse = pool.transport.calls();
    let reuse = pool.extract(
        snapshot(
            "supplier-note",
            "synthetic-supplier",
            &titled("hands-on notes", supplier_note),
        ),
        &known,
        "demo-4",
    );
    let calls_after_reuse = pool.transport.calls();

    // The shared pool, as stored.
    let events: Vec<Value> = pool
        .store
        .read_all()
        .expect("events")
        .into_iter()
        .map(|event| {
            json!({
                "type": event.event_type,
                "claim": event.payload["claim_id"].as_str().map(|id| &id[..12.min(id.len())]),
                "predicate": event.payload["predicate"],
                "value": event.payload["value"],
                "unit": event.payload["unit"],
                "origin": event.payload["origin_cluster"],
                "excerpt": event.payload["excerpt"],
            })
        })
        .collect();

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "synthetic": true,
            "mode": "fake transport, scripted answers",
            "documents": {
                "spec_sheet": titled("specification sheet", spec_sheet),
                "supplier_note": titled("hands-on notes", supplier_note),
                "forum_note": titled("hands-on notes", forum_note),
            },
            "runs": [
                { "name": "Spec sheet — structured first", "outcome": report(&sheet),
                  "transport_calls": calls_after_sheet },
                { "name": "Supplier note — gaps only", "outcome": report(&supplier),
                  "transport_calls": calls_after_supplier, "schema_offered": sent_schema },
                { "name": "Forum note — fabricated excerpt", "outcome": report(&forum),
                  "transport_calls": pool.transport.calls() },
                { "name": "Same note again — unchanged content", "outcome": report(&reuse),
                  "transport_calls_before": calls_before_reuse,
                  "transport_calls_after": calls_after_reuse },
            ],
            "pool": { "events": events },
        }))
        .expect("the report serializes")
    );
}
