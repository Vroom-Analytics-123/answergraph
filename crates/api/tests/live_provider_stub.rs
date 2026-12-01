//! The live provider path, proven against a stub on this machine.
//!
//! The app here is built in live mode: no fixtures, no scripted transport. It is pointed at a
//! local HTTP server that stands in for the Ember Responses endpoint and the Exa MCP endpoint, so
//! every assertion below is about bytes that really crossed a socket. The only canned values live
//! on the stub side; the product must return exactly what the stub answered, or nothing at all.

use answergraph_api::{Config, app};
use answergraph_providers::spend_guard::Ledger;
use answergraph_providers::trace;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

/// Both cases point the process-wide endpoint variables at their own stub, so they take turns.
static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const OPERATOR: &str = "stub-operator-token";
const API_KEY: &str = "stub-key-123";
const PRODUCT_A: &str = "Stub Bambino";
const PRODUCT_B: &str = "Stub Barista Express";
const SOURCE_A: &str = "https://example.com/stub-espresso-review";
const SOURCE_B: &str = "https://example.com/stub-kitchen-notes";

#[derive(Clone, Debug)]
struct Seen {
    path: String,
    auth: Option<String>,
    body: String,
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// One request as it arrived over the wire.
struct Wire {
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

/// Reads one HTTP/1.1 request: request line, lower-cased headers and the declared body.
fn read_http(stream: &mut TcpStream) -> Option<Wire> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        let Some(split) = find(&buffer, b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&buffer[..split]).to_string();
        let mut lines = head.split("\r\n");
        let path = lines.next()?.split_whitespace().nth(1)?.to_string();
        let headers: Vec<(String, String)> = lines
            .filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                Some((name.trim().to_ascii_lowercase(), value.trim().to_string()))
            })
            .collect();
        let length = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse::<usize>().ok())
            .unwrap_or(0);
        let mut body = buffer[split + 4..].to_vec();
        while body.len() < length {
            let read = stream.read(&mut chunk).ok()?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read]);
        }
        return Some(Wire {
            path,
            headers,
            body: String::from_utf8_lossy(&body).to_string(),
        });
    }
}

fn reply(stream: &mut TcpStream, status: u16, payload: &str) {
    let reason = if status == 200 { "OK" } else { "Error" };
    let message = format!(
        "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let _ = stream.write_all(message.as_bytes());
    let _ = stream.flush();
}

/// What the stub model proposes. This is the one and only place these values are written down.
fn proposed_plan() -> Value {
    json!({
        "category": {"id": "espresso-machines", "label": "Espresso machines"},
        "products": [
            {"title": PRODUCT_A, "kind": "named_model", "aliases": ["Bambino"], "reason": "Stub candidate for a small kitchen."},
            {"title": PRODUCT_B, "kind": "named_model", "aliases": [], "reason": "Stub candidate with a grinder."}
        ],
        "criteria": [
            {"id": "primary-use", "label": "Primary use", "kind": "feature",
             "value": {"text": "quiet milk drinks", "number": null, "unit": null, "currency": null, "amount_cents": null},
             "origin": "query", "why": "The shopper described the use."},
            {"id": "price-max", "label": "Budget ceiling", "kind": "price_max",
             "value": {"text": null, "number": null, "unit": null, "currency": "USD", "amount_cents": 50000},
             "origin": "query", "why": "A stated ceiling."},
            {"id": "footprint", "label": "Counter footprint", "kind": "numeric_max",
             "value": {"text": null, "number": 30.0, "unit": "cm", "currency": null, "amount_cents": null},
             "origin": "suggested", "why": "Small kitchens."}
        ],
        "search_queries": ["stub espresso machine review"],
        "assumptions": ["Stub assumption, labelled as such."],
        "unknowns": ["No stub price or stock was verified."]
    })
}

/// A Responses-API body carrying the proposal, shaped exactly as the client parses it.
fn ember_body() -> String {
    json!({
        "id": "resp_stub",
        "status": "completed",
        "output": [{"type": "message", "content": [{"type": "output_text", "text": proposed_plan().to_string()}]}],
        "usage": {"input_tokens": 900, "output_tokens": 450}
    })
    .to_string()
}

/// An Exa MCP JSON-RPC result carrying two leads, in the record format the parser reads.
fn exa_body() -> String {
    let records = format!(
        "Title: Stub espresso review\nURL: {SOURCE_A}\nPublished: 2026-01-02\nHighlights:\nStub highlight about espresso machines.\n---\nTitle: Stub kitchen notes\nURL: {SOURCE_B}\nHighlights:\nAnother stub highlight.\n"
    );
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": {"content": [{"type": "text", "text": records}]}
    })
    .to_string()
}

