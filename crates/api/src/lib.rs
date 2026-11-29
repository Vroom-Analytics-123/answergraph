//! Axum app: AD-8 endpoints over the deterministic core. No provider calls yet.

use answergraph_core::clarify::{self, IntentRequest, IntentResolution};
use answergraph_providers::trace;
use axum::Json;
use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;
use tower_http::services::ServeDir;

/// The operator session cookie. The token is never stored in it: it holds per-session random ids.
pub const OPERATOR_COOKIE: &str = "answergraph_operator";
/// A sign-in is one short-lived page load, not an API caller.
const SESSION_TTL_SECONDS: u64 = 8 * 60 * 60;
/// A correct token is remembered this long, so the check is cheap but bounded.
const TOKEN_CACHE_SECONDS: u64 = 60;
/// The in-memory operator session limit; the oldest sessions go first.
const MAX_SESSIONS: usize = 16;

/// Everything the app needs that depends on the environment, so tests can start it in-process.
pub struct Config {
    /// The static `web/dist` directory.
    pub web: PathBuf,
    /// The server's mode: the page uses it for its test-mode banner.
    pub mode: trace::Mode,
    /// The spend guard and trace database.
    pub ledger: Arc<answergraph_providers::spend_guard::Ledger>,
    /// The operator credential. `None` denies every operator route.
    pub operator_token: Option<String>,
    /// Where the sanitized export is written.
    pub trace_dir: PathBuf,
    /// The clock the session and token cache use, in UNIX seconds.
    pub clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

/// Builds the app from `Config`. Every production entry point goes through [`app_from_env`].
pub fn app(config: Config) -> Router {
    let state = Arc::new(Operator {
        web: config.web.clone(),
        mode: config.mode,
        ledger: config.ledger,
        token: config.operator_token,
        trace_dir: config.trace_dir,
        clock: config.clock,
        sessions: Mutex::new(HashMap::new()),
        tokens: Mutex::new(HashMap::new()),
    });
    let operator = middleware::from_fn_with_state(Arc::clone(&state), require_operator);
    // Authorization is layered on the whole trace subtree, so even an unsupported method answers
    // 401 to an anonymous caller instead of confirming the route exists with a 405.
    Router::new()
        .nest(
            "/api/trace",
            Router::new()
                .route("/", get(operator_trace))
                .route("/export.jsonl", post(export_trace))
                .route_layer(operator),
        )
        .route("/api/resolve_intent", post(resolve_intent))
        .route("/api/operator/sign-in", post(sign_in))
        .route("/trace", get(trace_page))
        .fallback_service(ServeDir::new(config.web))
        .with_state(state)
}

/// The production app: mode, operator credential and trace path all come from the environment.
pub fn app_from_env() -> Result<Router, String> {
    let mode = trace::Mode::from_env()?;
    // Fake startup ignores TRACE_DB entirely, so it cannot relabel real records as synthetic.
    let scratch = mode
        .is_fake()
        .then(tempfile::tempdir)
        .transpose()
        .map_err(|error| error.to_string())?;
    let trace_db = if let Some(root) = &scratch {
        root.path().join("trace.db")
    } else {
        std::env::var(trace::TRACE_DB_ENV)
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(trace::DEFAULT_TRACE_DB))
    };
    if let Some(parent) = trace_db.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let ledger = answergraph_providers::spend_guard::Ledger::open(&trace_db)
        .map_err(|error| format!("trace database {trace_db:?}: {error}"))?;
    let trace_dir = trace_db
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let router = app(Config {
        web: PathBuf::from("web/dist"),
        mode,
        ledger: Arc::new(ledger),
        operator_token: std::env::var("OPERATOR_TOKEN")
            .ok()
            .filter(|token| !token.is_empty()),
        trace_dir,
        clock: Arc::new(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs())
        }),
    });
    Ok(if let Some(root) = scratch {
        router.layer(axum::Extension(Arc::new(root)))
    } else {
        router
    })
}

struct Operator {
    web: PathBuf,
    mode: trace::Mode,
    ledger: Arc<answergraph_providers::spend_guard::Ledger>,
    token: Option<String>,
    trace_dir: PathBuf,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// Session id -> expiry.
    sessions: Mutex<HashMap<String, u64>>,
    /// The credential's digest -> how long a successful comparison stays fresh.
    tokens: Mutex<HashMap<[u8; 32], u64>>,
}

#[derive(Deserialize)]
struct SignIn {
    token: String,
}

impl Operator {
    fn now(&self) -> u64 {
        (self.clock)()
    }

