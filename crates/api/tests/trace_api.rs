//! Story 1.3: operator-only `/trace` API, fake-mode test counter, sanitized export.
//!
//! The whole app is started in-process on an ephemeral port in fake mode with a scratch trace,
//! so the public contract (cookies, status codes, JSON shape) is exercised over real HTTP.

use answergraph_api::{Config, OPERATOR_COOKIE, app};
use answergraph_providers::spend_guard::Ledger;
use answergraph_providers::trace;
use serde_json::Value;
use std::sync::Arc;

struct Server {
    base: String,
    trace: std::path::PathBuf,
    _task: tokio::task::JoinHandle<()>,
    _root: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        self._task.abort();
    }
}

async fn start(operator_token: Option<&str>) -> (Server, Arc<Ledger>) {
    start_mode(operator_token, trace::Mode::Fake).await
}

async fn start_mode(operator_token: Option<&str>, mode: trace::Mode) -> (Server, Arc<Ledger>) {
    let root = tempfile::tempdir().unwrap();
    let trace = root.path().join("trace");
    std::fs::create_dir_all(&trace).unwrap();
    let web = root.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(
        web.join("index.html"),
        "<!doctype html><div id=\"root\"></div>",
    )
    .unwrap();
    let ledger = Arc::new(Ledger::open(root.path().join("trace.db")).unwrap());
    let application = app(Config {
        web,
        mode,
        ledger: Arc::clone(&ledger),
        operator_token: operator_token.map(str::to_owned),
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: trace.clone(),
        clock: Arc::new(|| 1_767_000_000),
    });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, application).await.unwrap();
    });
    (
        Server {
            base,
            trace,
            _task: task,
            _root: root,
        },
        ledger,
    )
}

async fn get(server: &Server, path: &str, cookie: Option<&str>) -> (u16, String) {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let mut request = client.get(format!("{}{path}", server.base));
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.text().await.unwrap())
}

async fn post(server: &Server, path: &str, cookie: Option<&str>) -> reqwest::Response {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let mut request = client.post(format!("{}{path}", server.base));
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    request.send().await.unwrap()
}

async fn sign_in_request(server: &Server, token: &str) -> reqwest::Response {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
        .post(format!("{}/api/operator/sign-in", server.base))
        .json(&serde_json::json!({ "token": token }))
        .send()
        .await
        .unwrap()
}

/// Signs in the way an operator would and returns the `name=value` cookie pair.
async fn sign_in(server: &Server, token: &str) -> String {
    let response = sign_in_request(server, token).await;
    assert_eq!(response.status(), 303, "sign-in redirects back to /trace");
    assert_eq!(
        response.headers().get(reqwest::header::LOCATION).unwrap(),
        "/trace"
    );
    let cookie = response
        .headers()
        .get(reqwest::header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    let pair = cookie.split(';').next().unwrap().to_owned();
    assert!(pair.starts_with(&format!("{OPERATOR_COOKIE}=")));
    assert!(
        cookie.contains("HttpOnly"),
        "the operator cookie is not readable by scripts"
    );
    pair
}

#[tokio::test]
async fn a_page_request_without_a_session_cannot_read_trace_data() {
    let (server, _) = start(Some("fixture-operator-token")).await;
    for cookie in [
        None,
        Some("operator=not-the-token"),
        Some("operator=gho-reviewer-token"),
    ] {
        let (status, _) = get(&server, "/api/trace", cookie).await;
        assert_eq!(status, 401, "cookie {cookie:?}");
        let (status, _) = get(&server, "/api/trace/export.jsonl", cookie).await;
        assert_eq!(status, 401, "cookie {cookie:?} cannot export");
    }
    assert_eq!(
        get(&server, "/trace", None).await.0,
        200,
        "the page shell is public; only its data is protected"
    );
    assert!(
        !server.trace.join("export.jsonl").exists(),
        "a denied export writes nothing"
    );
}

#[tokio::test]
async fn a_bearer_token_export_is_a_post_without_a_new_session() {
    let (server, _) = start(Some("fixture-operator-token")).await;
    let client = reqwest::Client::new();
    let url = format!("{}/api/trace", server.base);
    let denied = client.get(&url).send().await.unwrap();
    assert_eq!(denied.status(), 401);
    let denied = client
        .get(&url)
        .bearer_auth("gho-reviewer-token")
        .send()
        .await
        .unwrap();
    assert_eq!(
        denied.status(),
        401,
        "the reviewer portal token is not application authorization"
    );
    let allowed = client
        .get(&url)
        .bearer_auth("fixture-operator-token")
        .send()
        .await
        .unwrap();
    assert_eq!(allowed.status(), 200);
    let export = client
        .post(format!("{}/api/trace/export.jsonl", server.base))
        .bearer_auth("fixture-operator-token")
        .send()
        .await
        .unwrap();
    assert_eq!(
        export.status(),
        200,
        "the export is a state-changing write, so it is POST"
    );
    assert!(
        !export.headers().contains_key(reqwest::header::SET_COOKIE),
        "export does not rotate the session"
    );
}

#[tokio::test]
async fn no_configured_operator_token_denies_everyone_in_fake_mode() {
    {
        let mode = trace::Mode::Fake;
        let (server, _) = start(None).await;
        let (status, _) = get(&server, "/api/trace", None).await;
        assert_eq!(status, 401, "{mode:?} without a credential");
        let (status, body) = get(&server, "/trace", None).await;
        // The page shell is public like every static page; without a credential it must not
        // contain the operator console (the earlier conflict with this assertion is resolved).
        assert_eq!(status, 200, "{mode:?} serves only the public shell");
        assert!(
            !body.contains("Export JSONL"),
            "{mode:?} leaks no operator control"
        );
        let status = sign_in_request(&server, "fixture-operator-token")
            .await
            .status()
            .as_u16();
        assert_eq!(status, 401, "{mode:?} has no fallback credential");
        let client = reqwest::Client::new();
        let status = client
            .get(format!("{}/api/trace", server.base))
            .bearer_auth("")
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(status, 401);
    }
}

#[tokio::test]
async fn an_operator_sees_rows_totals_against_both_caps_and_a_fake_mode_banner() {
    let (server, ledger) = start(Some("fixture-operator-token")).await;
    let stamp = ledger
        .reserve(
            "extraction",
            "guide",
            100_000,
            1_000,
            &pricing(),
            &answergraph_providers::spend_guard::Caps::published(),
        )
        .unwrap();
    let trace_id = ledger.begin(&stamp, "extraction").unwrap();
    ledger
        .finish(
            &trace_id,
            "ok",
            Some(answergraph_providers::spend_guard::Usage {
                input_tokens: 90_000,
                cached_input_tokens: 0,
                output_tokens: 200,
            }),
            &pricing(),
        )
        .unwrap();

    let cookie = sign_in(&server, "fixture-operator-token").await;
    let (status, body) = get(&server, "/api/trace", Some(&cookie)).await;
    assert_eq!(status, 200, "{}", status);
    let view: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        view["mode"], "fake",
        "the page can show a fake-mode banner only from real server mode"
    );
    assert_eq!(view["totals"]["total_spend"], "0.009100");
    assert_eq!(view["totals"]["total_cap"], "10.000000");
    assert_eq!(view["totals"]["guide_spend"], "0.009100");
    assert_eq!(view["totals"]["guide_cap"], "7.000000");
    assert_eq!(view["calls"][0]["call_id"], stamp.call_id);
    assert_eq!(view["calls"][0]["outcome"], "ok");
}

