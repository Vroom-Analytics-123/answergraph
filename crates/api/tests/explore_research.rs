//! Public contract tests for the authenticated, persisted research stage.
//!
//! Fake mode uses a synthetic search transport, so no test reaches Exa or spends money.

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

const TOKEN: &str = "research-stage-operator";
const VACUUM: &str = "cordless vacuum for pet hair under $300";
const NAMED: &str = "dyson v15 detect vs shark stratos cordless vacuum";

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

async fn research(app: Router, id: &str) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        &format!("/api/explore/{id}/research"),
        json!({}),
        true,
    )
    .await
}

async fn model_calls(app: Router) -> usize {
    let (status, trace) = call(app, "GET", "/api/trace", Value::Null, true).await;
    assert_eq!(status, StatusCode::OK, "{trace}");
    trace["calls"].as_array().map_or(0, Vec::len)
}

fn assert_unverified_leads(body: &Value) {
    let sources = body["sources"].as_array().unwrap();
    assert!(!sources.is_empty(), "{body}");
    assert!(sources.len() <= 5, "at most five leads: {body}");
    for source in sources {
        assert_eq!(source["unverified"], true, "{source}");
        assert_eq!(source["synthetic"], true, "{source}");
        assert!(
            matches!(
                source["kind"].as_str(),
                Some("category_metadata" | "product_evidence")
            ),
            "{source}"
        );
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
            "a lead must have a title: {source}"
        );
        assert!(
            source["excerpt"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty() && text.len() <= 2000),
            "{source}"
        );
        assert!(
            source["observed_at"]
                .as_str()
                .is_some_and(|at| at.len() >= 20 && at.ends_with('Z')),
            "{source}"
        );
        assert!(
            source.get("price_cents").is_none() && source.get("in_stock").is_none(),
            "a lead must not carry verified price or stock fields: {source}"
        );
    }
}

#[tokio::test]
async fn research_writes_and_reads_require_operator_authorization() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();

    let (status, body) = call(
        app.clone(),
        "POST",
        &format!("/api/explore/{id}/research"),
        json!({}),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(body["error"], "operator_sign_in_required");
    let (status, body) = call(
        app,
        "GET",
        &format!("/api/explore/{id}/research"),
        Value::Null,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");

    let snapshot = public_snapshot(root.path());
    let (status, _) = call(
        snapshot.clone(),
        "POST",
        &format!("/api/explore/{id}/research"),
        json!({}),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        snapshot,
        "GET",
        &format!("/api/explore/{id}/research"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        model_calls(application(root.path())).await,
        1,
        "only the plan called a model"
    );
}

#[tokio::test]
async fn researches_a_saved_plan_with_bounded_unverified_leads() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();
    let (status, body) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["exploration_id"], id);
    assert_eq!(body["research_version"], 1);
    assert_eq!(body["status"], "complete");
    assert_eq!(body["synthetic"], true);
    assert_eq!(body["replayed"], false);
    assert_eq!(body["search_requests"], 2);
    assert_eq!(body["limits"]["max_search_requests"], 2);
    assert_eq!(body["limits"]["max_source_leads"], 5);
    assert_eq!(body["limits"]["max_category_leads"], 2);

    let queries = body["queries"].as_array().unwrap();
    assert_eq!(queries.len(), 2, "{body}");
    assert_eq!(queries[0]["kind"], "category");
    assert!(
        queries[0]["query"].as_str().unwrap().contains("Wikipedia"),
        "the category query is explicitly Wikipedia-oriented: {body}"
    );
    assert_eq!(queries[0]["outcome"], "ok");
    assert_eq!(queries[1]["kind"], "product");
    assert_eq!(queries[1]["outcome"], "ok");
    assert_eq!(body["errors"], json!([]));

    assert_unverified_leads(&body);
    let sources = body["sources"].as_array().unwrap();
    assert_eq!(
        sources[0]["kind"], "category_metadata",
        "a category lead is reserved first when available: {body}"
    );
    assert!(
        sources
            .iter()
            .filter(|source| source["kind"] == "category_metadata")
            .count()
            <= 2
    );
    // The plan itself stays a plan: research does not rewrite it.
    let (_, saved_plan) = call(
        app.clone(),
        "GET",
        &format!("/api/explore/{id}"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(
        saved_plan["sources"], created["sources"],
        "research does not rewrite the plan or its leads"
    );
    assert_eq!(model_calls(app).await, 1, "research makes no Ember call");
}

#[tokio::test]
async fn research_returns_a_bounded_deduplicated_union_with_plan_leads() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let planned = created["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|source| source["url"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    assert!(!planned.is_empty(), "planning keeps leads: {created}");
    let id = created["exploration_id"].as_str().unwrap();

    let (status, body) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let sources = body["sources"].as_array().unwrap();
    assert!(sources.len() <= 5, "at most five leads: {body}");
    let researched = sources
        .iter()
        .filter_map(|source| source["url"].as_str())
        .collect::<Vec<_>>();
    let unique = researched.iter().collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), researched.len(), "no page appears twice");
    assert_eq!(
        sources[0]["kind"], "category_metadata",
        "the category lead still comes first: {body}"
    );
    assert!(
        planned.iter().any(|url| researched.contains(&url.as_str())),
        "the canonical research view keeps saved plan evidence: {body}"
    );
}

