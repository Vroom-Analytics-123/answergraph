//! Public contract tests for the authenticated product-exploration plan endpoint.
//!
//! Fake mode only serves recorded synthetic fixtures; every response that comes from one says so.
//! No test here reaches the network or spends money.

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

const TOKEN: &str = "explore-test-operator";
const VACUUM: &str = "cordless vacuum for pet hair under $300";
const NAMED: &str = "dyson v15 detect vs shark stratos cordless vacuum";
const NO_SNIPPET: &str = "cordless vacuum with no usable snippets";
const NO_LEADS: &str = "cordless vacuum with no search leads";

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

/// The hosted shape: a private operator credential for the trace, an explicit `$25` published
/// cap, and the research surface open to visitors without that credential.
fn hosted_public(root: &std::path::Path) -> Router {
    app(Config {
        web: root.join("web"),
        mode: Mode::Fake,
        ledger: Arc::new(Ledger::open(root.join("trace.db")).unwrap()),
        operator_token: Some(TOKEN.into()),
        caps: answergraph_providers::spend_guard::Caps::hosted("25.00", "25.00").unwrap(),
        public_writes: true,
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

async fn plan(app: Router, body: Value) -> (StatusCode, Value) {
    call(app, "POST", "/api/explore/plan", body, true).await
}

async fn model_calls(app: Router) -> usize {
    let (status, trace) = call(app, "GET", "/api/trace", Value::Null, true).await;
    assert_eq!(status, StatusCode::OK, "{trace}");
    trace["calls"].as_array().map_or(0, Vec::len)
}

#[tokio::test]
async fn exploration_writes_and_reads_require_operator_authorization() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/explore/plan",
        json!({"query":VACUUM}),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(body["error"], "operator_sign_in_required");
    let (status, body) = call(
        app,
        "GET",
        "/api/explore/explore-fake-anything",
        Value::Null,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");

    // A public production snapshot has no credential at all, so every explore route stays closed.
    let snapshot = public_snapshot(root.path());
    let (status, _) = call(
        snapshot.clone(),
        "POST",
        "/api/explore/plan",
        json!({"query":VACUUM}),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        snapshot,
        "GET",
        "/api/explore/explore-fake-anything",
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(model_calls(application(root.path())).await, 0);
}

#[tokio::test]
async fn public_visitors_plan_without_the_operator_credential_and_the_trace_stays_private() {
    let root = tempfile::tempdir().unwrap();
    let app = hosted_public(root.path());
    let (status, body) = call(
        app.clone(),
        "GET",
        "/api/research/status",
        Value::Null,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["authorized"], false, "not an operator session");
    assert_eq!(body["public_writes"], true);
    assert_eq!(body["writes_available"], true);
    assert_eq!(
        body["caps"]["total"], "25.000000",
        "the advertised hosted total is the configured one"
    );
    assert_eq!(
        body["caps"]["guide"], "25.000000",
        "the guide envelope does not hide the hosted total"
    );

    // Planning and source research work without the operator credential.
    let (status, plan) = call(
        app.clone(),
        "POST",
        "/api/explore/plan",
        json!({"query":VACUUM}),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    assert_eq!(plan["synthetic"], true);
    let id = plan["exploration_id"].as_str().unwrap().to_owned();
    let (status, saved) = call(
        app.clone(),
        "GET",
        &format!("/api/explore/{id}"),
        Value::Null,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, research) = call(
        app.clone(),
        "POST",
        &format!("/api/explore/{id}/research"),
        json!({}),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{research}");

    // The trace and its export never become public, even when writes do.
    let (status, _) = call(app.clone(), "GET", "/api/trace", Value::Null, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, trace) = call(app, "GET", "/api/trace", Value::Null, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(trace["totals"]["total_cap"], "25.000000");
    assert_eq!(trace["totals"]["guide_cap"], "25.000000");
}

#[tokio::test]
async fn query_body_and_field_bounds_fail_closed_without_a_model_call() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    for (body, expected) in [
        (json!({"query":"   "}), StatusCode::UNPROCESSABLE_ENTITY),
        (
            json!({"query":"x".repeat(513)}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"query":VACUUM,"unexpected":true}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"query":VACUUM,"idempotency_key":"has spaces"}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"query":"x".repeat(9_000)}),
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ] {
        let (status, response) = plan(app.clone(), body).await;
        assert_eq!(status, expected, "{response}");
    }
    let (status, response) =
        plan(app.clone(), json!({"query":"vacuum for jane@example.com"})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
    assert_eq!(response["error"], "personal_data_not_storable");
    assert_eq!(model_calls(app).await, 0);
}

#[tokio::test]
async fn plans_a_non_camera_query_and_replays_it_without_another_model_call() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let input = json!({"query":VACUUM,"idempotency_key":"vacuum-plan-1"});
    let (status, first) = plan(app.clone(), input.clone()).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["status"], "planned");
    assert_eq!(first["synthetic"], true);
    assert_eq!(first["query"], VACUUM);
    assert_eq!(first["version"], 1);
    assert_eq!(first["plan"]["category"]["id"], "cordless_vacuum");
    assert_eq!(first["replayed"], false);
    let id = first["exploration_id"].as_str().unwrap().to_owned();
    assert!(id.starts_with("explore-synthetic-"), "{id}");

    // Criteria stay typed and scoped; suggestions are not verified specifications.
    let criteria = first["plan"]["criteria"].as_array().unwrap();
    let budget = criteria
        .iter()
        .find(|c| c["id"] == "budget")
        .expect("a stated budget is parsed");
    assert_eq!(budget["kind"], "price_max");
    assert_eq!(budget["value"]["amount_cents"], 30_000);
    assert_eq!(budget["value"]["currency"], "USD");
    assert_eq!(budget["origin"], "query");
    let pet = criteria
        .iter()
        .find(|c| c["id"] == "pet_hair")
        .expect("the named use case is kept");
    assert_eq!(pet["kind"], "use_case");
    assert_eq!(pet["value"]["text"], "pet hair");
    assert_eq!(pet["origin"], "query");
    assert!(
        criteria.iter().any(|c| c["origin"] == "suggested"),
        "the plan suggests criteria the shopper did not state: {first}"
    );
    assert!(criteria.iter().all(|c| c["verified"] == false));

    // Products are candidates to research, never priced or stock-verified results.
    let products = first["plan"]["products"].as_array().unwrap();
    assert!(!products.is_empty());
    assert!(products.iter().all(|p| p["verified"] == false));
    assert!(products.iter().all(|p| p.get("price_cents").is_none()));
    assert_eq!(first["local_offers"]["status"], "not_requested");
    assert_eq!(first["local_offers"]["offers"], json!([]));
    assert_eq!(first["limits"]["max_model_requests"], 1);
    assert_eq!(
        first["limits"]["max_network_attempts"], 3,
        "one model request, one retry, and one plan-time search"
    );
    assert_eq!(first["limits"]["max_sources"], 5);
    let attempts = first["ember"]["network_attempts"].as_u64().unwrap();
    assert!(
        (1..=2).contains(&attempts),
        "attempts are reported, not capped: {attempts}"
    );
    assert_eq!(first["ember"]["mode"], "synthetic");
    assert_eq!(first["ember"]["purpose"], "planning");
    assert_eq!(first["ember"]["ok"], true);
    assert_eq!(first["ember"]["replayed"], false);
    assert!(first["ember"]["trace_id"].is_string());
    assert!(first["ember"]["network_attempts"].as_u64().unwrap() >= 1);
    assert_eq!(model_calls(app.clone()).await, 1);

    let (status, replay) = plan(app.clone(), input).await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["exploration_id"], first["exploration_id"]);
    assert_eq!(replay["plan"], first["plan"]);
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["ember"]["replayed"], true);
    assert_eq!(
        model_calls(app.clone()).await,
        1,
        "replay must not call the model"
    );

    // The saved exploration survives a new app instance on the same store.
    let (status, stored) = call(
        application(root.path()),
        "GET",
        &format!("/api/explore/{id}"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{stored}");
    assert_eq!(stored["plan"], first["plan"]);
    assert_eq!(stored["replayed"], true);

    let (status, _) = call(
        application(root.path()),
        "GET",
        "/api/explore/explore-synthetic-missing",
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn planning_keeps_bounded_unverified_leads_from_one_search_and_replays_them() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (status, created) = plan(app.clone(), json!({"query":VACUUM})).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let id = created["exploration_id"].as_str().unwrap().to_owned();
    assert_eq!(
        created["search_requests"], 1,
        "one bounded free search runs during planning"
    );
    assert_eq!(created["sources_status"]["outcome"], "ok", "{created}");
    assert_eq!(
        created["sources_status"]["query"], created["plan"]["search_queries"][0],
        "the plan's first query is the one searched"
    );

    let sources = created["sources"].as_array().unwrap();
    assert!(!sources.is_empty(), "the search leads are kept: {created}");
    assert!(sources.len() <= 5, "at most five leads: {created}");
    for source in sources {
        assert_eq!(source["kind"], "product_evidence", "{source}");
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
                .is_some_and(|at| at.ends_with('Z')),
            "the receipt time is recorded: {source}"
        );
        assert!(
            source.get("price_cents").is_none() && source.get("in_stock").is_none(),
            "a lead never carries verified price or stock: {source}"
        );
    }
    let urls = sources
        .iter()
        .filter_map(|source| source["url"].as_str())
        .collect::<Vec<_>>();
    let unique = urls.iter().collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), urls.len(), "a page is never shown twice");

    let (status, replay) = plan(app.clone(), json!({"query":VACUUM})).await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["sources"], created["sources"]);
    assert_eq!(
        replay["search_requests"], 0,
        "a saved plan is never searched again"
    );

    let (status, read) = call(
        application(root.path()),
        "GET",
        &format!("/api/explore/{id}"),
        Value::Null,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["replayed"], true);
    assert_eq!(read["sources"], created["sources"]);
    assert_eq!(read["sources_status"], created["sources_status"]);
    assert_eq!(read["search_requests"], 0, "a replay runs no search");
}

