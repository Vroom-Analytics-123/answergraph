use answergraph_api::{Config, app};
use answergraph_providers::{spend_guard::Ledger, trace};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

fn application() -> (Router, Arc<Ledger>, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let ledger = Arc::new(Ledger::open(root.path().join("trace.db")).unwrap());
    let router = app(Config {
        web: root.path().join("web"),
        mode: trace::Mode::Fake,
        ledger: Arc::clone(&ledger),
        operator_token: Some("mcp-test-secret".into()),
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: root.path().join("trace"),
        clock: Arc::new(|| 1_767_000_000),
    });
    (router, ledger, root)
}

async fn send(app: &Router, body: &str, headers: &[(&str, &str)]) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header("host", "localhost:3000")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-11-25");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    assert!(
        response
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );
    assert!(response.headers().get("mcp-session-id").is_none());
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn rpc(app: &Router, method: &str, params: Value) -> (StatusCode, Value) {
    send(
        app,
        &json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string(),
        &[],
    )
    .await
}

#[tokio::test]
async fn stateless_handshake_tools_and_read_errors_do_not_use_network() {
    let (app, ledger, _root) = application();
    let (status, initialized) = rpc(
        &app,
        "initialize",
        json!({
            "protocolVersion":"2025-11-25", "capabilities":{},
            "clientInfo":{"name":"test-client","version":"1"}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initialized["result"]["protocolVersion"], "2025-11-25");
    assert!(initialized["result"]["serverInfo"]["version"].is_string());
    assert!(initialized["result"]["capabilities"]["tools"].is_object());
    let (status, _) = send(
        &app,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(rpc(&app, "ping", json!({})).await.1["result"], json!({}));
    let (_, tools) = rpc(&app, "tools/list", json!({})).await;
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10);
    for name in [
        "resolve_intent",
        "find_guides",
        "get_guide",
        "compare_products",
        "explain_claim",
        "build_guide",
        "plan_exploration",
        "research_exploration",
        "search_local_offers",
        "propose_challenge",
    ] {
        assert!(tools.iter().any(|tool| tool["name"] == name));
    }
    let (_, resolved) = rpc(
        &app,
        "tools/call",
        json!({"name":"resolve_intent","arguments":{"intent":"hiking camera under $1000"}}),
    )
    .await;
    assert_eq!(resolved["result"]["isError"], false);
    assert!(resolved["result"]["structuredContent"].is_object());
    let (_, found) = rpc(
        &app,
        "tools/call",
        json!({"name":"find_guides","arguments":{}}),
    )
    .await;
    assert_eq!(found["result"]["isError"], false);
    let (status, missing) = rpc(
        &app,
        "tools/call",
        json!({"name":"get_guide","arguments":{"guide_id":"does-not-exist"}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(missing["result"]["isError"], true);
    assert_eq!(ledger.network_requests(), 0);
}

#[tokio::test]
async fn rejects_invalid_json_rpc_envelopes_and_unknown_tools() {
    let (app, _, _root) = application();
    for (body, code) in [
        ("{", -32700),
        ("[]", -32600),
        (r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#, -32600),
        (
            r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"build_guide"}}"#,
            -32600,
        ),
    ] {
        let (status, result) = send(&app, body, &[]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(result["error"]["code"], code, "{body}");
    }
    let (_, unknown) = rpc(
        &app,
        "tools/call",
        json!({"name":"no_such_tool","arguments":{}}),
    )
    .await;
    assert_eq!(unknown["error"]["code"], -32602);
    let (_, invalid) = rpc(
        &app,
        "tools/call",
        json!({"name":"get_guide","arguments":{"guide_id":"x","version":0}}),
    )
    .await;
    assert_eq!(invalid["result"]["isError"], true);
    let (_, unknown_method) = rpc(&app, "not/a/method", json!({})).await;
    assert_eq!(unknown_method["error"]["code"], -32601);
}

#[tokio::test]
async fn origin_checks_and_anonymous_writes_are_denied() {
    let (app, ledger, _root) = application();
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    for origin in [
        "https://attacker.example",
        "null",
        "http://localhost:4000",
        "http://localhost.evil:3000",
        "http://localhost:3000/path",
    ] {
        assert_eq!(
            send(
                &app,
                ping,
                &[("origin", origin), ("x-forwarded-host", "attacker.example")]
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        send(&app, ping, &[("origin", "http://localhost:3000")])
            .await
            .0,
        StatusCode::OK
    );
    for (name, arguments) in [
        (
            "build_guide",
            json!({"intent":"camera","idempotency_key":"test-build"}),
        ),
        (
            "propose_challenge",
            json!({"guide_id":"missing","expected_version":1,"subject_id":"camera","predicate":"weight_g","value":42,"source_url":"https://example.com/spec","idempotency_key":"test-challenge"}),
        ),
    ] {
        let (status, result) = rpc(
            &app,
            "tools/call",
            json!({"name":name,"arguments":arguments}),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(result["result"]["isError"], true);
        assert!(!result.to_string().contains("mcp-test-secret"));
    }
    assert_eq!(ledger.network_requests(), 0);
}

#[tokio::test]
async fn get_does_not_open_a_stream_and_unsupported_header_is_rejected() {
    let (app, _, _root) = application();
    let response = app
        .clone()
        .oneshot(Request::builder().uri("/mcp").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("content-type", "application/json")
                .header("mcp-protocol-version", "2099-01-01")
                .body(Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