#[tokio::test]
async fn plans_saved_before_plan_time_sources_still_read_and_research() {
    let root = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(root.path().join("trace.db")).unwrap();
    let store = answergraph_core::EventStore::open(ledger.directory().join("guides.db")).unwrap();
    let old = json!({
        "exploration_id":"explore-old-plan","version":1,"status":"planned","synthetic":true,
        "query":"cordless vacuum for pet hair under $300","created_at":"2026-11-01T00:00:00Z",
        "plan":{
            "category":{"id":"cordless_vacuum","label":"Cordless vacuum"},
            "products":[],"criteria":[],
            "search_queries":["cordless vacuum pet hair review"],
            "assumptions":[],"unknowns":[]
        },
        "sources":[],
        "local_offers":{"status":"not_requested","offers":[]},
        "limits":{"max_model_requests":1,"max_network_attempts":2,"max_products":8,
                  "max_criteria":12,"max_search_queries":5,"max_sources":5},
        "ember":{"model":"muse-ember-1.0","purpose":"planning","mode":"synthetic",
                 "trace_id":"trc-old","cost_usd":"0","network_attempts":1,"retried":false,
                 "replayed":false,"ok":true},
        "request_hash":"old-plan-hash"
    });
    store
        .append(
            "exploration:explore-old-plan",
            None,
            vec![answergraph_core::NewEvent::new("exploration_planned", old)],
            "old-plan",
        )
        .unwrap();
    drop(store);

    let app = application(root.path());
    let (status, read) = call(
        app.clone(),
        "GET",
        "/api/explore/explore-old-plan",
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["sources"], json!([]));
    assert_eq!(read["search_requests"], 0, "an old plan is not re-searched");

    let (status, body) = research(app, "explore-old-plan").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_unverified_leads(&body);
}

#[tokio::test]
async fn unusable_snippets_are_filtered_and_empty_research_is_persisted_and_replayed() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), "cordless vacuum with no usable snippets").await;
    let id = created["exploration_id"].as_str().unwrap();

    let (status, body) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "empty");
    assert_eq!(body["sources"], json!([]));
    assert_eq!(body["errors"], json!([]));
    assert_eq!(body["search_requests"], 2);

    let (status, replay) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["status"], "empty");
    assert_eq!(replay["search_requests"], 0);
    assert_eq!(replay["sources"], json!([]));

    let (status, read) = call(
        application(root.path()),
        "GET",
        &format!("/api/explore/{id}/research"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["status"], "empty");
    assert_eq!(read["replayed"], true);
}

