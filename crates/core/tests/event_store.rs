//! Story 1.2: the append-only event store (AD-2). Public contract only.
//!
//! Fixtures use the documented v1 event types (`snapshot_retrieved`, `offer_observed`, ...).
//! Story 2.2 and later add the remaining typed payload schemas; the store already accepts them.

use answergraph_core::{AppendError, Clock, Envelope, EventStore, FixedClock, NewEvent};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicI64, Ordering};
use std::thread;
use std::time::Duration;

const T0: i64 = 1_790_000_000_000;

fn jsonl(store: &EventStore) -> String {
    store
        .dump_jsonl()
        .unwrap()
        .lines()
        .map(|line| {
            let mut value: Value = serde_json::from_str(line).unwrap();
            if let Some(object) = value.as_object_mut() {
                object.remove("id");
            }
            serde_json::to_string(&value).unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn snapshot_event() -> NewEvent {
    NewEvent::new(
        "snapshot_retrieved",
        json!({
            "snapshot_id": "s1",
            "url": "https://camera.example/spec",
            "publisher": "camera.example",
            "origin_cluster": "camera.example",
            "content_hash": "sha256:abc",
            "retrieved_at": "2026-11-29T12:00:00Z",
            "rights": "excerpt_only"
        }),
    )
}

fn award(points: i64) -> NewEvent {
    NewEvent::new(
        "points_awarded",
        json!({
            "actor_ref": "usr_1",
            "claim_id": "c1",
            "decision_id": "d1",
            "points": points,
            "reason": "new_claim"
        }),
    )
}

fn evidence_linked(snapshot: &str) -> NewEvent {
    NewEvent::new(
        "evidence_linked",
        json!({
            "claim_id": "c1",
            "snapshot_id": snapshot,
            "relation": "support",
            "excerpt": "Battery: 12 h",
            "start": 0,
            "end": 12,
            "origin_cluster": snapshot
        }),
    )
}

fn claim_observed() -> NewEvent {
    NewEvent::new(
        "claim_observed",
        json!({
            "claim_id": "c1",
            "subject": "camera-1",
            "predicate": "battery_life_hours",
            "value": 12,
            "unit": "h",
            "qualifiers": {}
        }),
    )
}

fn claim_assertion() -> NewEvent {
    NewEvent::new(
        "claim_observed",
        json!({
            "claim_id": "c1",
            "subject": "camera-1",
            "predicate": "max_video_resolution",
            "value": 4,
            "unit": "K",
            "qualifiers": {},
            "assertion": { "key": "camera-1|max_video_resolution", "state": "sourced" }
        }),
    )
}

fn assert_group(store: &EventStore, key: &str) {
    store
        .append(
            "claims/claim/c1",
            Some(0),
            vec![
                claim_observed(),
                NewEvent::new(
                    "evidence_linked",
                    json!({
                        "claim_id": "c1",
                        "snapshot_id": "s1",
                        "relation": "support",
                        "excerpt": "0.5 in",
                        "start": 10,
                        "end": 16,
                        "origin_cluster": "camera.example"
                    }),
                ),
            ],
            &format!("claim:{key}"),
        )
        .unwrap();
}

fn compensation(store: &EventStore, expected: i64) -> Result<Vec<Envelope>, AppendError> {
    store.append(
        "contributions/usr_1",
        Some(expected),
        vec![NewEvent::new(
            "points_revoked",
            json!({
                "actor_ref": "usr_1",
                "award_id": "ev-0",
                "reason": "duplicate_claim",
                "compensates": "ev-0"
            }),
        )],
        "revoke:ev-0",
    )
}

fn append_fails(store: &EventStore, key: &str) -> bool {
    store
        .append(
            "contributions/usr_1",
            Some(1),
            vec![NewEvent::new(
                "points_revoked",
                json!({ "actor_ref": "usr_1", "award_id": "ev-0", "reason": "duplicate_claim", "compensates": "ev-0" }),
            )],
            key,
        )
        .is_err()
}

struct SequencedClock(AtomicI64);

impl Clock for SequencedClock {
    fn now_ms(&self) -> i64 {
        T0 + self.0.fetch_add(1, Ordering::SeqCst)
    }
}

#[test]
fn assigns_strictly_increasing_seq_across_appends() {
    let store = EventStore::open_in_memory().unwrap();
    let first = store
        .append(
            "claims/claim/c1",
            None,
            vec![claim_observed(), evidence_linked("s1")],
            "a",
        )
        .unwrap();
    let second = store
        .append("claims/claim/c1", Some(2), vec![evidence_linked("s2")], "b")
        .unwrap();
    let third = store
        .append("contributions/usr_1", None, vec![award(10)], "c")
        .unwrap();
    assert_eq!(first.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(second.iter().map(|e| e.seq).collect::<Vec<_>>(), [3]);
    assert_eq!(third.iter().map(|e| e.seq).collect::<Vec<_>>(), [4]);
    assert_eq!(first[0].stream_rev, 1);
    assert_eq!(first[1].stream_rev, 2);
    assert_eq!(second[0].stream_rev, 3);
    assert_eq!(third[0].stream_rev, 1);
    let all = store.read_all().unwrap();
    assert_eq!(all.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2, 3, 4]);
}

#[test]
fn a_retried_append_with_the_same_idem_key_returns_the_original_events_and_writes_no_rows() {
    let store = EventStore::open_in_memory().unwrap();
    let key = "request-42";
    let request = || vec![claim_observed(), evidence_linked("s1")];
    let first = store
        .append("claims/claim/c1", Some(0), request(), key)
        .unwrap();
    let before = jsonl(&store);
    let events_before = store.claim_count().unwrap();
    // A client that lost the response retries the same request; the store reports the stored outcome.
    let retried = match store.append("claims/claim/c1", Some(0), request(), key) {
        Ok(events) | Err(AppendError::Replayed(events)) => events,
        Err(other) => panic!("unexpected {other:?}"),
    };
    let events_after = store.claim_count().unwrap();
    assert_eq!(first, retried);
    assert_eq!(events_before, events_after);
    assert_eq!(before, jsonl(&store));
}

#[test]
fn reusing_an_idem_key_for_a_different_command_payload_conflicts_without_changing_events_or_projections()
 {
    let store = EventStore::open_in_memory().unwrap();
    let admitted = store
        .append("claims/claim/c1", Some(0), vec![claim_observed()], "key-1")
        .unwrap();
    assert_eq!(admitted.len(), 1);
    let events = jsonl(&store);
    let error = store
        .append("claims/claim/c1", Some(1), vec![claim_observed()], "key-1")
        .unwrap_err();
    assert!(
        matches!(error, AppendError::IdempotencyConflict { .. }),
        "{error:?}"
    );
    assert_eq!(events, jsonl(&store));
    assert_eq!(store.claim_count().unwrap(), 1);
}

#[test]
fn update_and_delete_on_events_raise() {
    let store = EventStore::open_in_memory().unwrap();
    store
        .append("claims/claim/c1", None, vec![claim_observed()], "k")
        .unwrap();
    assert!(
        store
            .execute_arbitrary("UPDATE events SET type = 'claim_observed'")
            .is_err()
    );
    assert!(store.execute_arbitrary("DELETE FROM events").is_err());
    assert_eq!(store.read_all().unwrap().len(), 1);
}

#[test]
fn a_multi_event_append_that_fails_validation_on_event_2_writes_nothing() {
    let store = EventStore::open_in_memory().unwrap();
    let bad = NewEvent::new(
        "points_awarded",
        json!({ "actor_ref": "usr_1", "claim_id": "c2", "decision_id": "d1", "points": -5, "reason": "new_claim" }),
    );
    let error = store
        .append(
            "claims/claim/c2",
            Some(0),
            vec![claim_observed(), bad],
            "batch-1",
        )
        .unwrap_err();
    assert!(
        matches!(error, AppendError::Schema { index: 1, .. }),
        "{error:?}"
    );
    assert!(store.read_all().unwrap().is_empty());
    // The failed command left no idempotency record behind: the same key may be retried with a valid command.
    store
        .append(
            "claims/claim/c2",
            Some(0),
            vec![claim_observed()],
            "batch-1",
        )
        .unwrap();
    assert_eq!(store.read_all().unwrap().len(), 1);
}

#[test]
fn rejects_a_payload_that_violates_its_types_schema_and_stores_schema_version_on_valid_ones() {
    let store = EventStore::open_in_memory().unwrap();
    let missing_actor = NewEvent::new(
        "points_awarded",
        json!({ "claim_id": "c1", "decision_id": "d1", "points": 10, "reason": "new_claim" }),
    );
    let error = store
        .append("contributions/usr_1", None, vec![missing_actor], "bad")
        .unwrap_err();
    assert!(matches!(error, AppendError::Schema { .. }), "{error:?}");
    let negative = NewEvent::new(
        "points_awarded",
        json!({ "actor_ref": "usr_1", "claim_id": "c1", "decision_id": "d1", "points": -5, "reason": "new_claim" }),
    );
    assert!(
        store
            .append("contributions/usr_1", None, vec![negative], "neg")
            .is_err()
    );
    let unknown_type = NewEvent::new("claim_fabricated", json!({}));
    assert!(
        store
            .append("claims/claim/c1", None, vec![unknown_type], "unknown")
            .is_err()
    );
    assert!(store.read_all().unwrap().is_empty());

    store
        .append(
            "contributions/usr_1",
            None,
            vec![award(10), snapshot_event()],
            "ok",
        )
        .unwrap();
    let all = store.read_all().unwrap();
    assert_eq!(
        all.iter().map(|e| e.schema_version).collect::<Vec<_>>(),
        [1, 1]
    );
    assert_eq!(all[0].event_type, "points_awarded");
    assert_eq!(&all[0].payload, award(10).payload());
}

#[test]
fn research_sources_must_stay_unverified_https_leads_with_a_known_status() {
    let store = EventStore::open_in_memory().unwrap();
    let source = |url: &str, unverified: bool| {
        json!({
            "source_id": "src-1", "kind": "product_evidence", "query": "cordless vacuum review",
            "title": "A lead", "url": url, "excerpt": "Snippet.", "observed_at": "2026-11-30T08:00:00Z",
            "unverified": unverified, "synthetic": true
        })
    };
    let event = |status: &str, source: Value| {
        NewEvent::new(
            "exploration_sources_retrieved",
            json!({
                "exploration_id": "explore-1", "research_version": 1, "status": status,
                "synthetic": true, "created_at": "2026-11-30T08:00:00Z",
                "queries": [], "sources": [source], "errors": [],
                "limits": {"max_search_requests": 2}, "search_requests": 1
            }),
        )
    };
    for bad in [
        event("complete", source("http://example.com/lead", true)),
        event("complete", source("https://example.com/lead", false)),
        event("done", source("https://example.com/lead", true)),
    ] {
        let error = store
            .append("exploration:explore-1", None, vec![bad], "bad")
            .unwrap_err();
        assert!(matches!(error, AppendError::Schema { .. }), "{error:?}");
    }
    assert!(store.read_all().unwrap().is_empty());
    store
        .append(
            "exploration:explore-1",
            None,
            vec![event("complete", source("https://example.com/lead", true))],
            "ok",
        )
        .unwrap();
    assert_eq!(store.read_all().unwrap().len(), 1);
}

#[test]
fn read_all_returns_events_in_seq_order_with_the_injected_clocks_timestamps() {
    let store = EventStore::open_in_memory_with_clock(Box::new(FixedClock::new(T0))).unwrap();
    store
        .append(
            "claims/claim/c1",
            None,
            vec![claim_observed(), evidence_linked("s1")],
            "a",
        )
        .unwrap();
    let events = store.read_all().unwrap();
    assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2]);
    assert!(events.iter().all(|e| e.ts_ms == T0));
    // One clock reading per command: both events of an append share its timestamp, the next command moves on.
    let sequenced =
        EventStore::open_in_memory_with_clock(Box::new(SequencedClock(AtomicI64::new(0)))).unwrap();
    let written = sequenced
        .append(
            "claims/claim/c1",
            None,
            vec![claim_observed(), evidence_linked("s1")],
            "a",
        )
        .unwrap();
    assert_eq!(
        written.iter().map(|e| e.ts_ms).collect::<Vec<_>>(),
        [T0, T0]
    );
    let next = sequenced
        .append("claims/claim/c1", Some(2), vec![evidence_linked("s2")], "b")
        .unwrap();
    assert_eq!(next[0].ts_ms, T0 + 1);
}

#[test]
fn serializes_concurrent_appends_into_one_monotonic_sequence() {
    const WRITERS: i64 = 8;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.db");
    EventStore::open(&path).unwrap();
    let mut threads = Vec::new();
    for writer in 0..WRITERS {
        let path = path.clone();
        threads.push(thread::spawn(move || {
            let store = EventStore::open(&path).unwrap();
            // Hold the store's writer for 250 ms, so the other writers queue behind it.
            let mut held = store.hold_writer();
            held.hold_for(Duration::from_millis(250));
            let result = held.append(
                &format!("contributions/usr_{writer}"),
                None,
                vec![award(writer + 1)],
                &format!("writer-{writer}"),
            );
            drop(held);
            result.unwrap().remove(0).seq
        }));
    }
    let mut seqs: Vec<i64> = threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    seqs.sort_unstable();
    assert_eq!(
        seqs,
        (1..=WRITERS).collect::<Vec<_>>(),
        "every single-event append got its own sequence position"
    );
    let store = EventStore::open(&path).unwrap();
    assert_eq!(store.read_all().unwrap().len() as i64, WRITERS);
}

#[test]
fn actor_is_a_pseudonymous_id_and_a_payload_containing_an_email_field_is_rejected() {
    let store = EventStore::open_in_memory().unwrap();
    let email_actor = NewEvent::new(
        "points_awarded",
        json!({ "actor_ref": "alice@example.com", "claim_id": "c1", "decision_id": "d1", "points": 10, "reason": "new_claim" }),
    );
    assert!(matches!(
        store
            .append("contributions/x", None, vec![email_actor], "e1")
            .unwrap_err(),
        AppendError::Privacy { .. }
    ));
    let email_field = NewEvent::new(
        "points_awarded",
        json!({ "actor_ref": "usr_1", "claim_id": "c1", "decision_id": "d1", "points": 10, "reason": "new_claim", "email": "a@example.com" }),
    );
    assert!(matches!(
        store
            .append("contributions/x", None, vec![email_field], "e2")
            .unwrap_err(),
        AppendError::Privacy { .. }
    ));
    let nested = NewEvent::new(
        "guide_created",
        json!({ "guide_id": "g1", "requested_by": "usr_1", "constraints": { "contact": "a@example.com" } }),
    );
    assert!(matches!(
        store
            .append("guides/g1", None, vec![nested], "e3")
            .unwrap_err(),
        AppendError::Privacy { .. }
    ));
    // The display name lives in a private row, never in an event; a repeat keeps the first name.
    assert_eq!(
        store.private_display_name("usr_1", "Alice").unwrap(),
        "Alice"
    );
    assert_eq!(
        store.private_display_name("usr_1", "Alicia").unwrap(),
        "Alice"
    );
    // Private details belong in this table: an address here is expected, unlike in a payload.
    assert_eq!(
        store
            .private_display_name("usr_2", "a@example.com")
            .unwrap(),
        "a@example.com"
    );
    assert_eq!(store.private_actor_count().unwrap(), 2);
    store
        .append("contributions/usr_1", None, vec![award(10)], "ok")
        .unwrap();
    assert_eq!(
        store.read_all().unwrap()[0].actor_ref.as_deref(),
        Some("usr_1")
    );
}

#[test]
fn two_writers_with_the_same_expected_revision_cannot_both_commit_conflicting_corrections() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.db");
    EventStore::open(&path).unwrap();
    let mut threads = Vec::new();
    for correction in ["revert", "confirm"] {
        let path = path.clone();
        threads.push(thread::spawn(move || {
            let store = EventStore::open(&path).unwrap();
            // Both writers read the same expected revision; the store's lock decides which one commits first.
            let mut held = store.hold_writer();
            let actual = store.stream_len("claims/claim/c1").unwrap();
            held.hold_for(Duration::from_millis(250));
            let result = held.append(
                "claims/claim/c1",
                Some(actual),
                vec![NewEvent::new(
                    "claim_observed",
                    json!({ "claim_id": format!("{correction}-observation"), "subject": "camera-1", "predicate": "battery_life_hours", "value": 12, "unit": "h", "correction": correction }),
                )],
                correction,
            );
            drop(held);
            result
        }));
    }
    let results = threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    let conflict = results.into_iter().find(|result| result.is_err()).unwrap();
    assert!(
        matches!(
            conflict,
            Err(AppendError::Conflict {
                expected: Some(0),
                actual: 1
            })
        ),
        "{conflict:?}"
    );
    let store = EventStore::open(&path).unwrap();
    assert_eq!(store.stream_len("claims/claim/c1").unwrap(), 1);
    // The loser's idempotency key was never consumed: it can retry once the stream allows it.
    let winner = store.read_all().unwrap().remove(0).payload["correction"]
        .as_str()
        .unwrap()
        .to_owned();
    let loser = ["revert", "confirm"]
        .into_iter()
        .find(|name| *name != winner)
        .unwrap();
    store
        .append("claims/claim/c1", Some(1), vec![claim_observed()], loser)
        .unwrap();
}

