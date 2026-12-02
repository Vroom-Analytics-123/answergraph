use answergraph_api::{Config, app};
use answergraph_providers::spend_guard::{Caps, Ledger};
use answergraph_providers::trace::Mode;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

fn server() -> Router {
    let root = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(root.path().join("trace.db")).unwrap();
    std::mem::forget(root);
    app(Config {
        web: "web/dist".into(),
        mode: Mode::Fake,
        ledger: Arc::new(ledger),
        caps: Caps::published(),
        clock: Arc::new(|| 0),
    })
}

async fn post(path: &str, body: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = server().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4_000_000).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn get(path: &str) -> (StatusCode, Value) {
    let request = Request::builder().uri(path).body(Body::empty()).unwrap();
    let response = server().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1_000_000).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn the_index_holds_two_hundred_products_in_four_guides() {
    let (status, index) = get("/api/guides").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(index["total"], 200);
    assert_eq!(index["categories"].as_array().unwrap().len(), 4);
    for category in index["categories"].as_array().unwrap() {
        assert_eq!(category["products"], 50);
        assert_eq!(category["filters"], 5);
    }
}

#[tokio::test]
async fn a_headphone_search_becomes_a_budgeted_map() {
    let (status, map) = post(
        "/api/search",
        r#"{"query":"noise cancelling headphones under $300"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["supported"], true);
    assert_eq!(map["category"], "headphones");
    assert_eq!(map["title"], "Headphones");
    assert_eq!(map["parsed"]["budget_cents"], 30_000);
    assert_eq!(map["parsed"]["by"], "rules");
    let filters = map["filters"].as_array().unwrap();
    assert_eq!(filters.len(), 5);
    let weight: f64 = filters
        .iter()
        .map(|filter| filter["weight"].as_f64().unwrap())
        .sum();
    assert!((weight - 100.0).abs() < 0.01);
    assert_eq!(filters[0]["key"], "price");
    let products = map["products"].as_array().unwrap();
    assert_eq!(products.len(), 50);
    for product in products {
        assert!(product["price_cents"].as_u64().unwrap() > 0);
        assert!(
            product["price_source"]
                .as_str()
                .unwrap()
                .starts_with("https://")
        );
        assert_eq!(product["values"].as_object().unwrap().len(), 4);
    }
    assert_eq!(map["steps"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn the_words_move_a_priority_filter() {
    let (status, map) = post(
        "/api/search",
        r#"{"query":"a lightweight camera with good video"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["category"], "cameras");
    let filters = map["filters"].as_array().unwrap();
    let weight = filters
        .iter()
        .find(|filter| filter["key"] == "video")
        .unwrap()["weight"]
        .as_f64()
        .unwrap();
    let other = filters
        .iter()
        .find(|filter| filter["key"] == "sensor")
        .unwrap()["weight"]
        .as_f64()
        .unwrap();
    assert!(weight > other);
    assert!(
        filters
            .iter()
            .any(|filter| filter["key"] == "weight" && filter["from_query"] == true)
    );
}

#[tokio::test]
async fn an_unsupported_search_offers_the_four_guides() {
    let (status, map) = post(
        "/api/search",
        r#"{"query":"a quantum flux capacitor for time travel"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["supported"], false);
    assert_eq!(map["categories"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn the_guide_index_holds_two_hundred_gift_guides() {
    let (status, index) = get("/api/guides").await;
    assert_eq!(status, StatusCode::OK);
    let gift = index["gift"].as_array().unwrap();
    assert_eq!(gift.len(), 200);
    assert_eq!(index["gift_total"], 200);
    for guide in gift {
        assert!(guide["products"].as_u64().unwrap() >= 2);
        assert!(guide["filters"].as_u64().unwrap() >= 2);
    }
}

#[tokio::test]
async fn a_gift_search_builds_a_new_guide_from_saved_products() {
    let (status, map) = post("/api/search", r#"{"query":"gifts for dad"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["supported"], true);
    assert_eq!(map["category"], "gift");
    assert!(
        map["title"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("dad")
    );
    assert_eq!(map["parsed"]["by"], "rules");
    let filters = map["filters"].as_array().unwrap();
    assert_eq!(filters[0]["key"], "price");
    let weight: f64 = filters
        .iter()
        .map(|filter| filter["weight"].as_f64().unwrap())
        .sum();
    assert!((weight - 100.0).abs() < 0.01);
    let products = map["products"].as_array().unwrap();
    assert!(products.len() >= 2);
    for product in products {
        assert!(product["price_cents"].as_u64().unwrap() > 0);
        assert!(
            product["price_source"]
                .as_str()
                .unwrap()
                .starts_with("https://")
        );
    }
    assert_eq!(map["steps"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn a_saved_gift_guide_opens_without_a_model_call() {
    let (status, map) = post("/api/search", r#"{"category":"gifts-for-dad"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["supported"], true);
    assert_eq!(map["parsed"]["by"], "guide");
    assert_eq!(map["ember"]["mode"], "saved");
    assert!(map["products"].as_array().unwrap().len() >= 2);
}

#[tokio::test]
async fn a_diaper_search_is_not_filed_as_headphones() {
    let (status, map) = post(
        "/api/search",
        r#"{"query":"diapers for babies under 1 year"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["supported"], false);
    assert_eq!(map["categories"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn a_category_card_opens_a_saved_guide_without_a_model_call() {
    let (status, map) = post("/api/search", r#"{"category":"heaters"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["parsed"]["by"], "guide");
    assert_eq!(map["category"], "heaters");
    assert_eq!(map["products"].as_array().unwrap().len(), 50);
    assert_eq!(map["ember"]["mode"], "saved");
}

#[tokio::test]
async fn a_too_long_search_is_refused() {
    let body = format!(r#"{{"query":"{}"}}"#, "a".repeat(281));
    let (status, _) = post("/api/search", &body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn the_index_lists_guides_that_a_real_ember_call_built() {
    let (status, index) = get("/api/guides").await;
    assert_eq!(status, StatusCode::OK);
    let built = index["ember_guides"].as_array().unwrap();
    assert!(built.len() >= 40, "expected a batch, got {}", built.len());
    assert_eq!(built.len() as u64, index["ember_guides_total"]);
    for card in built {
        assert!(card["products"].as_u64().unwrap() >= 3);
        assert!(card["trace"].as_str().is_some());
        assert!(card["cost"].as_str().is_some());
    }
}

#[tokio::test]
async fn a_built_guide_opens_its_saved_ember_response() {
    let (_, index) = get("/api/guides").await;
    let id = index["ember_guides"][0]["id"].as_str().unwrap().to_owned();
    let (status, map) = post("/api/search", &json!({ "category": id }).to_string()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["parsed"]["by"], "ember");
    assert_eq!(map["ember"]["by"], "ember");
    assert!(map["ember"]["trace_id"].as_str().is_some());
    assert!(map["products"].as_array().unwrap().len() >= 3);
    for product in map["products"].as_array().unwrap() {
        assert!(product["name"].as_str().unwrap().split_whitespace().count() > 1);
        assert!(
            product["price_source"]
                .as_str()
                .unwrap()
                .starts_with("https://www.amazon.com/dp/")
        );
    }
}
