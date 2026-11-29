//! Live-only provider contract for the extraction worker. Never part of the offline suite or CI.
//!
//! Gated by the live environment (EMBER_MODE=live, ALLOW_LIVE_EMBER=1, EMBER_BUCKET=guide), a
//! person's approval for this specific run and a real API key read from the environment. Its spend
//! goes through the client's spend guard, which reserves the worst case before every attempt; the
//! run declares the spike bucket's $0.50 ceiling as its cap (test-strategy §6), and a typical
//! extraction of one short document costs far less than $0.01. The document is SYNTHETIC, so no
//! licensed source text is sent.

mod support;

use answergraph_extract::extract::{Extractor, SkipReason};
use answergraph_providers::ember_client::{Approval, EmberClient, HttpTransport};
use answergraph_providers::ember_cost::Pricing;
use answergraph_providers::spend_guard::Ledger;
use support::{Harness, document, snapshot};

#[test]
#[ignore = "live: needs EMBER_MODE=live, ALLOW_LIVE_EMBER=1, EMBER_BUCKET=guide, EMBER_API_KEY and a person's approval for this run"]
fn live_extracts_supported_missing_predicates_from_permitted_evidence_within_its_reservation() {
    let key = std::env::var("EMBER_API_KEY").expect("a real key is required for a live run");
    let directory = tempfile::tempdir().unwrap();
    let client = EmberClient::new(
        HttpTransport,
        Ledger::open(directory.path().join("trace.db")).unwrap(),
        Pricing::new("0.10", "0.004", "0.50").unwrap(),
        &key,
    );
    let harness = Harness::new(support::Script::new([]));
    let source = snapshot(
        "synthetic-zx-100-live",
        "https://synthetic.example/zx-100/notes",
        "Synthetic Lab",
        "synthetic",
        document("unstructured"),
    );
    let mut request = harness.request("SYNTHETIC unstructured notes", "live-extract-1", "0.50");
    request.approval = Approval::Live;
    let outcome = Extractor::new().extract(
        &harness.store,
        &client,
        source,
        &[],
        "2026-11-29T12:00:00Z",
        &request,
    );
    assert_eq!(outcome.error, None, "{outcome:?}");
    assert!(
        outcome.calls >= 1,
        "the gaps were actually sent: {outcome:?}"
    );
    assert!(
        !outcome.facts.is_empty(),
        "at least one supported predicate was extracted: {outcome:?}"
    );
    assert!(
        outcome.skipped.iter().any(|(predicate, reason)| *predicate
            == answergraph_core::vocabulary::Predicate::Weight
            && *reason == SkipReason::Structured),
        "the structured, fully parsed rows stay zero-inference: {:?}",
        outcome.skipped
    );
    let committed = client.ledger().totals().committed().to_string();
    let ceiling = answergraph_providers::spend_guard::Micros::parse("0.50").unwrap();
    assert!(
        ceiling >= answergraph_providers::spend_guard::Micros::parse(&committed).unwrap(),
        "the run stays inside the spike bucket: ${committed}"
    );
}
