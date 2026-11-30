use answergraph_core::{AppendError, EventStore, NewEvent, guides, hash_json};
use serde_json::json;
use std::sync::{Arc, Barrier};

#[test]
fn versions_are_immutable_and_latest_and_list_are_saved_views() {
    let store = EventStore::open_in_memory().unwrap();
    assert_eq!(guides::latest(&store, "opaque").unwrap(), None);
    assert!(guides::list(&store).unwrap().is_empty());
    let first = guides::create(&store, "opaque", json!({"ranked": ["a", "b"]}), "create").unwrap();
    assert_eq!(first.version, 1);
    assert_eq!(first.render_hash, hash_json(&first.view));
    let second = guides::revise(
        &store,
        "opaque",
        1,
        json!({"ranked": ["b", "a"]}),
        "authoritative correction",
        Some(json!({"decision_id": "d1"})),
        "revise",
    )
    .unwrap();
    assert_eq!(second.version, 2);
    assert_ne!(second.render_hash, first.render_hash);
    assert_eq!(second.decision, Some(json!({"decision_id": "d1"})));
    assert_eq!(guides::version(&store, "opaque", 1).unwrap(), Some(first));
    assert_eq!(guides::version(&store, "opaque", 3).unwrap(), None);
    assert_eq!(
        guides::latest(&store, "opaque").unwrap(),
        Some(second.clone())
    );
    assert_eq!(guides::list(&store).unwrap(), vec![second]);
    assert!(
        store
            .read_all()
            .unwrap()
            .iter()
            .all(|e| e.stream == "guide:opaque")
    );
    assert!(matches!(
        guides::revise(&store, "opaque", 1, json!({}), "stale", None, "stale"),
        Err(AppendError::Conflict {
            expected: Some(1),
            actual: 2
        })
    ));
}

#[test]
fn retries_replay_original_versions_even_after_later_writes_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("guides.db");
    let (first, second) = {
        let store = EventStore::open(&path).unwrap();
        let first = guides::create(&store, "g", json!({"ranked": [1]}), "create").unwrap();
        let second = guides::revise(
            &store,
            "g",
            1,
            json!({"ranked": [2]}),
            "correction",
            None,
            "revise",
        )
        .unwrap();
        guides::revise(
            &store,
            "g",
            2,
            json!({"ranked": [3]}),
            "later",
            None,
            "later",
        )
        .unwrap();
        (first, second)
    };
    let store = EventStore::open(&path).unwrap();
    assert_eq!(
        guides::create(&store, "g", json!({"ranked": [1]}), "create").unwrap(),
        first
    );
    assert_eq!(
        guides::revise(
            &store,
            "g",
            1,
            json!({"ranked": [2]}),
            "correction",
            None,
            "revise"
        )
        .unwrap(),
        second
    );
    assert!(matches!(
        guides::create(&store, "g", json!({"ranked": [9]}), "create"),
        Err(AppendError::IdempotencyConflict { .. })
    ));
    assert!(matches!(
        guides::revise(
            &store,
            "g",
            1,
            json!({"ranked": [2]}),
            "different",
            None,
            "revise"
        ),
        Err(AppendError::IdempotencyConflict { .. })
    ));
    assert!(matches!(
        guides::create(&store, "g", json!({}), "other-create"),
        Err(AppendError::Conflict { .. })
    ));
    assert_eq!(guides::version(&store, "g", 1).unwrap(), Some(first));
    assert_eq!(guides::latest(&store, "g").unwrap().unwrap().version, 3);
    assert_eq!(store.read_all().unwrap().len(), 3);
}

#[test]
fn concurrent_revisions_have_one_winner() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("guides.db");
    guides::create(&EventStore::open(&path).unwrap(), "g", json!({}), "create").unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let writers: Vec<_> = (0..2)
        .map(|i| {
            let path = path.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let store = EventStore::open(path).unwrap();
                barrier.wait();
                guides::revise(
                    &store,
                    "g",
                    1,
                    json!({"ranked": [i]}),
                    "correction",
                    None,
                    &format!("revision-{i}"),
                )
            })
        })
        .collect();
    let results: Vec<_> = writers.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(
                r,
                Err(AppendError::Conflict {
                    expected: Some(1),
                    actual: 2
                })
            ))
            .count(),
        1
    );
    assert_eq!(EventStore::open(path).unwrap().read_all().unwrap().len(), 2);
}

#[test]
fn invalid_publications_do_not_write() {
    let store = EventStore::open_in_memory().unwrap();
    let valid = json!({"guide_id": "g", "version": 1, "view": {}, "render_hash": hash_json(&json!({})), "reason": "created"});
    for (field, value) in [
        ("guide_id", json!("")),
        ("version", json!(0)),
        ("version", json!(1.5)),
        ("render_hash", json!("wrong")),
        ("reason", json!("")),
    ] {
        let mut payload = valid.clone();
        payload[field] = value;
        assert!(matches!(
            store.append(
                "guide:g",
                Some(0),
                vec![NewEvent::new("guide_version_published", payload)],
                "bad"
            ),
            Err(AppendError::Schema { .. })
        ));
    }
    let mut missing_view = valid;
    missing_view.as_object_mut().unwrap().remove("view");
    assert!(
        store
            .append(
                "guide:g",
                Some(0),
                vec![NewEvent::new("guide_version_published", missing_view)],
                "bad"
            )
            .is_err()
    );
    assert!(guides::revise(&store, "g", 0, json!({}), "not creation", None, "bad").is_err());
    assert!(
        guides::create(
            &store,
            "g",
            json!({"email": "private@example.com"}),
            "private"
        )
        .is_err()
    );
    assert!(store.read_all().unwrap().is_empty());
}
