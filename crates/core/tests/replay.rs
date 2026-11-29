//! Story 1.2: replay, restore and the replay hash as a property test.
//! Every expectation here is folded from the events by test-owned code; the store's own hash is
//! only ever compared against those folds, never reused as an expected value.

use answergraph_core::{EventStore, NewEvent, hash_json};
use proptest::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Immutable observations by claim id: a claim's identity is its observation, not the assertion it backs.
fn claims(store: &EventStore) -> BTreeMap<String, Value> {
    let mut claims = BTreeMap::new();
    for event in store
        .read_all()
        .unwrap()
        .iter()
        .filter(|event| event.event_type == "claim_observed")
    {
        let key = event.payload["claim_id"].as_str().unwrap().to_owned();
        claims.insert(key, json!({ "subject": event.payload["subject"], "predicate": event.payload["predicate"], "value": event.payload["value"], "unit": event.payload.get("unit").cloned().unwrap_or(Value::Null), "qualifiers": event.payload.get("qualifiers").cloned().unwrap_or_else(|| json!({})) }));
    }
    claims
}

/// The selected assertion per key: for the last claim observed with that assertion, its claim, value and
/// declared qualifiers (empty when absent). State stays a status input, outside the hash. An observation
/// without an assertion selects nothing.
fn assertions(store: &EventStore) -> BTreeMap<String, Value> {
    let mut assertions = BTreeMap::new();
    for event in store
        .read_all()
        .unwrap()
        .iter()
        .filter(|event| event.event_type == "claim_observed")
    {
        if let Some(assertion) = event.payload.get("assertion") {
            let key = assertion["key"]
                .as_str()
                .unwrap_or_else(|| event.payload["claim_id"].as_str().unwrap())
                .to_owned();
            assertions.insert(key, json!({
                "claim_id": event.payload["claim_id"],
                "value": event.payload["value"],
                "qualifiers": event.payload.get("qualifiers").cloned().unwrap_or_else(|| json!({})),
            }));
        }
    }
    assertions
}

/// The contribution ledger derived only from the events: one entry per stored award event id, settled to
/// zero by every revocation that names it. A revocation's `compensates` is an event id. It carries no actor
/// reference, so redacting a private identity never changes a replay hash.
fn ledger(store: &EventStore) -> BTreeMap<String, Value> {
    let events = store.read_all().unwrap();
    let mut ledger = BTreeMap::new();
    for event in events
        .iter()
        .filter(|event| event.event_type == "points_awarded")
    {
        ledger.insert(event.id.clone(), json!({ "claim_id": event.payload["claim_id"], "decision_id": event.payload["decision_id"], "points": event.payload["points"] }));
    }
    for event in events
        .iter()
        .filter(|event| event.event_type == "points_revoked")
    {
        let award = event.payload["compensates"]
            .as_str()
            .expect("a revocation names the award it compensates");
        let entry = ledger
            .get_mut(award)
            .unwrap_or_else(|| panic!("revocation names {award:?}, which is not a stored award"));
        entry["points"] = json!(0);
    }
    ledger
}

fn list(map: BTreeMap<String, Value>) -> Value {
    Value::Array(
        map.into_iter()
            .map(|(key, value)| json!([key, value]))
            .collect(),
    )
}

/// What replaying these events from empty must produce, ignoring guide dependencies (none here).
fn expected(store: &EventStore) -> Value {
    json!({ "assertions": list(assertions(store)), "claims": list(claims(store)), "contributions": list(ledger(store)), "dependencies": [] })
}

fn write_scripted(store: &EventStore) {
    for (index, subject) in ["camera-a", "camera-b", "camera-c", "camera-d"]
        .iter()
        .enumerate()
    {
        // Four distinct observations of one predicate; each assertion key selects one of them.
        store
            .append(
                &format!("claims/claim/obs-{index}"),
                Some(0),
                vec![NewEvent::new(
                    "claim_observed",
                    json!({ "claim_id": format!("obs-{index}"), "subject": subject, "predicate": "battery_life_hours", "value": 10 + index, "unit": "h", "assertion": { "key": subject, "state": "sourced" } }),
                )],
                &format!("obs-{index}"),
            )
            .unwrap();
    }
    // Award and its revocation are one command, so the revocation can name the award's stable id.
    store
        .append(
            "contributions/usr_1",
            None,
            vec![
                NewEvent::new("points_awarded", json!({ "actor_ref": "usr_1", "claim_id": "c1", "decision_id": "d1", "points": 10, "reason": "new_claim" })),
                NewEvent::new("points_revoked", json!({ "actor_ref": "usr_1", "award_id": "award-1#0", "reason": "duplicate_claim", "compensates": "award-1#0" })),
            ],
            "award-1",
        )
        .unwrap();
}