#[test]
fn failure_after_projection_updates_rolls_back_both_events_and_projections() {
    let store = EventStore::open_in_memory().unwrap();
    store
        .append("contributions/usr_1", Some(0), vec![award(10)], "award")
        .unwrap();
    assert_group(&store, "first origin");
    let events = jsonl(&store);
    let claims = store.projection_hash().unwrap();
    // The trigger fires when the projection rewrites its tables, after the event insert: the transaction is dirty.
    let flag = "CREATE TRIGGER projection_rejected BEFORE INSERT ON claims BEGIN SELECT RAISE(ABORT, 'projection rejected'); END";
    store.execute_arbitrary(flag).unwrap();
    assert!(compensation(&store, 1).is_err());
    assert_eq!(events, jsonl(&store));
    assert_eq!(claims, store.projection_hash().unwrap());
    assert_eq!(store.claim_count().unwrap(), 1);
    assert!(append_fails(&store, "retry"));
    assert_eq!(store.read_all().unwrap().len(), 3);
}

#[test]
fn a_compensating_event_restores_the_selected_assertion_without_deleting_the_old_observation() {
    let store = EventStore::open_in_memory().unwrap();
    store
        .append("claims/claim/c1", Some(0), vec![claim_assertion()], "c1")
        .unwrap();
    let selected = store
        .append(
            "claims/claim/c1",
            Some(1),
            vec![NewEvent::new(
                "claim_observed",
                json!({ "claim_id": "c2", "subject": "camera-1", "predicate": "max_video_resolution", "value": 6, "unit": "K", "qualifiers": {}, "assertion": { "key": "camera-1|max_video_resolution", "state": "sourced" } }),
            )],
            "c2",
        )
        .unwrap();
    assert_eq!(
        store
            .selected_assertion("camera-1|max_video_resolution")
            .unwrap()["claim_id"],
        json!("c2")
    );
    store
        .append(
            "claims/claim/c1",
            Some(2),
            vec![NewEvent::new(
                "claim_assertion_reverted",
                json!({ "assertion_key": "camera-1|max_video_resolution", "claim_id": "c1", "compensates": selected[0].id }),
            )],
            "revert-c2",
        )
        .unwrap();
    assert_eq!(
        store
            .selected_assertion("camera-1|max_video_resolution")
            .unwrap()["claim_id"],
        json!("c1")
    );
    assert_eq!(
        store.claim_count().unwrap(),
        2,
        "the superseded observation stays in history"
    );
}

