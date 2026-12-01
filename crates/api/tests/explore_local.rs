//! Public contract tests for opt-in local retailer discovery.
//!
//! Fake mode uses a synthetic search transport, so no test reaches Exa or spends money.
//! Local search is transient: nothing here may append location-bearing data to the store.

use answergraph_api::{Config, app};
use answergraph_core::EventStore;
use answergraph_providers::{spend_guard::Ledger, trace::Mode};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

const TOKEN: &str = "local-offers-operator";
const VACUUM: &str = "cordless vacuum for pet hair under $300";
const ROBOT: &str = "robot vacuum under $400 for pet hair";
const NO_SNIPPET: &str = "cordless vacuum with no usable snippets";
const CITY: &str = "Oakland";
const POSTCODE: &str = "94612";

fn application(root: &std::path::Path) -> Router {
    app(Config {
        web: root.join("web"),
        mode: Mode::Fake,
        ledger: Arc::new(Ledger::open(root.join("trace.db")).unwrap()),
        operator_token: Some(TOKEN.into()),
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: root.into(),
        clock: Arc::new(|| 1_795_995_600),
    })
}

fn public_snapshot(root: &std::path::Path) -> Router {
    app(Config {
        web: root.join("web"),
        mode: Mode::Production,
        ledger: Arc::new(Ledger::open(root.join("trace.db")).unwrap()),
        operator_token: None,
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
        request = request.header("authorization", format!("Bearer {TOKEN}"));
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

async fn plan(app: Router, query: &str) -> Value {
    let (status, body) = call(
        app,
        "POST",
        "/api/explore/plan",
        json!({"query":query}),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

fn location(consent: bool) -> Value {
    json!({"city":CITY,"postcode":POSTCODE,"country":"US","consent":consent})
}

async fn local(app: Router, id: &str, body: Value) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        &format!("/api/explore/{id}/local-offers"),
        body,
        true,
    )
    .await
}

fn assert_unverified_retailer_leads(body: &Value) {
    let sources = body["sources"].as_array().unwrap();
    assert!(!sources.is_empty(), "{body}");
    assert!(sources.len() <= 5, "at most five leads: {body}");
    for source in sources {
        assert_eq!(source["kind"], "retailer_lead", "{source}");
        assert_eq!(source["unverified"], true, "{source}");
        assert_eq!(source["synthetic"], true, "{source}");
        assert!(
            source["url"]
                .as_str()
                .is_some_and(|url| url.starts_with("https://")),
            "{source}"
        );
        assert!(
            source["title"]
                .as_str()
                .is_some_and(|title| !title.trim().is_empty()),
            "{source}"
        );
        assert!(
            source["excerpt"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty()),
            "{source}"
        );
        assert!(
            source["observed_at"]
                .as_str()
                .is_some_and(|at| at.len() >= 20 && at.ends_with('Z')),
            "{source}"
        );
        assert!(
            source.get("in_stock").is_none()
                && source.get("availability").is_none()
                && source.get("stock").is_none(),
            "a snippet must not claim stock: {source}"
        );
    }
}

#[tokio::test]
async fn local_search_requires_auth_consent_and_coarse_location() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();

    let (status, body) = call(
        app.clone(),
        "POST",
        &format!("/api/explore/{id}/local-offers"),
        location(true),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(body["error"], "operator_sign_in_required");

    let (status, body) = local(app.clone(), id, location(false)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"], "consent_required");

    let (status, body) = local(
        app.clone(),
        id,
        json!({"city":CITY,"postcode":POSTCODE,"country":"US"}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"], "consent_required");

    for invalid in [
        json!({"city":CITY,"postcode":POSTCODE,"consent":true}),
        json!({"city":"123 Main Street","postcode":POSTCODE,"country":"US","consent":true}),
        json!({"city":"Oakland","postcode":"1 Main St","country":"US","consent":true}),
        json!({"city":"Oakland","postcode":"123 Main St","country":"US","consent":true}),
        json!({"city":"Oakland","postcode":"SW1A 1AA","country":"US","consent":true}),
        json!({"city":"Paris","postcode":"75001","country":"FR","consent":true}),
        json!({"city":CITY,"postcode":"37.8044,-122.2712","country":"US","consent":true}),
        json!({"postcode":POSTCODE,"country":"USA","consent":true}),
        json!({"city":CITY,"postcode":POSTCODE,"country":"US","consent":true,"gps":"37.8,-122.2"}),
    ] {
        let (status, body) = local(app.clone(), id, invalid).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(
            matches!(
                body["error"].as_str(),
                Some("invalid_location" | "invalid_arguments")
            ),
            "{body}"
        );
    }

    let (status, _) = local(
        app.clone(),
        id,
        json!({"city":CITY,"postcode":POSTCODE,"country":"US","consent":true,"padding":"x".repeat(2_000)}),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    let (status, body) = local(app.clone(), "explore-missing", location(true)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"], "exploration_not_found");

    let snapshot = public_snapshot(root.path());
    let (status, body) = call(
        snapshot,
        "POST",
        &format!("/api/explore/{id}/local-offers"),
        location(true),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
}

#[tokio::test]
async fn local_search_accepts_country_specific_postcodes_and_allows_city_only_elsewhere() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();
    let store = EventStore::open(root.path().join("guides.db")).unwrap();
    let before = store.read_all().unwrap().len();

    for (city, postcode, country) in [
        ("Oakland", "94612", "US"),
        ("Oakland", "94612-1234", "US"),
        ("Ottawa", "K1A 0B1", "CA"),
        ("London", "SW1A 1AA", "GB"),
    ] {
        let (status, body) = local(
            app.clone(),
            id,
            json!({"city":city,"postcode":postcode,"country":country,"consent":true}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{country} {postcode}: {body}");
        assert_eq!(body["status"], "ok");
    }

    let (status, body) = local(
        app.clone(),
        id,
        json!({"city":"Paris","postcode":"75001","country":"FR","consent":true}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"], "invalid_location");

    let (status, body) = local(
        app,
        id,
        json!({"city":"Paris","country":"FR","consent":true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "ok");

    let after = EventStore::open(root.path().join("guides.db"))
        .unwrap()
        .read_all()
        .unwrap();
    assert_eq!(after.len(), before, "local search appends no event");
    let persisted = serde_json::to_string(&after).unwrap();
    for location in ["94612-1234", "K1A 0B1", "SW1A 1AA", "Paris"] {
        assert!(
            !persisted.contains(location),
            "{location} must never reach the append-only store"
        );
    }
}

#[tokio::test]
async fn local_search_returns_bounded_unverified_retailer_leads_with_optional_prices() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();

    let (status, body) = local(app, id, location(true)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["exploration_id"], id);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["synthetic"], true);
    assert_eq!(body["search_requests"], 1);
    assert_eq!(body["limits"]["max_search_requests"], 1);
    assert_eq!(body["limits"]["max_source_leads"], 5);
    assert_unverified_retailer_leads(&body);

    let sources = body["sources"].as_array().unwrap();
    assert_eq!(sources.len(), 5, "{body}");
    assert_eq!(sources[0]["price_cents"], 27_999, "{body}");
    assert_eq!(sources[0]["currency"], "USD");
    assert_eq!(sources[1]["price_cents"], 32_900);
    assert_eq!(sources[1]["currency"], "USD");
    assert!(
        sources[2].get("price_cents").is_none(),
        "a range must not become a price: {body}"
    );
    assert!(
        sources[3].get("price_cents").is_none(),
        "a recurring payment must not become a product price: {body}"
    );
    assert_eq!(sources[4]["price_cents"], 27_900);
    assert_eq!(
        sources[4]["currency"], "CAD",
        "an explicit CAD prefix must not become USD: {body}"
    );

    let rendered = body.to_string();
    assert!(
        !rendered.contains(CITY) && !rendered.contains(POSTCODE),
        "the transient response should not echo the location: {rendered}"
    );
    assert!(body.get("query").is_none(), "{body}");
    assert!(
        body["note"]
            .as_str()
            .is_some_and(|note| note.contains("not confirmed current or in stock")),
        "{body}"
    );
}

#[tokio::test]
async fn local_search_is_transient_and_has_no_durable_replay() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();
    let store = EventStore::open(root.path().join("guides.db")).unwrap();
    let before = store.read_all().unwrap().len();

    let (status, first) = local(app.clone(), id, location(true)).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, second) = local(app.clone(), id, location(true)).await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(first["search_requests"], 1);
    assert_eq!(
        second["search_requests"], 1,
        "no replay: a second search runs"
    );

    let after = EventStore::open(root.path().join("guides.db"))
        .unwrap()
        .read_all()
        .unwrap();
    assert_eq!(after.len(), before, "local search appends no event");
    let persisted = serde_json::to_string(&after).unwrap();
    assert!(
        !persisted.contains(CITY) && !persisted.contains(POSTCODE),
        "location must never reach the append-only store"
    );

    let (status, plan) = call(
        application(root.path()),
        "GET",
        &format!("/api/explore/{id}"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(plan["local_offers"]["status"], "not_requested");
    assert!(!plan.to_string().contains(CITY));

    let (status, _) = call(
        application(root.path()),
        "GET",
        &format!("/api/explore/{id}/local-offers"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::METHOD_NOT_ALLOWED,
        "local search has no durable read/replay route"
    );

    let (status, trace) = call(
        application(root.path()),
        "GET",
        "/api/trace",
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        trace["calls"].as_array().map_or(0, Vec::len),
        1,
        "only the plan made a model call; local search adds none"
    );
    assert!(!trace.to_string().contains(CITY));
    assert!(!trace.to_string().contains(POSTCODE));
}

#[tokio::test]
async fn local_search_surfaces_rate_limit_and_empty_outcomes() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());

    let robot = plan(app.clone(), ROBOT).await;
    let (status, body) = local(
        app.clone(),
        robot["exploration_id"].as_str().unwrap(),
        location(true),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(body["error"], "local_search_failed");
    assert_eq!(body["kind"], "rate_limited");
    assert!(
        !body.to_string().contains(CITY) && !body.to_string().contains(POSTCODE),
        "{body}"
    );

    let blank = plan(app.clone(), NO_SNIPPET).await;
    let (status, body) = local(
        app,
        blank["exploration_id"].as_str().unwrap(),
        location(true),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "empty");
    assert_eq!(body["sources"], json!([]));
    assert_eq!(body["search_requests"], 1);
}

#[tokio::test]
async fn mcp_exposes_an_authorized_local_search_tool() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap().to_owned();
    let rpc = |app: Router, body: Value, authorized: bool| async move {
        let mut request = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", "localhost:3000")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-11-25");
        if authorized {
            request = request.header("authorization", format!("Bearer {TOKEN}"));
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
    };
    let (_, listed) = rpc(
        app.clone(),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
        false,
    )
    .await;
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10, "{listed}");
    let tool = tools
        .iter()
        .find(|tool| tool["name"] == "search_local_offers")
        .expect("search_local_offers is listed");
    assert_eq!(tool["annotations"]["readOnlyHint"], false);
    assert_eq!(tool["annotations"]["openWorldHint"], true);

    let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
        "name":"search_local_offers","arguments":{
            "exploration_id":id,"city":CITY,"postcode":POSTCODE,"country":"US","consent":true
        }
    }});
    let (status, denied) = rpc(app.clone(), call.clone(), false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{denied}");

    let (status, allowed) = rpc(app, call, true).await;
    assert_eq!(status, StatusCode::OK, "{allowed}");
    assert_eq!(allowed["result"]["isError"], false);
    let structured = &allowed["result"]["structuredContent"];
    assert_eq!(structured["status"], "ok");
    assert_eq!(structured["search_requests"], 1);
    assert_unverified_retailer_leads(structured);
}
