//! Story 3.1: the AD-8 `POST /api/resolve_intent` surface.
//!
//! The route must expose the typed clarification contract the UI (3.5) calls.

use answergraph_api::{Config, app};
use answergraph_providers::trace;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt;

async fn post(body: &str) -> (StatusCode, Value) {
    let root = tempfile::tempdir().unwrap();
    let application = app(Config {
        web: root.path().join("web"),
        mode: trace::Mode::Fake,
        ledger: Arc::new(
            answergraph_providers::spend_guard::Ledger::open(root.path().join("trace.db")).unwrap(),
        ),
        operator_token: None,
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: root.path().join("trace"),
        clock: Arc::new(|| 1_767_000_000),
    });
    let response = application
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/resolve_intent")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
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
async fn resolve_intent_returns_the_typed_clarification_contract() {
    let (status, body) = post(r#"{"intent":"hiking camera under $1,000, mostly video"}"#).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "needs_clarification");
    assert_eq!(body["category"], "cameras");
    assert_eq!(body["constraints"]["budget_max_usd_cents"], 100_000);
    assert_eq!(body["constraints"]["primary_use"], "video");
    assert_eq!(body["questions"][0]["id"], "priority");
    assert_eq!(body["questions"][0]["options"][0]["value"], "portability");
    assert!(body["assumptions"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn resolve_intent_rejects_an_answer_outside_the_fixed_options() {
    let (status, body) =
        post(r#"{"intent":"camera","answers":[{"question":"budget","value":"999"}]}"#).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"], "invalid_answer");
}

#[tokio::test]
async fn unsupported_category_is_reported_with_a_coverage_note() {
    let (status, body) = post(r#"{"intent":"best blender"}"#).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "unsupported_category");
    assert!(body["coverage_note"].as_str().unwrap().contains("Cameras"));
}
