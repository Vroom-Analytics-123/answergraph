use answergraph_api::{Config, app};
use answergraph_providers::{spend_guard::Ledger, trace::Mode};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

fn application(root: &std::path::Path) -> Router {
    app(Config {
        web: root.join("web"),
        mode: Mode::Fake,
        ledger: Arc::new(Ledger::open(root.join("trace.db")).unwrap()),
        operator_token: Some("test-operator".into()),
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: root.into(),
        clock: Arc::new(|| 1_795_995_600),
    })
}

async fn call(
    app: Router,
    method: &str,
    path: &str,
    body: Value,
    authorized: bool,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if authorized {
        request = request.header("authorization", "Bearer test-operator");
    }
    let response = app
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn public_snapshot_disables_writes_without_disabling_guide_reads() {
    let root = tempfile::tempdir().unwrap();
    let router = app(Config {
        web: root.path().join("web"),
        mode: Mode::Production,
        ledger: Arc::new(Ledger::open(root.path().join("trace.db")).unwrap()),
        operator_token: None,
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: root.path().into(),
        clock: Arc::new(|| 1_795_995_600),
    });
    let (_, status) = call(
        router.clone(),
        "GET",
        "/api/research/status",
        Value::Null,
        false,
    )
    .await;
    assert_eq!(status["writes_available"], false);
    for path in ["/api/build_guide", "/api/propose_challenge"] {
        assert_eq!(
            call(router.clone(), "POST", path, json!({}), true).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        call(
            router,
            "GET",
            "/api/find_guides?query=camera",
            Value::Null,
            false
        )
        .await
        .0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn builds_are_authenticated_durable_and_reused_without_another_model_call() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let input = json!({"intent":"camera for photos, image quality", "skipped":["budget"], "idempotency_key":"build-contract"});
    assert_eq!(
        call(
            app.clone(),
            "POST",
            "/api/build_guide",
            input.clone(),
            false
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, first) = call(app.clone(), "POST", "/api/build_guide", input.clone(), true).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let id = first["guide"]["guide_id"].as_str().unwrap();
    assert_eq!(first["guide"]["version"], 1);
    assert_eq!(first["guide"]["view"]["ember"]["mode"], "synthetic");
    assert_eq!(first["guide"]["view"]["ember"]["purpose"], "extraction");
    assert_eq!(
        first["guide"]["view"]["ranking"]["candidates"][0]["subject_id"], "fujifilm-x-t5-black",
        "{first}"
    );
    let (_, retry) = call(app.clone(), "POST", "/api/build_guide", input, true).await;
    assert_eq!(retry["guide"], first["guide"]);
    assert_eq!(retry["reused"], true);
    let (_, stored) = call(
        application(root.path()),
        "GET",
        &format!("/api/get_guide/{id}/v/1"),
        Value::Null,
        false,
    )
    .await;
    assert_eq!(stored, first["guide"]);
    let (_, compared) = call(
        app,
        "POST",
        "/api/compare_products",
        json!({"guide_id":id,"priority":"video_quality"}),
        false,
    )
    .await;
    assert_eq!(
        compared["ranking"]["candidates"][0]["subject_id"],
        "sony-a6700-body"
    );
    assert_eq!(compared["additional_model_calls"], 0);
}

#[tokio::test]
async fn unsupported_challenge_cannot_publish_or_override_primary_evidence() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (_, built) = call(app.clone(), "POST", "/api/build_guide", json!({"intent":"camera for video, lightweight", "skipped":["budget"], "idempotency_key":"challenge-guide"}), true).await;
    let id = built["guide"]["guide_id"].as_str().unwrap();
    let challenge = json!({"guide_id":id,"expected_version":1,"subject_id":"sony-a6700-body","predicate":"ibis_stops","value":5.5,"source_url":"https://en.wikipedia.org/wiki/Sony_%CE%B16700","idempotency_key":"unsupported-sony"});
    assert_eq!(
        call(
            app.clone(),
            "POST",
            "/api/propose_challenge",
            challenge.clone(),
            false
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, decision) = call(
        app.clone(),
        "POST",
        "/api/propose_challenge",
        challenge,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{decision}");
    assert_eq!(decision["decision"], "unsupported");
    assert_eq!(decision["ember"]["purpose"], "evaluation");
    let (_, latest) = call(
        app,
        "GET",
        &format!("/api/get_guide/{id}"),
        Value::Null,
        false,
    )
    .await;
    assert_eq!(latest["version"], 1);
}

#[tokio::test]
async fn challenges_validate_url_binding_revision_and_idempotency_before_spending() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (_, built) = call(app.clone(), "POST", "/api/build_guide", json!({"intent":"camera for photos, image quality", "skipped":["budget"], "idempotency_key":"safe-build"}), true).await;
    let id = built["guide"]["guide_id"].as_str().unwrap();
    let ledger = Ledger::open(root.path().join("trace.db")).unwrap();
    let before = ledger.rows().unwrap().len();
    let valid = json!({"guide_id":id,"expected_version":1,"subject_id":"sony-a6700-body","predicate":"ibis_stops","value":5.5,"source_url":"https://en.wikipedia.org/wiki/Sony_%CE%B16700","idempotency_key":"safe-challenge"});
    for url in [
        "https://en.wikipedia.org/wiki/Other",
        "http://127.0.0.1/",
        "https://en.wikipedia.org/wiki/Canon_EOS_R50",
    ] {
        let mut input = valid.clone();
        input["source_url"] = json!(url);
        assert_eq!(
            call(app.clone(), "POST", "/api/propose_challenge", input, true)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let mut stale = valid.clone();
    stale["expected_version"] = json!(2);
    assert_eq!(
        call(app.clone(), "POST", "/api/propose_challenge", stale, true)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let mut unknown = valid.clone();
    unknown["publish"] = json!(true);
    assert_eq!(
        call(app.clone(), "POST", "/api/propose_challenge", unknown, true)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(ledger.rows().unwrap().len(), before);
    let (status, decision) = call(app, "POST", "/api/propose_challenge", valid.clone(), true).await;
    assert_eq!(status, StatusCode::OK, "{decision}");
    assert_eq!(decision["decision"], "unsupported");
    assert_eq!(decision["excerpt_validated"], true);
    let after = ledger.rows().unwrap().len();
    assert!(after > before);
    let (_, replay) = call(
        application(root.path()),
        "POST",
        "/api/propose_challenge",
        valid.clone(),
        true,
    )
    .await;
    assert_eq!(decision, replay);
    let mut different = valid;
    different["value"] = json!(6.0);
    assert_eq!(
        call(
            application(root.path()),
            "POST",
            "/api/propose_challenge",
            different,
            true
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(ledger.rows().unwrap().len(), after);
}

#[tokio::test]
async fn canonical_reuse_does_not_retain_intent_or_spend_and_conflicting_keys_fail_early() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let input = json!({"intent":"camera for photos, image quality. Private vacation text", "skipped":["budget"], "idempotency_key":"canonical-first"});
    let (_, first) = call(app.clone(), "POST", "/api/build_guide", input.clone(), true).await;
    assert!(first["guide"].is_object(), "{first}");
    assert!(!first.to_string().contains("Private vacation text"));
    assert!(first["guide"]["view"]["catalog"]["sony-a6700-body"]["price_cents"].is_null());
    let ledger = Ledger::open(root.path().join("trace.db")).unwrap();
    let before = ledger.rows().unwrap().len();
    let (_, reused) = call(app.clone(), "POST", "/api/build_guide", json!({"intent":"camera photography image quality", "skipped":["budget"], "idempotency_key":"canonical-other"}), true).await;
    assert_eq!(reused["reused"], true);
    assert_eq!(reused["guide"], first["guide"]);
    let mut changed = input;
    changed["intent"] = json!("camera for video, lightweight");
    assert_eq!(
        call(app.clone(), "POST", "/api/build_guide", changed, true)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (_, clarify) = call(
        app,
        "POST",
        "/api/build_guide",
        json!({"intent":"camera", "idempotency_key":"clarify-only"}),
        true,
    )
    .await;
    assert_eq!(clarify["resolution"]["status"], "needs_clarification");
    assert_eq!(ledger.rows().unwrap().len(), before);
}

#[tokio::test]
async fn compatibility_and_weather_safety_claims_are_held_for_human_review() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (_, built) = call(app.clone(), "POST", "/api/build_guide", json!({"intent":"camera for photos, image quality", "skipped":["budget"], "idempotency_key":"review-guide"}), true).await;
    let id = built["guide"]["guide_id"].as_str().unwrap();
    for (predicate, value) in [
        ("lens_mount", json!("Sony E")),
        ("sensor_format", json!("APS-C")),
        ("weather_sealed", json!(true)),
    ] {
        let (status, result) = call(app.clone(), "POST", "/api/propose_challenge", json!({"guide_id":id,"expected_version":1,"subject_id":"sony-a6700-body","predicate":predicate,"value":value,"source_url":"https://en.wikipedia.org/wiki/Sony_%CE%B16700","idempotency_key":format!("review-{predicate}")}), true).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result["decision"], "human_review");
        assert_eq!(result["version"], 1);
        assert_eq!(result["ember"]["purpose"], "evaluation");
    }
    let (_, latest) = call(
        app,
        "GET",
        &format!("/api/get_guide/{id}"),
        Value::Null,
        false,
    )
    .await;
    assert_eq!(latest, built["guide"]);
}

#[tokio::test]
async fn guide_search_tolerates_a_typo_and_matches_product_names() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (status, built) = call(app.clone(), "POST", "/api/build_guide", json!({"intent":"camera for photos, image quality", "skipped":["budget"], "idempotency_key":"search-guide"}), true).await;
    assert_eq!(status, StatusCode::OK, "{built}");
    let id = built["guide"]["guide_id"].as_str().unwrap().to_string();

    let found = |value: &Value| {
        value["guides"]
            .as_array()
            .is_some_and(|guides| guides.iter().any(|guide| guide["guide_id"] == id.as_str()))
    };
    // A misspelled category word still finds the guide instead of erroring.
    let (_, typo) = call(
        app.clone(),
        "GET",
        "/api/find_guides?query=camra",
        Value::Null,
        false,
    )
    .await;
    assert!(found(&typo), "{typo}");
    // A product the guide ranks is searchable by name, typo included.
    let (_, product) = call(
        app.clone(),
        "GET",
        "/api/find_guides?query=sonny",
        Value::Null,
        false,
    )
    .await;
    assert!(found(&product), "{product}");
    // Unrelated words match nothing, and a headphone model never matches a camera guide:
    // short words stay exact, so "wh" cannot fuzzy-match its way in.
    for query in ["blender", "Sony%20WH-1000XM5"] {
        let (_, none) = call(
            app.clone(),
            "GET",
            &format!("/api/find_guides?query={query}"),
            Value::Null,
            false,
        )
        .await;
        assert_eq!(none["guides"].as_array().map(Vec::len), Some(0), "{none}");
    }
    // The empty query still lists every saved guide.
    let (_, all) = call(app, "GET", "/api/find_guides?query=", Value::Null, false).await;
    assert!(found(&all), "{all}");
}