#[tokio::test]
async fn plan_search_outcomes_are_typed_and_never_fail_the_plan() {
    for (query, outcome) in [
        (NAMED, "rate_limited"),
        (NO_SNIPPET, "no_usable_results"),
        (NO_LEADS, "empty"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let app = application(root.path());
        let (status, body) = plan(app, json!({"query":query})).await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        assert_eq!(body["status"], "planned", "{query}: {body}");
        assert_eq!(body["sources"], json!([]), "{query}: {body}");
        assert_eq!(
            body["sources_status"]["outcome"], outcome,
            "{query}: {body}"
        );
        assert_eq!(
            body["sources_status"]["query"], body["plan"]["search_queries"][0],
            "{query}: {body}"
        );
        assert_eq!(body["search_requests"], 1, "{query}: {body}");
    }
}

#[tokio::test]
async fn concurrent_identical_requests_share_one_logical_plan() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let input = json!({"query":VACUUM,"idempotency_key":"vacuum-race"});
    let (left, right) = tokio::join!(plan(app.clone(), input.clone()), plan(app, input));
    assert_eq!(left.0, StatusCode::OK, "{}", left.1);
    assert_eq!(right.0, StatusCode::OK, "{}", right.1);
    assert_eq!(left.1["exploration_id"], right.1["exploration_id"]);
    assert_eq!(left.1["plan"], right.1["plan"]);
    assert_eq!(
        u8::from(left.1["replayed"].as_bool().unwrap())
            + u8::from(right.1["replayed"].as_bool().unwrap()),
        1,
        "exactly one request creates the plan and the other replays it"
    );
    assert_eq!(
        model_calls(application(root.path())).await,
        1,
        "a concurrent replay must not spend a second model call"
    );
}

