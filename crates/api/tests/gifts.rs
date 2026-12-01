//! The gift shelf shows manufacturer facts with their source and never a ranking.

use answergraph_api::{Config, app};
use answergraph_providers::spend_guard::Ledger;
use answergraph_providers::trace;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::sync::Arc;
use tower::ServiceExt;

fn app_with_web() -> (axum::Router, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let web = root.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(
        web.join("index.html"),
        "<!doctype html><title>fixture</title>",
    )
    .unwrap();
    let ledger = Arc::new(Ledger::open(root.path().join("trace.db")).unwrap());
    let router = app(Config {
        web,
        mode: trace::Mode::Fake,
        ledger,
        operator_token: None,
        trace_dir: root.path().into(),
        clock: Arc::new(|| 1_795_995_600),
    });
    (router, root)
}

#[tokio::test]
async fn every_gift_card_cites_its_source_and_no_card_is_ranked() {
    let (router, _root) = app_with_web();
    let response = router
        .oneshot(Request::get("/api/gifts").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();

    let categories = payload["categories"].as_array().unwrap();
    assert!(
        categories.len() >= 2,
        "a gift shelf needs more than one category"
    );
    let mut products = 0;
    for category in categories {
        let items = category["products"].as_array().unwrap();
        assert!(!items.is_empty(), "an empty category is not a shelf");
        for product in items {
            products += 1;
            let specs = product["specs"].as_array().unwrap();
            assert!(
                specs.len() >= 2,
                "{} needs at least two sourced specs",
                product["name"]
            );
            for spec in specs {
                assert!(!spec["label"].as_str().unwrap().is_empty());
                assert!(!spec["value"].as_str().unwrap().is_empty());
                assert!(
                    spec["source"].as_str().unwrap().starts_with("https://"),
                    "{} cites no page",
                    product["name"]
                );
            }
            if let Some(price) = product["price"].as_object() {
                assert!(price["cents"].as_u64().unwrap() > 0);
                assert!(price["source"].as_str().unwrap().starts_with("https://"));
                // A price without the date it was seen is not a fact.
                assert_eq!(price["observed_at"], payload["observed_at"]);
            }
        }
    }
    assert!(products >= 5, "expected a shelf, not a single card");

    // A shelf is not a ranking: no score, rank or best-pick field may appear.
    let text = payload.to_string();
    for forbidden in ["\"score\"", "\"rank\"", "\"best\"", "coverage"] {
        assert!(
            !text.contains(forbidden),
            "the gift payload must not rank: found {forbidden}"
        );
    }
}