#[test]
fn replayed_projections_ignore_per_connection_sql_settings() {
    // A projection whose result depends on a session pragma replays differently on a fresh
    // connection unless replay applies the same pragmas the writer used.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.db");
    let store = EventStore::open(&path).unwrap();
    store.set_recursive_triggers(true).unwrap();
    store
        .append(
            "claims/claim/c1",
            Some(0),
            vec![NewEvent::new(
                "claim_observed",
                json!({ "claim_id": "c1", "subject": "camera-1", "predicate": "battery_life_hours", "value": 12, "unit": "h", "assertion": { "key": "camera-1|battery_life_hours", "state": "sourced" } }),
            )],
            "c1",
        )
        .unwrap();
    let ordered = store.claim_count().unwrap();
    let counts = store.count_with_and_without_recursive_triggers().unwrap();
    assert_eq!(counts.0, ordered);
    // The two counts agree because the projection only reads tables; the fixture must show they could differ.
    assert_eq!(
        counts.1, ordered,
        "the projection is independent of session pragmas"
    );
    let watermark = store.high_watermark();
    let hash = store.projection_hash().unwrap();
    let replayed = store.replay_to(watermark).unwrap();
    assert_eq!(replayed.hash, hash);
    assert_eq!(replayed.watermark, watermark);
}