#[tokio::test]
async fn idempotency_keys_are_scoped_to_the_canonical_request() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (status, first) = plan(
        app.clone(),
        json!({"query":VACUUM,"idempotency_key":"scoped-key"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{first}");

    // Whitespace normalization replays the same logical request.
    let (status, replay) = plan(
        app.clone(),
        json!({"query":"  cordless  vacuum for pet hair under $300 ","idempotency_key":"scoped-key"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["exploration_id"], first["exploration_id"]);
    assert_eq!(replay["replayed"], true);

    let (status, conflict) = plan(
        app.clone(),
        json!({"query":NAMED,"idempotency_key":"scoped-key"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"], "idempotency_conflict");
    assert_eq!(model_calls(app).await, 1);
}

#[tokio::test]
async fn optional_keys_derive_from_the_query_so_identical_requests_replay() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (status, first) = plan(app.clone(), json!({"query":VACUUM})).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, replay) = plan(app.clone(), json!({"query":VACUUM})).await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["exploration_id"], first["exploration_id"]);
    assert_eq!(replay["replayed"], true);
    assert_eq!(model_calls(app).await, 1);
}

#[tokio::test]
async fn named_model_queries_name_candidates_without_prices_or_stock() {
    let root = tempfile::tempdir().unwrap();
    let (status, body) = plan(application(root.path()), json!({"query":NAMED})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["synthetic"], true);
    let products = body["plan"]["products"].as_array().unwrap();
    let names: Vec<_> = products
        .iter()
        .filter_map(|p| p["title"].as_str())
        .collect();
    assert!(names.contains(&"Dyson V15 Detect"), "{body}");
    assert!(names.contains(&"Shark Stratos Cordless"), "{body}");
    assert!(products.iter().all(|p| p["kind"] == "named_model"));
    assert!(products.iter().all(|p| p["verified"] == false));
    let text = body.to_string().to_lowercase();
    for forbidden in ["price_cents", "stock", "in_stock", "availability"] {
        assert!(
            !text.contains(forbidden),
            "plan invents {forbidden}: {body}"
        );
    }
    assert_eq!(body["sources"], json!([]));
}

#[tokio::test]
async fn unrecorded_fake_queries_fail_closed_instead_of_inventing_a_plan() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    let (status, body) = plan(app.clone(), json!({"query":"gaming laptop under $1000"})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"], "synthetic_fixture_unavailable");
    assert!(
        body["available_fixtures"]
            .as_array()
            .is_some_and(|fixtures| !fixtures.is_empty())
    );
    assert_eq!(model_calls(app).await, 0);
}

#[tokio::test]
async fn mcp_exposes_an_authorized_planning_tool() {
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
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
        .find(|tool| tool["name"] == "plan_exploration")
        .expect("plan_exploration is listed");
    assert_eq!(tool["annotations"]["readOnlyHint"], false);
    assert_eq!(tool["annotations"]["openWorldHint"], true);

    let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
        "name":"plan_exploration","arguments":{"query":VACUUM}
    }});
    let (status, denied) = rpc(app.clone(), call.clone(), false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{denied}");
    assert_eq!(model_calls(app.clone()).await, 0);

    let (status, allowed) = rpc(app, call, true).await;
    assert_eq!(status, StatusCode::OK, "{allowed}");
    assert_eq!(allowed["result"]["isError"], false);
    assert_eq!(
        allowed["result"]["structuredContent"]["plan"]["category"]["id"],
        "cordless_vacuum"
    );
}