fn pricing() -> answergraph_providers::ember_cost::Pricing {
    answergraph_providers::ember_cost::Pricing::new("0.10", "0.004", "0.50").unwrap()
}

#[tokio::test]
async fn operator_credential_never_appears_in_the_request_target() {
    let (server, _) = start(Some("fixture-operator-token")).await;
    assert_eq!(
        sign_in_request(&server, "fixture-operator-token")
            .await
            .status(),
        303
    );
    assert_eq!(
        post(
            &server,
            "/api/operator/sign-in?token=fixture-operator-token",
            None
        )
        .await
        .status(),
        415,
        "a credential in the request target is not accepted"
    );
}

#[tokio::test]
async fn production_operator_summary_has_no_test_counter() {
    let (server, _) = start_mode(Some("fixture-operator-token"), trace::Mode::Production).await;
    let cookie = sign_in(&server, "fixture-operator-token").await;
    let (status, body) = get(&server, "/api/trace", Some(&cookie)).await;
    assert_eq!(status, 200);
    let view: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(view["mode"], "live");
    assert!(view.get("test_counter").is_none());
}

#[tokio::test]
async fn fake_startup_never_opens_a_configured_real_trace_database() {
    if std::env::var("TRACE_STARTUP_CHILD").as_deref() != Ok("1") {
        let root = tempfile::tempdir().unwrap();
        let database = root.path().join("real.db");
        let ledger = Ledger::open(&database).unwrap();
        ledger
            .prior_spend("0.85", "synthetic prior spend sentinel")
            .unwrap();
        drop(ledger);
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "fake_startup_never_opens_a_configured_real_trace_database",
                "--nocapture",
            ])
            .env("TRACE_STARTUP_CHILD", "1")
            .env("EMBER_MODE", "fake")
            .env("TRACE_DB", &database)
            .env("OPERATOR_TOKEN", "fixture-operator-token")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert_eq!(
            Ledger::open(&database)
                .unwrap()
                .totals()
                .prior()
                .to_string(),
            "0.850000"
        );
        return;
    }
    let application = answergraph_api::app_from_env().unwrap();
    use tower::ServiceExt;
    let response = application
        .oneshot(
            axum::http::Request::builder()
                .uri("/api/trace")
                .header("authorization", "Bearer fixture-operator-token")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 1_000_000)
        .await
        .unwrap();
    let view: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(view["mode"], "fake");
    assert_eq!(view["totals"]["prior"], "0.000000");
    assert_eq!(view["calls"], serde_json::json!([]));
}