#[test]
fn replay_at_a_recorded_watermark_yields_the_same_projection_hash_with_zero_provider_calls() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.db");
    let recorded = {
        let store = EventStore::open_with_clock(&path, Box::new(FixedClock::new(T0))).unwrap();
        // Each claim group owns its stream; a second group is a second stream and a new observation.
        store
            .append("claims/claim/c2", Some(0), vec![NewEvent::new("claim_observed", json!({ "claim_id": "c2", "subject": "camera-2", "predicate": "battery_life_hours", "value": 11, "unit": "h" }))], "a")
            .unwrap();
        assert_group(&store, "second origin");
        store
            .append("contributions/usr_1", None, vec![award(10)], "b")
            .unwrap();
        let watermark = store.high_watermark();
        let recorded = (watermark, store.projection_hash().unwrap());
        store
            .append("claims/claim/c3", Some(0), vec![NewEvent::new("claim_observed", json!({ "claim_id": "c3", "subject": "camera-2", "predicate": "weight_g", "value": 500, "unit": "g" }))], "later")
            .unwrap();
        recorded
    };
    let (watermark, hash) = recorded;
    assert_eq!(watermark, 4);
    let later = EventStore::open(&path).unwrap();
    // The wall clock moves on and the online projection keeps folding the later event.
    let moved =
        EventStore::open_with_clock(&path, Box::new(FixedClock::new(T0 + 86_400_000))).unwrap();
    assert_ne!(later.projection_hash().unwrap(), hash);
    let replay = later.replay_to(watermark).unwrap();
    assert_eq!(replay.hash, hash);
    assert_eq!(replay.hash, moved.replay_to(watermark).unwrap().hash);
    assert_eq!(later.provider_calls(), 0);
}

