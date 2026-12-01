use answergraph_api::{Config, app};
use answergraph_core::vocabulary::Timestamp;
use answergraph_providers::{spend_guard::Ledger, trace::Mode};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn curated_prices_keep_their_observation_time_and_expire_at_the_api_boundary() {
    let observed = Timestamp::parse("2026-11-29T23:39:31Z").unwrap().millis() as u64 / 1000;
    for (now, eligible) in [
        (observed, 1),
        (observed + 48 * 3600, 1),
        (observed + 48 * 3600 + 1, 0),
    ] {
        let root = tempfile::tempdir().unwrap();
        let application = app(Config {
            web: root.path().join("web"),
            mode: Mode::Fake,
            ledger: Arc::new(Ledger::open(root.path().join("trace.db")).unwrap()),
            operator_token: None,
            caps: answergraph_providers::spend_guard::Caps::published(),
            public_writes: false,
            trace_dir: root.path().join("trace"),
            clock: Arc::new(move || now),
        });
        let response = application
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/demo/compare")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"intent":"camera under $1500 for video, lightweight"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        let candidates = body["ranking"]["candidates"].as_array().unwrap();
        assert_eq!(candidates.len(), eligible);
        let sony = &body["catalog"]["sony-a6700-body"];
        assert_eq!(sony["price_cents"], 149_999);
        assert_eq!(sony["price_current"], eligible == 1);
        assert_eq!(sony["fps_4k"], 119.88);
        assert_eq!(body["source_checked_at"], "2026-11-29T23:39:31Z");
        assert!(body["catalog"]["canon-eos-r50-black"]["price_cents"].is_null());
        assert!(body["catalog"]["canon-eos-r50-black"]["ibis_stops"].is_null());
        assert!(body["catalog"]["fujifilm-x-t5-black"]["price_cents"].is_null());
        for excluded in body["ranking"]["excluded"].as_array().unwrap() {
            assert_eq!(excluded["reason"], "price_unknown");
        }
        if eligible == 1 {
            assert_eq!(candidates[0]["subject_id"], "sony-a6700-body");
            assert_eq!(candidates[0]["coverage_percent"], 85);
        }
    }
}