#[test]
fn replay_applies_the_same_fold_that_produced_the_recorded_hash_and_the_jsonl_writes_back() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.db");
    let store = EventStore::open(&path).unwrap();
    write_scripted(&store);
    assert_eq!(
        ledger(&store)["award-1#0"]["points"],
        0,
        "a revocation settles its award to zero"
    );
    // Four distinct immutable observations; four assertion keys are four selections.
    assert_eq!(claims(&store).len(), 4);
    assert_eq!(assertions(&store).len(), 4);
    assert_eq!(assertions(&store)["camera-a"]["value"], 10);
    let expected = expected(&store);
    let replay = store.replay_to(store.high_watermark()).unwrap().hash;
    assert_eq!(
        replay,
        hash_json(&expected),
        "replay contradicts the events\nexpected {expected}"
    );
    assert_eq!(
        store.projection_hash().unwrap(),
        hash_json(&expected),
        "the online projection contradicts the events"
    );

    let copy = directory.path().join("copy.db");
    EventStore::restore_from_jsonl(&copy, &store.dump_jsonl().unwrap()).unwrap();
    let restored = EventStore::open(&copy).unwrap();
    assert_eq!(
        restored.projection_hash().unwrap(),
        hash_json(&expected),
        "the restored projection contradicts the events"
    );
    assert_eq!(
        restored.replay_to(restored.high_watermark()).unwrap().hash,
        hash_json(&expected)
    );
    assert_eq!(restored.dump_jsonl().unwrap(), store.dump_jsonl().unwrap());
    // claim_count counts stored observations: four.
    assert_eq!(
        restored.claim_count().unwrap(),
        4,
        "four stored observations"
    );
    // A restored store keeps appending after the watermark with the same identities.
    let appended = restored
        .append(
            "contributions/after-restore",
            None,
            vec![NewEvent::new("points_awarded", json!({ "actor_ref": "usr_1", "claim_id": "c1", "decision_id": "d2", "points": 25, "reason": "correction" }))],
            "after-restore",
        )
        .unwrap();
    assert_eq!(
        appended[0].seq, 7,
        "the restored store continues after its six restored events"
    );
    assert_eq!(ledger(&restored)["after-restore#0"]["points"], 25);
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
        assert!(
            store.execute_arbitrary(sql).is_err(),
            "append-only history accepted: {sql}"
        );
    }
    assert_eq!(store.read_all().unwrap().len(), 6);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Random interleavings of observations and awards: replay, the online projection and a fresh
    /// restore must all agree with the test-owned fold, at any time and in any order.
    #[test]
    fn replay_hash_depends_on_event_order_not_on_time_or_insertion_accidents(
        appends in proptest::collection::vec((any::<bool>(), 0i64..4i64, 1i64..97i64), 1..8),
    ) {
        let store = EventStore::open_in_memory().unwrap();
        // Proptest may repeat an identical case; each repeat is a fresh command, never an idempotent retry.
        // A per-run id keeps keys distinct even when proptest reruns the same shrinking input.
        let case = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        // One stream per append: revisions are the contract of their own test, not what this property varies.
        let mut claim_keys = std::collections::BTreeSet::new();
        let mut selection = BTreeMap::<String, i64>::new();
        let mut awarded = Vec::<(i64, String)>::new();
        for (index, (is_claim, subject, value)) in appends.iter().enumerate() {
            let stream = format!("case/{index}");
            if *is_claim {
                // Repeated subjects are the same assertion key; distinct observations still keep distinct claim ids.
                let subject = format!("camera-{subject}");
                let claim_id = format!("claim-{index}");
                store.append(&stream, Some(0), vec![NewEvent::new("claim_observed", json!({ "claim_id": claim_id, "subject": subject, "predicate": "battery_life_hours", "value": value, "unit": "h", "assertion": { "key": subject, "state": "sourced" } }))], &format!("k{case}-{index}")).unwrap();
                claim_keys.insert(claim_id.clone());
                selection.insert(subject, *value);
            } else {
                let decision = format!("d{}", index % 2);
                store.append(&stream, Some(0), vec![NewEvent::new("points_awarded", json!({ "actor_ref": format!("usr_{decision}"), "claim_id": "claim-0", "decision_id": decision, "points": value, "reason": "correction" }))], &format!("k{case}-{index}")).unwrap();
                awarded.push((*value, decision));
            }
        }
        let expected = expected(&store);
        // Every observation survives under its own claim id; selection keeps the last value per assertion key.
        let observed = expected["claims"].as_array().unwrap().iter().map(|row| row[0].as_str().unwrap().to_owned()).collect::<std::collections::BTreeSet<_>>();
        prop_assert_eq!(observed, claim_keys.clone(), "claims");
        let selected = expected["assertions"].as_array().unwrap().iter().map(|row| (row[0].as_str().unwrap().to_owned(), row[1]["value"].as_i64().unwrap())).collect::<BTreeMap<_, _>>();
        prop_assert_eq!(selected, selection.clone(), "selection");
        let mut net = BTreeMap::new();
        for row in expected["contributions"].as_array().unwrap() {
            net.insert(row[0].as_str().unwrap().to_owned(), row[1]["points"].as_i64().unwrap());
        }
        // Every award id is its own entry; proptest may repeat an identical case, so count distinct ids.
        let ids = store.read_all().unwrap().into_iter().filter(|event| event.event_type == "points_awarded").map(|event| event.id).collect::<std::collections::BTreeSet<_>>();
        prop_assert_eq!(net.len(), ids.len(), "one entry per award: entries {:?} ids {:?}", net, ids);
        prop_assert_eq!(net.values().copied().sum::<i64>(), awarded.iter().map(|(points, _)| points).sum::<i64>());
        let replayed = store.replay_to(store.high_watermark()).unwrap();
        prop_assert_eq!(replayed.hash, hash_json(&expected));
        prop_assert_eq!(store.projection_hash().unwrap(), hash_json(&expected));
        let directory = tempfile::tempdir().unwrap();
        let copy = directory.path().join("copy.db");
        EventStore::restore_from_jsonl(&copy, &store.dump_jsonl().unwrap()).unwrap();
        prop_assert_eq!(EventStore::open(&copy).unwrap().projection_hash().unwrap(), hash_json(&expected));
    }
}