#[test]
fn a_retry_is_answered_before_payload_rules_are_reapplied() {
    // A command that was valid when stored replays even if a later payload rule would now reject it:
    // the store reports what it holds, not today's opinion of the request.
    let store = EventStore::open_in_memory().unwrap();
    let original = NewEvent::new(
        "claim_observed",
        json!({ "claim_id": "c1", "subject": "camera-1", "predicate": "battery_life_hours", "value": 12, "unit": "h" }),
    );
    let stored = store
        .append(
            "claims/claim/c1",
            Some(0),
            vec![original.clone()],
            "retry-1",
        )
        .unwrap();
    assert!(
        matches!(store.append("claims/claim/c1", Some(0), vec![original], "retry-1"), Err(AppendError::Replayed(events)) if events == stored)
    );
}

#[test]
fn a_conflict_reports_an_empty_expectation_distinctly() {
    let store = EventStore::open_in_memory().unwrap();
    store
        .append("claims/claim/c1", None, vec![claim_observed()], "first")
        .unwrap();
    // A new observation, so the expected-revision check is what rejects this command.
    let other = NewEvent::new(
        "claim_observed",
        json!({ "claim_id": "c2", "subject": "camera-1", "predicate": "battery_life_hours", "value": 13, "unit": "h" }),
    );
    let error = store
        .append("claims/claim/c1", None, vec![other], "second")
        .unwrap_err();
    assert!(
        matches!(
            error,
            AppendError::Conflict {
                expected: None,
                actual: 1
            }
        ),
        "{error:?}"
    );
    assert!(error.to_string().contains("expected empty"), "{error}");
}

