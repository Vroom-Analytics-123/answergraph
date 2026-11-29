//! Axum app: AD-8 endpoints over the deterministic core. No provider calls yet.

use answergraph_core::clarify::{self, IntentRequest, IntentResolution};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use tower_http::services::ServeDir;

pub fn app() -> Router {
    Router::new()
        .route("/api/resolve_intent", post(resolve_intent))
        .fallback_service(ServeDir::new("web/dist"))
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