#[test]
fn a_dump_is_untrusted_input_for_restore() {
    let store = EventStore::open_in_memory().unwrap();
    store.append("claims/claim/c1", Some(0), vec![NewEvent::new("claim_observed", json!({ "claim_id": "c1", "subject": "camera-1", "predicate": "battery_life_hours", "value": 12, "unit": "h" }))], "k1").unwrap();
    let dump = store.dump_jsonl().unwrap();
    let line: Value = serde_json::from_str(dump.trim()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let restore = |row: Value, name: &str| {
        let text = format!("{}\n", row);
        let path = directory.path().join(format!("{name}.db"));
        EventStore::restore_from_jsonl(&path, &text).map_err(|error| error.0)
    };
    let rejected = |row: Value, name: &str, reason: &str| {
        let error = restore(row, name).expect_err(reason);
        assert!(error.contains(reason), "{reason}: got {error}");
    };
    let with = |field: &str, value: Value| {
        let mut row = line.clone();
        if let Some(name) = field.strip_prefix("payload.") {
            row["payload"][name] = value;
        } else {
            row[field] = value;
        }
        row
    };
    rejected(
        with("payload.email", json!("a@example.com")),
        "email",
        "personal data",
    );
    rejected(
        with("payload.subject", Value::Null),
        "required",
        "\"subject\" must be a non-empty string",
    );
    rejected(
        with("actor_ref", json!("alice@example.com")),
        "actor",
        "actor_ref must come from the payload",
    );
    rejected(with("seq", json!(5)), "gap", "seq must be contiguous");
    rejected(
        with("id", json!("forged#1")),
        "id",
        "must start at position 0",
    );
    assert!(
        restore(with("schema_version", json!(99)), "version").is_ok(),
        "the version is stored as given"
    );
    // A valid dump restores once, into a fresh database, and keeps its command key replayable.
    let path = directory.path().join("good.db");
    EventStore::restore_from_jsonl(&path, &dump).unwrap();
    assert!(
        EventStore::restore_from_jsonl(&path, &dump).is_err(),
        "restore never overwrites a populated database"
    );
    let restored = EventStore::open(&path).unwrap();
    assert_eq!(
        restored.projection_hash().unwrap(),
        store.projection_hash().unwrap()
    );
    assert!(matches!(restored.append("claims/claim/c1", Some(0), vec![NewEvent::new("claim_observed", json!({ "claim_id": "c1", "subject": "camera-1", "predicate": "battery_life_hours", "value": 12, "unit": "h" }))], "k1"), Err(answergraph_core::AppendError::Replayed(_))));
}