#[test]
fn personal_data_is_recognized_by_name_variant_or_value_wherever_it_appears() {
    let store = EventStore::open_in_memory().unwrap();
    let rejected = |payload: Value| {
        let event = NewEvent::new("guide_created", payload);
        matches!(
            store
                .append("guides/g", None, vec![event], "p")
                .unwrap_err(),
            AppendError::Privacy { .. }
        )
    };
    assert!(
        rejected(
            json!({ "guide_id": "g1", "requested_by": "usr_1", "constraints": { "Reviewer-Name": "Jane Doe" } })
        ),
        "hyphenated name"
    );
    assert!(
        rejected(
            json!({ "guide_id": "g1", "requested_by": "usr_1", "constraints": { "e-mail": "a@b.co" } })
        ),
        "hyphenated e-mail"
    );
    assert!(
        rejected(
            json!({ "guide_id": "g1", "requested_by": "usr_1", "constraints": { "notes": "ask Jane.Doe@example.com" } })
        ),
        "an address in free text"
    );
    assert!(
        rejected(json!({ "guide_id": "g1", "requested_by": "alice@example.com" })),
        "an address as requester"
    );
    let evidence = NewEvent::new(
        "evidence_linked",
        json!({ "claim_id": "c1", "snapshot_id": "s1", "relation": "support", "excerpt": "Contact Jane.Doe@example.com", "start": 0, "end": 30, "origin_cluster": "camera.example" }),
    );
    assert!(
        matches!(
            store
                .append("claims/claim/c1", None, vec![evidence], "excerpt")
                .unwrap_err(),
            AppendError::Privacy { .. }
        ),
        "an address in an excerpt"
    );
    // A public URL with a product path is not personal data.
    assert!(store.append("claims/claim/c1", None, vec![NewEvent::new("snapshot_retrieved", json!({ "snapshot_id": "s1", "url": "https://camera.example/spec", "publisher": "camera.example", "origin_cluster": "camera.example", "content_hash": "sha256:abc", "retrieved_at": "2026-11-29T12:00:00Z", "rights": "excerpt_only" }))], "url").is_ok());
}

