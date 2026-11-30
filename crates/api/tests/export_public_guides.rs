//! A public snapshot the exporter wrote holds published guide versions and provenance, never operational events;
//! the exporter's own refusals are tested in its example target.
use answergraph_core::guides;
use answergraph_core::{EventStore, NewEvent};
use answergraph_providers::ember_client::{Approval, EmberClient, Request};
use answergraph_providers::spend_guard::Ledger;
use answergraph_providers::trace::FakeTransport;
use serde_json::json;
use std::path::{Path, PathBuf};

/// Cargo cannot point a test at an example binary, so build it with cargo and locate cargo's target dir.
fn build_exporter() -> PathBuf {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let built = std::process::Command::new(&cargo)
        .args([
            "build",
            "-q",
            "-p",
            "answergraph-api",
            "--example",
            "export_public_guides",
        ])
        .status()
        .unwrap();
    assert!(built.success(), "building the exporter example failed");
    let metadata = std::process::Command::new(&cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_slice(&metadata.stdout).unwrap();
    PathBuf::from(metadata["target_directory"].as_str().unwrap())
        .join("debug/examples/export_public_guides")
}

fn published(store: &EventStore, id: &str, version: i64, view: serde_json::Value) {
    if version == 1 {
        guides::create(store, id, view, &format!("{id}-create")).unwrap();
        return;
    }
    guides::revise(
        store,
        id,
        version - 1,
        view,
        "correction",
        None,
        &format!("{id}-v{version}"),
    )
    .unwrap();
}

/// A private live-shaped database: a published guide, a stale in-flight build request, an
/// idempotency key and its request, and a real traced call with its spend ledger.
fn private_database(path: &Path) {
    let store = EventStore::open(path).unwrap();
    published(&store, "guide-one", 1, json!({"ranking": {"best": "a"}}));
    published(&store, "guide-one", 2, json!({"ranking": {"best": "b"}}));
    published(&store, "guide-two", 1, json!({"ranking": {"best": "c"}}));
    store
        .append(
            "build-request:private-request-intent",
            None,
            vec![NewEvent::new(
                "research_build_requested",
                json!({"guide_id": "guide-three"}),
            )],
            "private-request-intent",
        )
        .unwrap();
    store
        .append(
            "snapshot/snap_private",
            None,
            vec![NewEvent::new(
                "snapshot_retrieved",
                json!({
                    "snapshot_id": "snap_private",
                    "url": "https://en.wikipedia.org/wiki/Private",
                    "publisher": "Wikipedia contributors",
                    "origin_cluster": "wikipedia",
                    "content_hash": "sha256:private",
                    "retrieved_at": "2026-11-30T02:21:33Z",
                    "rights": "snapshot_ok"
                }),
            )],
            "private-snapshot",
        )
        .unwrap();
    store
        .append(
            "points/private-award",
            None,
            vec![NewEvent::new(
                "points_awarded",
                json!({"actor_ref": "operator-private", "reason": "review", "points": 5}),
            )],
            "points/private-award",
        )
        .unwrap();
    let ledger = Ledger::open(path).unwrap();
    let client = EmberClient::new(
        FakeTransport::scripted([json!({"synthetic": true})]),
        ledger,
        answergraph_providers::ember_cost::Pricing::new("0.10", "0.004", "0.50").unwrap(),
        "fixture-not-a-real-api-key",
    );
    let outcome = client.send(&Request {
        purpose: "synthetic fixture",
        bucket: "guide",
        instructions: "Return the synthetic fixture.",
        input: "SYNTHETIC private operational prompt",
        schema_name: "Fixture",
        schema: json!({"type":"object","properties":{"synthetic":{"type":"boolean"}},"required":["synthetic"],"additionalProperties":false}),
        max_output_tokens: 100,
        reasoning_effort: Some("minimal"),
        call_key: "private-call",
        cap: "0.01",
        approval: Approval::Scripted,
    });
    assert!(outcome.ok, "fake call failed: {outcome:?}");
}

#[test]
fn exports_only_published_guide_versions() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("guides.db");
    private_database(&input);
    let output = dir.path().join("public-guides.db");

    // The exporter is a CLI: cargo builds it, then it runs exactly as shipped into a scratch destination.
    let exporter = build_exporter();
    let run = std::process::Command::new(&exporter)
        .args(["--input", input.to_str().unwrap(), "--output"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let source = EventStore::open(&input).unwrap();
    // The trace database's tables, prompts, ledger and spend stay behind. The empty
    // `private_identities` table is only an unused, data-free migration.
    let bytes = std::fs::read(&output).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("research_build_requested"));
    assert!(!text.contains("SYNTHETIC private operational prompt"));
    assert!(!text.contains("operator-private"));

    let public = EventStore::open(&output).unwrap();
    let events = public.read_all().unwrap();
    assert!(
        events
            .iter()
            .all(|e| e.event_type == "guide_version_published")
    );
    // The stale in-flight request, private snapshot and points award never reach the snapshot.
    assert_eq!(events.len(), 3);
    // Every version is kept, and the content hash of each view is unchanged.
    for id in ["guide-one", "guide-two"] {
        for version in 1..=events
            .iter()
            .filter(|e| e.payload["guide_id"] == id)
            .count() as i64
        {
            let before = guides::version(&source, id, version).unwrap().unwrap();
            let after = guides::version(&public, id, version).unwrap().unwrap();
            assert_eq!(after.view, before.view);
            assert_eq!(after.render_hash, before.render_hash);
        }
    }
    assert_eq!(
        guides::latest(&public, "guide-one")
            .unwrap()
            .unwrap()
            .version,
        2
    );
    assert_eq!(guides::latest(&public, "guide-three").unwrap(), None);
    // A public copy is itself a valid, writable guide store.
    guides::revise(
        &public,
        "guide-two",
        1,
        json!({}),
        "public edit",
        None,
        "public-edit",
    )
    .unwrap();
}