/// Starts the stub and returns its origin and the requests it received. `fail_searches` makes every
/// Exa call fail, so the failure path can be proven without touching the model's answer.
fn stub_server(fail_searches: bool) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the stub must bind a loopback port");
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let Some(Wire {
                path,
                headers,
                body,
            }) = read_http(&mut stream)
            else {
                continue;
            };
            record.lock().unwrap().push(Seen {
                path: path.clone(),
                auth: headers
                    .iter()
                    .find(|(name, _)| name == "authorization")
                    .map(|(_, value)| value.clone()),
                body: body.clone(),
            });
            let (status, payload) = if path.starts_with("/v1/responses") {
                if body.contains("boom") {
                    (
                        500,
                        json!({"error": {"message": "stub failure"}}).to_string(),
                    )
                } else {
                    (200, ember_body())
                }
            } else if path.starts_with("/mcp") {
                if fail_searches {
                    (503, "{}".to_owned())
                } else {
                    (200, exa_body())
                }
            } else {
                (404, "{}".to_owned())
            };
            reply(&mut stream, status, &payload);
        }
    });
    (origin, seen)
}

fn live_app(root: &tempfile::TempDir, public_writes: bool) -> axum::Router {
    let web = root.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(
        web.join("index.html"),
        "<!doctype html><title>fixture</title>",
    )
    .unwrap();
    app(Config {
        web,
        // Production is the live mode: `is_fake()` is false, so the provider path is the socket one.
        mode: trace::Mode::Production,
        ledger: Arc::new(Ledger::open(root.path().join("trace.db")).unwrap()),
        operator_token: Some(OPERATOR.to_owned()),
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes,
        trace_dir: root.path().into(),
        clock: Arc::new(|| 1_795_995_600),
    })
}