#[test]
fn the_contribution_ledger_carries_no_actor_reference_so_redaction_never_changes_replay() {
    let store = EventStore::open_in_memory().unwrap();
    store
        .append("contributions/usr_1", None, vec![award(10)], "award")
        .unwrap();
    let before = store.replay_to(store.high_watermark()).unwrap().hash;
    store.private_display_name("usr_1", "Alice").unwrap();
    store.redact_private_identity("usr_1").unwrap();
    assert_eq!(
        store.replay_to(store.high_watermark()).unwrap().hash,
        before
    );
    assert_eq!(store.private_actor_count().unwrap(), 0);
    let dump = store.dump_jsonl().unwrap();
    assert!(
        !dump.contains("Alice"),
        "the private name never reaches the log"
    );
}

#[test]
fn a_reused_observation_id_is_rejected_and_the_original_survives() {
    let store = EventStore::open_in_memory().unwrap();
    let observed = |value: i64| {
        NewEvent::new(
            "claim_observed",
            json!({ "claim_id": "c1", "subject": "camera-1", "predicate": "battery_life_hours", "value": value, "unit": "h" }),
        )
    };
    store
        .append("claims/claim/c1", Some(0), vec![observed(493)], "first")
        .unwrap();
    let before = (jsonl(&store), store.projection_hash().unwrap());
    // A different command re-observing c1 must not silently overwrite the immutable observation.
    let error = store
        .append("claims/claim/c1", Some(1), vec![observed(449)], "second")
        .unwrap_err();
    assert!(matches!(error, AppendError::Schema { .. }), "{error:?}");
    assert_eq!(
        jsonl(&store),
        before.0,
        "no event from the conflicting batch is stored"
    );
    assert_eq!(
        store.projection_hash().unwrap(),
        before.1,
        "the projection keeps the original value"
    );
    let stored = store.read_all().unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].payload["value"], 493);
    // The key was not consumed: a valid command with the same key succeeds once it names a new observation.
    let other = NewEvent::new(
        "claim_observed",
        json!({ "claim_id": "c2", "subject": "camera-1", "predicate": "battery_life_hours", "value": 493, "unit": "h" }),
    );
    store
        .append("claims/claim/c1", Some(1), vec![other], "second")
        .unwrap();
    // The same rule applies inside one batch.
    let batch = store
        .append("claims/claim/c2", Some(0), vec![
            NewEvent::new("claim_observed", json!({ "claim_id": "c9", "subject": "camera-1", "predicate": "battery_life_hours", "value": 1, "unit": "h" })),
            NewEvent::new("claim_observed", json!({ "claim_id": "c9", "subject": "camera-1", "predicate": "battery_life_hours", "value": 2, "unit": "h" })),
        ], "batch")
        .unwrap_err();
    assert!(
        matches!(batch, AppendError::Schema { index: 1, .. }),
        "{batch:?}"
    );
    assert!(
        store
            .read_all()
            .unwrap()
            .iter()
            .all(|event| event.payload["claim_id"] != "c9")
    );
}