#[tokio::test]
async fn research_is_persisted_and_replayed_without_new_searches() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();
    let (status, first) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{first}");

    let (status, replay) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["replayed"], true);
    assert_eq!(
        replay["search_requests"], 0,
        "a replay runs no free searches"
    );
    assert_eq!(replay["sources"], first["sources"]);
    assert_eq!(replay["queries"], first["queries"]);
    assert_eq!(replay["created_at"], first["created_at"]);

    let (status, read) = call(
        application(root.path()),
        "GET",
        &format!("/api/explore/{id}/research"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["replayed"], true);
    assert_eq!(read["search_requests"], 0);
    assert_eq!(read["sources"], first["sources"]);

    let (status, missing) = call(
        application(root.path()),
        "GET",
        &format!("/api/explore/{id}-unknown/research"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
}

#[tokio::test]
async fn concurrent_research_requests_share_one_acquisition() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap().to_owned();
    let (left, right) = tokio::join!(research(app.clone(), &id), research(app, &id));
    assert_eq!(left.0, StatusCode::OK, "{}", left.1);
    assert_eq!(right.0, StatusCode::OK, "{}", right.1);
    assert_eq!(left.1["sources"], right.1["sources"]);
    assert_eq!(
        u8::from(left.1["replayed"].as_bool().unwrap())
            + u8::from(right.1["replayed"].as_bool().unwrap()),
        1
    );
    assert_eq!(
        left.1["search_requests"].as_u64().unwrap() + right.1["search_requests"].as_u64().unwrap(),
        2,
        "the two free searches run once for the pair"
    );
}

#[tokio::test]
async fn partial_search_failures_are_surfaced_and_persisted() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), NAMED).await;
    let id = created["exploration_id"].as_str().unwrap();
    let (status, body) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "partial");
    let errors = body["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{body}");
    assert_eq!(errors[0]["kind"], "rate_limited");
    assert_eq!(body["queries"][1]["outcome"], "rate_limited");
    assert_eq!(body["queries"][0]["outcome"], "ok");
    assert_unverified_leads(&body);

    let (status, replay) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["status"], "partial");
    assert_eq!(replay["errors"], body["errors"]);
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["search_requests"], 0);
}

#[tokio::test]
async fn both_search_failures_return_502_and_persist_nothing() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let created = plan(app.clone(), "robot vacuum under $400 for pet hair").await;
    let id = created["exploration_id"].as_str().unwrap();
    let (status, body) = research(app.clone(), id).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(body["error"], "search_failed");
    assert_eq!(body["errors"].as_array().unwrap().len(), 2);
    assert!(
        body["errors"]
            .as_array()
            .unwrap()
            .iter()
            .all(|error| error["kind"] == "rate_limited")
    );
    let (status, missing) = call(
        app,
        "GET",
        &format!("/api/explore/{id}/research"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    assert_eq!(missing["error"], "research_not_found");
}

#[tokio::test]
async fn unknown_explorations_and_bad_bodies_fail_without_searching() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (status, body) = research(app.clone(), "explore-synthetic-missing").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"], "exploration_not_found");

    let created = plan(app.clone(), VACUUM).await;
    let id = created["exploration_id"].as_str().unwrap();
    let (status, body) = call(
        app.clone(),
        "POST",
        &format!("/api/explore/{id}/research"),
        json!({"unexpected":true}),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, _) = call(
        app.clone(),
        "POST",
        &format!("/api/explore/{id}/research"),
        json!({"padding":"x".repeat(2_000)}),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, body) = call(
        app,
        "GET",
        &format!("/api/explore/{id}/research"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"], "research_not_found");
}

#[tokio::test]
async fn mcp_exposes_an_authorized_research_tool() {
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
    let (status, listed) = rpc(
        app.clone(),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let tool = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "research_exploration")
        .expect("research_exploration is listed");
    assert_eq!(tool["annotations"]["readOnlyHint"], false);
    assert_eq!(tool["annotations"]["openWorldHint"], true);

    let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
        "name":"research_exploration","arguments":{"exploration_id":id}
    }});
    let (status, denied) = rpc(app.clone(), call.clone(), false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{denied}");

    let (status, allowed) = rpc(app, call, true).await;
    assert_eq!(status, StatusCode::OK, "{allowed}");
    assert_eq!(allowed["result"]["isError"], false);
    let structured = &allowed["result"]["structuredContent"];
    assert_eq!(structured["status"], "complete");
    assert_eq!(structured["search_requests"], 2);
    assert_unverified_leads(structured);
}