    /// A bearer token matches only an exactly equal credential; a page session matches a live
    /// session id. There is no fallback credential and no comparison that short-circuits.
    fn authorized(&self, request: &Request, token: Option<&str>) -> bool {
        let Some(expected) = self.token.as_deref() else {
            return false;
        };
        if let Some(presented) = token.filter(|token| !token.is_empty()) {
            if !self.token_recently_matched(presented, expected) {
                let matched = presented.as_bytes().ct_eq(expected.as_bytes()).into();
                if matched {
                    let until = self.now() + TOKEN_CACHE_SECONDS;
                    self.tokens
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .insert(Sha256::digest(presented.as_bytes()).into(), until);
                }
                return matched;
            }
            return true;
        }
        let Some(cookies) = request.headers().get(header::COOKIE) else {
            return false;
        };
        let Ok(cookies) = cookies.to_str() else {
            return false;
        };
        cookies
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='))
            .any(|(name, value)| {
                name == OPERATOR_COOKIE && {
                    let mut sessions = self
                        .sessions
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    sessions.retain(|_, expiry| *expiry > self.now());
                    sessions.contains_key(value.trim())
                }
            })
    }

    fn token_recently_matched(&self, presented: &str, expected: &str) -> bool {
        let digest: [u8; 32] = Sha256::digest(presented.as_bytes()).into();
        let expected_digest: [u8; 32] = Sha256::digest(expected.as_bytes()).into();
        let mut tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        tokens.retain(|_, until| *until > self.now());
        tokens.contains_key(&digest) && digest.ct_eq(&expected_digest).into()
    }

    fn new_session(&self) -> Option<String> {
        let mut random = [0u8; 32];
        let source = std::fs::File::open("/dev/urandom").ok()?;
        use std::io::Read;
        (&source).read_exact(&mut random).ok()?;
        let id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        sessions.retain(|_, expiry| *expiry > self.now());
        if sessions.len() >= MAX_SESSIONS {
            let oldest = sessions
                .iter()
                .min_by_key(|(_, expiry)| **expiry)
                .map(|(id, _)| id.clone());
            if let Some(oldest) = oldest {
                sessions.remove(&oldest);
            }
        }
        sessions.insert(id.clone(), self.now() + SESSION_TTL_SECONDS);
        Some(id)
    }
}

async fn require_operator(
    State(operator): State<Arc<Operator>>,
    request: Request,
    next: Next,
) -> Response {
    let bearer = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if operator.authorized(&request, bearer) {
        return next.run(request).await;
    }
    let mut response = (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "operator_sign_in_required" })),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    response
}

async fn sign_in(
    State(operator): State<Arc<Operator>>,
    axum::Json(sign_in): axum::Json<SignIn>,
) -> Response {
    let presented = sign_in.token;
    let matched = operator.token.as_deref().is_some_and(|expected| {
        operator.token_recently_matched(&presented, expected) || {
            let matched = presented.as_bytes().ct_eq(expected.as_bytes()).into();
            if matched {
                operator
                    .tokens
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .insert(
                        Sha256::digest(presented.as_bytes()).into(),
                        operator.now() + TOKEN_CACHE_SECONDS,
                    );
            }
            matched
        }
    });
    if !matched {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "operator_sign_in_required" })),
        )
            .into_response();
    }
    let Some(session) = operator.new_session() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "session_unavailable" })),
        )
            .into_response();
    };
    // A session cookie is not readable by scripts and does not travel to other sites.
    let cookie = format!(
        "{OPERATOR_COOKIE}={session}; Path=/; HttpOnly; SameSite=Strict; Max-Age={SESSION_TTL_SECONDS}"
    );
    let mut response = Redirect::to("/trace").into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("the cookie is header-safe"),
    );
    response
}

async fn operator_trace(State(operator): State<Arc<Operator>>) -> Json<Value> {
    let mut view = trace::summary(&operator.ledger, operator.mode);
    if operator.mode.is_fake()
        && let Value::Object(map) = &mut view
    {
        map.insert(
            "test_counter".to_owned(),
            json!({ "requests": operator.ledger.network_requests() }),
        );
    }
    Json(view)
}

async fn export_trace(State(operator): State<Arc<Operator>>) -> Response {
    let body = trace::export(&operator.ledger);
    let path = operator.trace_dir.join("export.jsonl");
    let write =
        std::fs::create_dir_all(&operator.trace_dir).and_then(|()| std::fs::write(&path, &body));
    match write {
        Ok(()) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/x-ndjson"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"answergraph-trace.jsonl\"",
                ),
            ],
            body,
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "export_unavailable" })),
        )
            .into_response(),
    }
}

/// `/trace` is the built app shell; the page itself decides whether to show data or sign-in.
async fn trace_page(State(operator): State<Arc<Operator>>) -> Response {
    let index = operator.web.join("index.html");
    match tokio::fs::read_to_string(&index).await {
        Ok(html) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            html,
        )
            .into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "web_build_missing" })),
        )
            .into_response(),
    }
}

async fn resolve_intent(
    Json(request): Json<IntentRequest>,
) -> Result<Json<IntentResolution>, (StatusCode, Json<Value>)> {
    clarify::resolve_intent(&request)
        .map(Json)
        .map_err(|error| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": error.kind(), "message": error.to_string() })),
            )
        })
}