#[test]
fn an_idempotency_key_may_contain_the_identity_delimiter() {
    let store = EventStore::open_in_memory().unwrap();
    let events = store
        .append(
            "claims/claim/c1",
            Some(0),
            vec![claim_observed()],
            "key#part",
        )
        .unwrap();
    assert_eq!(events[0].id, "key#part#0");
    let directory = tempfile::tempdir().unwrap();
    let copy = directory.path().join("copy.db");
    EventStore::restore_from_jsonl(&copy, &store.dump_jsonl().unwrap()).unwrap();
    let restored = EventStore::open(&copy).unwrap();
    assert_eq!(
        restored.projection_hash().unwrap(),
        store.projection_hash().unwrap()
    );
    assert_eq!(restored.dump_jsonl().unwrap(), store.dump_jsonl().unwrap());
    // The restored command is still idempotent under the same key and request.
    assert!(
        matches!(restored.append("claims/claim/c1", Some(0), vec![claim_observed()], "key#part"), Err(AppendError::Replayed(events)) if events.len() == 1)
    );
}

#[test]
fn reverting_an_assertion_restores_the_original_claims_qualifiers() {
    let store = EventStore::open_in_memory().unwrap();
    let observation = |claim_id: &str, value: i64, includes_battery: bool| {
        NewEvent::new(
            "claim_observed",
            json!({
                "claim_id": claim_id,
                "subject": "camera-1",
                "predicate": "battery_life_hours",
                "value": value,
                "unit": "h",
                "qualifiers": { "includes_battery": includes_battery },
                "assertion": { "key": "camera-1|battery_life_hours", "state": "sourced" },
            }),
        )
    };
    store
        .append(
            "claims/claim/original",
            Some(0),
            vec![observation("original", 12, true)],
            "original",
        )
        .unwrap();
    store
        .append(
            "claims/claim/replacement",
            Some(0),
            vec![observation("replacement", 12, false)],
            "replacement",
        )
        .unwrap();
    let selected = store
        .selected_assertion("camera-1|battery_life_hours")
        .unwrap();
    assert_eq!(selected["claim_id"], "replacement");
    assert_eq!(selected["qualifiers"]["includes_battery"], false);
    store
        .append(
            "claims/claim/revert",
            Some(0),
            vec![NewEvent::new("claim_assertion_reverted", json!({ "assertion_key": "camera-1|battery_life_hours", "claim_id": "original", "compensates": "replacement#0" }))],
            "revert",
        )
        .unwrap();
    let selected = store
        .selected_assertion("camera-1|battery_life_hours")
        .unwrap();
    assert_eq!(selected["claim_id"], "original");
    assert_eq!(
        selected["qualifiers"]["includes_battery"], true,
        "the original's qualifiers come back"
    );
    // The online projection and replay agree after the compensation.
    assert_eq!(
        store.projection_hash().unwrap(),
        store.replay_to(store.high_watermark()).unwrap().hash
    );
}

#[test]
fn a_failing_content_marker_rolls_the_whole_batch_back() {
    // A file-backed store, so a second connection can make the marker write fail after the batch
    // has been written: events and marker must still commit together or not at all.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("store.db");
    let store = EventStore::open_with_clock(&path, Box::new(FixedClock::new(T0))).unwrap();
    {
        let other = rusqlite::Connection::open(&path).unwrap();
        other
            .execute_batch(
                "CREATE TRIGGER reject_marker BEFORE INSERT ON content_markers
                 BEGIN SELECT RAISE(ABORT, 'marker refused'); END;",
            )
            .unwrap();
    }
    let before = store.dump_jsonl().unwrap();
    let outcome = store.append_content(
        "extraction:s1",
        vec![snapshot_event()],
        "fixture-marker-failure",
        "sha256:marker-failure",
    );
    assert!(
        matches!(outcome, Err(AppendError::Store(_))),
        "the marker failure is reported: {outcome:?}"
    );
    assert_eq!(
        store.dump_jsonl().unwrap(),
        before,
        "no event is committed when the marker cannot be"
    );
    assert_eq!(store.claim_count().unwrap(), 0);
    assert!(
        !store
            .content_processed("extraction:s1", "sha256:marker-failure")
            .unwrap(),
        "no marker is recorded"
    );

    // With the trigger gone the same command succeeds, proving the batch was never half-written.
    {
        let other = rusqlite::Connection::open(&path).unwrap();
        other.execute_batch("DROP TRIGGER reject_marker").unwrap();
    }
    let written = store
        .append_content(
            "extraction:s1",
            vec![snapshot_event()],
            "fixture-marker-failure",
            "sha256:marker-failure",
        )
        .expect("the retry writes the batch and its marker");
    assert_eq!(written.len(), 1);
    assert!(
        store
            .content_processed("extraction:s1", "sha256:marker-failure")
            .unwrap(),
        "the marker is recorded with the batch"
    );
}