async fn body_json(response: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn post(path: &str, cookie: Option<&str>, body: &str) -> Request<Body> {
    let mut request = Request::post(path).header("content-type", "application/json");
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    request.body(Body::from(body.to_owned())).unwrap()
}

#[tokio::test]
async fn a_live_app_sends_the_ember_plan_and_exa_searches_and_returns_their_answer() {
    let _guard = ENV_LOCK.lock().await;
    let (origin, seen) = stub_server(false);
    // The live gates, and the loopback stand-ins for both provider endpoints.
    unsafe {
        std::env::set_var("EMBER_MODE", "live");
        std::env::set_var("ALLOW_LIVE_EMBER", "1");
        std::env::set_var("EMBER_BUCKET", "guide");
        std::env::set_var("EMBER_TOTAL_CEILING", "7");
        std::env::set_var("EMBER_API_KEY", API_KEY);
        std::env::set_var("EMBER_ENDPOINT", format!("{origin}/v1/responses"));
        std::env::set_var("EXA_ENDPOINT", format!("{origin}/mcp"));
    }
    let root = tempfile::tempdir().unwrap();
    let router = live_app(&root, true);

    // The status the chip renders from must say live, not synthetic.
    let status = router
        .clone()
        .oneshot(
            Request::get("/api/research/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    let status = body_json(status).await;
    assert_eq!(
        status["mode"], "live",
        "the chip reads live only from this field"
    );
    assert_eq!(status["authorized"], false);
    assert_eq!(
        status["public_writes"], true,
        "the hosted shape opens research to visitors"
    );
    assert_eq!(status["writes_available"], true);

    let signed = router
        .clone()
        .oneshot(post(
            "/api/operator/sign-in",
            None,
            &json!({ "token": OPERATOR }).to_string(),
        ))
        .await
        .unwrap();
    let cookie = signed
        .headers()
        .get("set-cookie")
        .expect("sign-in must set the operator cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    // The trace stays operator-only even though research is public.
    let anonymous = router
        .clone()
        .oneshot(Request::get("/api/trace").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let trace = router
        .clone()
        .oneshot(
            Request::get("/api/trace")
                .header("cookie", &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(trace.status(), StatusCode::OK);
    assert_eq!(body_json(trace).await["totals"]["total_cap"], "10.000000");

    // One intent in, one real plan out, with no operator credential at all.
    let planned = router
        .clone()
        .oneshot(post(
            "/api/explore/plan",
            None,
            &json!({ "query": "a quiet espresso machine for a small kitchen" }).to_string(),
        ))
        .await
        .unwrap();
    assert_eq!(planned.status(), StatusCode::OK);
    let plan = body_json(planned).await;
    assert_eq!(plan["synthetic"], false);
    assert_eq!(plan["plan"]["category"]["label"], "Espresso machines");
    assert_eq!(plan["plan"]["products"][0]["title"], PRODUCT_A);
    assert_eq!(plan["plan"]["products"][1]["title"], PRODUCT_B);
    assert_eq!(plan["plan"]["criteria"][1]["value"]["amount_cents"], 50_000);
    assert_eq!(plan["plan"]["criteria"][1]["kind"], "price_max");
    assert_eq!(plan["plan"]["criteria"][2]["value"]["number"], 30.0);
    assert_eq!(plan["plan"]["criteria"][2]["value"]["unit"], "cm");
    assert_eq!(
        plan["plan"]["unknowns"][0],
        "No stub price or stock was verified."
    );
    // Every candidate and criterion is still flagged unverified for the UI.
    assert_eq!(plan["plan"]["products"][0]["verified"], false);
    assert_eq!(plan["plan"]["criteria"][0]["verified"], false);
    assert_eq!(plan["ember"]["mode"], "live");

    // The Ember request really left the process: right endpoint, bearer key, the intent in the body.
    {
        let calls = seen.lock().unwrap();
        let ember = calls
            .iter()
            .find(|call| call.path.starts_with("/v1/responses"))
            .cloned()
            .expect("the plan request never reached the Ember stub");
        let expected = format!("Bearer {API_KEY}");
        assert_eq!(ember.auth.as_deref(), Some(expected.as_str()));
        assert!(
            ember.body.contains("muse-ember-1.0"),
            "the plan request must name the only model"
        );
        assert!(
            ember
                .body
                .contains("a quiet espresso machine for a small kitchen"),
            "the plan request must carry the shopper's intent"
        );
        assert!(
            ember.body.contains("product_exploration_plan"),
            "the plan request must carry the structured schema"
        );
    }

    // Planning runs one bounded search for its first query: that is the Exa tool call, not a fake.
    {
        let calls = seen.lock().unwrap();
        let searches: Vec<&Seen> = calls
            .iter()
            .filter(|call| call.path.starts_with("/mcp"))
            .collect();
        assert_eq!(searches.len(), 1, "planning makes exactly one search");
        let search: Value = serde_json::from_str(&searches[0].body).unwrap();
        assert_eq!(search["method"], "tools/call");
        assert_eq!(search["params"]["name"], "web_search_exa");
        assert_eq!(
            search["params"]["arguments"]["query"],
            "stub espresso machine review"
        );
    }

    // The research action sends the categorised searches and returns the stub's leads unmodified.
    let researched = router
        .clone()
        .oneshot(post(
            &format!(
                "/api/explore/{}/research",
                plan["exploration_id"].as_str().unwrap()
            ),
            None,
            "{}",
        ))
        .await
        .unwrap();
    assert_eq!(researched.status(), StatusCode::OK);
    let research = body_json(researched).await;
    assert_eq!(research["synthetic"], false);
    let sources = research["sources"].as_array().expect("sources array");
    assert!(!sources.is_empty(), "the stub returned leads");
    let urls: Vec<&str> = sources
        .iter()
        .filter_map(|source| source["url"].as_str())
        .collect();
    assert!(
        urls.contains(&SOURCE_A),
        "the stub's lead must survive unchanged"
    );
    assert!(
        urls.contains(&SOURCE_B),
        "the stub's second lead must survive unchanged"
    );
    assert!(sources.iter().all(|source| source["unverified"] == true));

    {
        let calls = seen.lock().unwrap();
        let searches = calls
            .iter()
            .filter(|call| call.path.starts_with("/mcp"))
            .count();
        assert_eq!(
            searches, 3,
            "one plan search plus the two research searches"
        );
    }
}

#[tokio::test]
async fn provider_failures_surface_as_errors_and_never_as_invented_data() {
    let _guard = ENV_LOCK.lock().await;
    let (origin, _seen) = stub_server(true);
    unsafe {
        std::env::set_var("EMBER_MODE", "live");
        std::env::set_var("ALLOW_LIVE_EMBER", "1");
        std::env::set_var("EMBER_BUCKET", "guide");
        std::env::set_var("EMBER_TOTAL_CEILING", "7");
        std::env::set_var("EMBER_API_KEY", API_KEY);
        std::env::set_var("EMBER_ENDPOINT", format!("{origin}/v1/responses"));
        std::env::set_var("EXA_ENDPOINT", format!("{origin}/mcp"));
    }
    let root = tempfile::tempdir().unwrap();
    let router = live_app(&root, false);
    let signed = router
        .clone()
        .oneshot(post(
            "/api/operator/sign-in",
            None,
            &json!({ "token": OPERATOR }).to_string(),
        ))
        .await
        .unwrap();
    let cookie = signed
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    // Ember refuses: the caller gets the provider failure, not a plan of the app's own making.
    let refused = router
        .clone()
        .oneshot(post(
            "/api/explore/plan",
            Some(&cookie),
            &json!({ "query": "boom espresso for a small kitchen" }).to_string(),
        ))
        .await
        .unwrap();
    assert!(
        refused.status().is_server_error(),
        "a provider refusal is a server error, got {}",
        refused.status()
    );
    let refused = body_json(refused).await;
    assert!(refused.get("plan").is_none(), "no plan may be invented");
    assert!(
        refused["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty()),
        "the failure must name itself"
    );

    // Search refuses: the research action reports the failure and returns no leads at all.
    let planned = router
        .clone()
        .oneshot(post(
            "/api/explore/plan",
            Some(&cookie),
            &json!({ "query": "espresso machine for a small kitchen" }).to_string(),
        ))
        .await
        .unwrap();
    assert_eq!(planned.status(), StatusCode::OK);
    let plan = body_json(planned).await;
    let researched = router
        .clone()
        .oneshot(post(
            &format!(
                "/api/explore/{}/research",
                plan["exploration_id"].as_str().unwrap()
            ),
            Some(&cookie),
            "{}",
        ))
        .await
        .unwrap();
    assert!(
        !researched.status().is_success(),
        "a failed search stage must not return success"
    );
    let researched = body_json(researched).await;
    assert!(
        researched["sources"].as_array().is_none_or(Vec::is_empty),
        "a failed search must not yield leads"
    );
}
