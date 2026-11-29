//! Story 1.2: replay model, byte-for-byte parity, and the replay hash as a property test.
//! The projection shape here is a test-owned stand-in; story 3.3 replays real renderers.

use answergraph_core::{EventStore, NewEvent, hash_json};
use proptest::prelude::*;
use serde_json::{Map, json};

/// A test-owned fold: selected assertion (last observation wins), claim count, award sum.
fn fold(store: &EventStore) -> serde_json::Value {
    let mut assertions = Map::new();
    let mut claims = std::collections::BTreeSet::new();
    let mut awarded = 0;
    for event in store.read_all().unwrap() {
        match event.event_type.as_str() {
            "claim_observed" => {
                claims.insert(event.payload["claim_id"].as_str().unwrap().to_owned());
                if event.payload.get("assertion").is_some() {
                    assertions.insert(event.payload["subject"].as_str().unwrap().to_owned(), event.payload["value"].clone());
                }
            }
            "points_awarded" => awarded += event.payload["points"].as_i64().unwrap(),
            _ => {}
        }
    }
    json!({ "assertions": assertions, "claims": claims.len(), "awarded": awarded })
}

fn write_scripted(store: &EventStore) {
    let subjects = ["camera-a", "camera-b", "camera-c", "camera-d"];
    for (index, subject) in subjects.iter().enumerate() {
        store
            .append(
                "claims/claim/c1",
                None,
                vec![NewEvent::new(
                    "claim_observed",
                    json!({ "claim_id": "c1", "subject": subject, "predicate": "battery_life_hours", "value": 10 + index, "unit": "h", "assertion": { "key": subject, "state": "sourced" } }),
                )],
                &format!("obs-{index}"),
            )
            .unwrap();
    }
    store
        .append("contributions/usr_1", None, vec![NewEvent::new("points_awarded", json!({ "actor_ref": "usr_1", "claim_id": "c1", "decision_id": "d1", "points": 10, "reason": "new_claim" }))], "award-1")
        .unwrap();
    store
        .append("contributions/usr_1", None, vec![NewEvent::new("points_revoked", json!({ "actor_ref": "usr_1", "award_id": "ev-1", "reason": "duplicate_claim", "compensates": "ev-1" }))], "revoke-1")
        .unwrap();
}

#[test]
fn replay_applies_the_same_fold_that_produced_the_recorded_hash_and_the_jsonl_writes_back() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.db");
    let store = EventStore::open(&path).unwrap();
    write_scripted(&store);
    // The stored hash must be a hash of the test-owned fold, not of an internal notion of state.
    assert_eq!(store.projection_hash().unwrap(), hash_json(&fold(&store)));
    assert_eq!(fold(&store)["awarded"], 0);

    let copy = directory.path().join("copy.db");
    EventStore::restore_from_jsonl(&copy, &store.dump_jsonl().unwrap()).unwrap();
    let restored = EventStore::open(&copy).unwrap();
    assert_eq!(restored.projection_hash().unwrap(), store.projection_hash().unwrap());
    assert_eq!(restored.dump_jsonl().unwrap(), store.dump_jsonl().unwrap());
    assert_eq!(restored.claim_count().unwrap(), 4);
    assert_eq!(restored.replay_to(restored.high_watermark()).unwrap().hash, store.projection_hash().unwrap());
    // Restored stores keep appending with fresh sequences after the watermark.
    let appended = restored.append("contributions/usr_1", None, vec![NewEvent::new("points_awarded", json!({ "actor_ref": "usr_1", "claim_id": "c1", "decision_id": "d2", "points": 25, "reason": "correction" }))], "after-restore").unwrap();
    assert_eq!(appended[0].seq, 6);
}

#[test]
fn append_only_history_cannot_be_rewritten() {
    let store = EventStore::open_in_memory().unwrap();
    write_scripted(&store);
    for sql in [
        "UPDATE events SET payload = '{}' WHERE seq = 1",
        "DELETE FROM events WHERE seq = 1",
        "INSERT INTO events (id, cmd_id, type, schema_version, ts_ms, stream, stream_rev, payload) VALUES ('x', 'cmd', 'claims_proposed', 1, 0, 's', 99, '{}')",
        "UPDATE commands SET request_hash = 'x' WHERE id = (SELECT id FROM commands LIMIT 1)",
        "DELETE FROM commands",
    ] {
        assert!(store.execute_arbitrary(sql).is_err(), "append-only history accepted: {sql}");
    }
    assert_eq!(store.read_all().unwrap().len(), 6);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn replay_hash_depends_on_event_order_not_on_time_or_insertion_accidents(
        appends in proptest::collection::vec((any::<bool>(), 1i64..4i64, 100i64..400i64), 1..6),
    ) {
        let store = EventStore::open_in_memory().unwrap();
        let mut expected = std::collections::BTreeMap::<String, i64>::new();
        for (index, (is_claim, subject, value)) in appends.iter().enumerate() {
            if *is_claim {
                let subject = format!("camera-{subject}");
                // Later observations of one subject supersede earlier ones.
                expected.insert(subject.clone(), *value);
                store.append("claims/claim/c1", None, vec![NewEvent::new("claim_observed", json!({ "claim_id": "c1", "subject": subject, "predicate": "battery_life_hours", "value": value, "unit": "h", "assertion": { "key": subject, "state": "sourced" } }))], &format!("k{index}")).unwrap();
            } else {
                let actor = format!("usr_{subject}");
                let card = json!({ "actor_ref": actor, "claim_id": "c1", "decision_id": format!("d{index}"), "points": value - 200, "reason": "correction" });
                store.append("contributions/usr_1", None, vec![NewEvent::new("points_awarded", card)], &format!("k{index}")).unwrap();
            }
        }
        let snapshot = fold(&store);
        prop_assert_eq!(&snapshot["assertions"], &serde_json::to_value(&expected).unwrap());
        let replayed = store.replay_to(store.high_watermark()).unwrap();
        prop_assert_eq!(replayed.hash, hash_json(&snapshot));
        prop_assert_eq!(replayed.hash, store.projection_hash().unwrap());
    }
}
