//! Axum app for one page: a search box, four guides, and a mind map over cited values.

mod catalog;
mod ember_guides;
mod gift;
mod live;
mod search;

use answergraph_providers::ember_client::MODEL;
use answergraph_providers::spend_guard::{Caps, Ledger};
use answergraph_providers::trace::{self, Mode};
use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;

/// Everything the app needs that depends on the environment, so tests can start it in-process.
pub struct Config {
    /// The static `web/dist` directory.
    pub web: PathBuf,
    pub mode: Mode,
    /// The Ember spend ledger and its trace database.
    pub ledger: Arc<Ledger>,
    pub caps: Caps,
    /// The clock the ledger's circuit uses, in UNIX seconds.
    pub clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

pub(crate) struct App {
    web: PathBuf,
    mode: Mode,
    ledger: Arc<Ledger>,
    caps: Caps,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

pub fn app(config: Config) -> Router {
    let web = config.web.clone();
    let state = Arc::new(App {
        web: config.web,
        mode: config.mode,
        ledger: config.ledger,
        caps: config.caps,
        clock: config.clock,
    });
    Router::new()
        .route("/api/search", post(search::search))
        .route("/api/ember/guide", post(ember_guides::build))
        .route("/api/guides", get(guides))
        .route("/api/status", get(status))
        .route("/", get(shell))
        .fallback_service(ServeDir::new(web))
        .with_state(state)
        .layer(CompressionLayer::new())
}

/// The production app: mode, ledger and caps all come from the environment.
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
    let ledger =
        Ledger::open(&trace_db).map_err(|error| format!("trace database {trace_db:?}: {error}"))?;
    let router = app(Config {
        web: PathBuf::from("web/dist"),
        mode,
        ledger: Arc::new(ledger),
        caps: hosted_caps()?,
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

/// The published allowance for this process. Absent configuration keeps the `$10` default;
/// an explicit hosted total may raise it to `HOSTED_TOTAL_CAP_MAX`, with a guide envelope that
/// fits inside it so the advertised total is actually reachable.
fn hosted_caps() -> Result<Caps, String> {
    use answergraph_providers::spend_guard::HOSTED_TOTAL_CAP_MAX;
    let Ok(total) = std::env::var("ANSWERGRAPH_HOSTED_BUDGET_USD") else {
        return Ok(Caps::published());
    };
    let total = total.trim();
    if total.is_empty() {
        return Ok(Caps::published());
    }
    let guide = std::env::var("ANSWERGRAPH_HOSTED_GUIDE_USD")
        .ok()
        .filter(|guide| !guide.trim().is_empty())
        .unwrap_or_else(|| total.to_owned());
    Caps::hosted(total, guide.trim()).ok_or_else(|| {
        format!(
            "ANSWERGRAPH_HOSTED_BUDGET_USD must be between 0 and {HOSTED_TOTAL_CAP_MAX}, \
             and ANSWERGRAPH_HOSTED_GUIDE_USD must not exceed the total"
        )
    })
}

async fn guides() -> Json<Value> {
    let mut index = catalog::guides_json();
    if let Some(object) = index.as_object_mut() {
        object.insert("gift".to_owned(), gift::cards_json());
        object.insert("gift_total".to_owned(), json!(gift::all().len()));
        object.insert("gift_source".to_owned(), json!(gift::source()));
        object.insert("gift_built".to_owned(), json!(gift::built()));
        object.insert("ember_guides".to_owned(), ember_guides::cards_json());
        object.insert(
            "ember_guides_total".to_owned(),
            json!(ember_guides::all().len()),
        );
        object.insert(
            "ember_guides_spent".to_owned(),
            json!(format!("{:.6}", ember_guides::spent())),
        );
        object.insert(
            "ember_guides_calls".to_owned(),
            json!(ember_guides::calls()),
        );
    }
    Json(index)
}

async fn status(State(app): State<Arc<App>>) -> Json<Value> {
    let totals = app.ledger.totals();
    Json(json!({
        "mode": if app.mode.is_fake() { "synthetic" } else { "live" },
        "model": MODEL,
        "caps": { "total": app.caps.total().to_string(), "guide": app.caps.guide().to_string() },
        "spent": totals.spent().to_string(),
        "searches": app.ledger.network_requests(),
    }))
}

async fn shell(State(app): State<Arc<App>>) -> Response {
    match tokio::fs::read_to_string(app.web.join("index.html")).await {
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
