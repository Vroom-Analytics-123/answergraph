//! Stateless Streamable HTTP: JSON responses only, without an SSE stream or session ids.

use axum::{
    Json,
    body::to_bytes,
    extract::{Request, State},
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::sync::Arc;

const PROTOCOL: &str = "2025-11-25";

pub(super) async fn handle(
    State(state): State<Arc<super::Operator>>,
    request: Request,
) -> Response {
    if !valid_origin(&request, std::env::var("PUBLIC_ORIGIN").ok().as_deref()) {
        return error(
            StatusCode::FORBIDDEN,
            Value::Null,
            -32600,
            "Origin is not allowed.",
        );
    }
    let versions = request.headers().get_all("mcp-protocol-version");
    if versions.iter().count() > 1 || versions.iter().any(|version| version != PROTOCOL) {
        return error(
            StatusCode::BAD_REQUEST,
            Value::Null,
            -32600,
            "Unsupported MCP protocol version; use 2025-11-25.",
        );
    }
    if !request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
        })
    {
        return error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Value::Null,
            -32600,
            "Send application/json.",
        );
    }
    let bearer = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    let authorized = state.authorized(&request, bearer);
    let bytes = match to_bytes(request.into_body(), 1 << 20).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return error(
                StatusCode::PAYLOAD_TOO_LARGE,
                Value::Null,
                -32600,
                "Request body could not be read within the 1 MiB limit.",
            );
        }
    };
    let message: Value = match serde_json::from_slice(&bytes) {
        Ok(message) => message,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                Value::Null,
                -32700,
                "Invalid JSON.",
            );
        }
    };
    let Some(object) = message.as_object() else {
        return error(
            StatusCode::BAD_REQUEST,
            Value::Null,
            -32600,
            "Send one JSON-RPC request; batches are not supported.",
        );
    };
    let id = object.get("id");
    if object.get("jsonrpc") != Some(&json!("2.0"))
        || !object.get("method").is_some_and(Value::is_string)
        || id.is_some_and(|id| !(id.is_string() || id.is_i64() || id.is_u64()))
        || object
            .get("params")
            .is_some_and(|params| !params.is_object())
    {
        return error(
            StatusCode::BAD_REQUEST,
            Value::Null,
            -32600,
            "Invalid JSON-RPC request envelope.",
        );
    }
    let method = message["method"].as_str().unwrap();
    let params = object.get("params").cloned().unwrap_or_else(|| json!({}));
    let Some(id) = id.cloned() else {
        return if method.starts_with("notifications/") {
            StatusCode::ACCEPTED.into_response()
        } else {
            error(
                StatusCode::BAD_REQUEST,
                Value::Null,
                -32600,
                "Requests require a string or integer id.",
            )
        };
    };
    let result = match method {
        "initialize" => {
            if !params["protocolVersion"].is_string()
                || !params["capabilities"].is_object()
                || !params["clientInfo"]["name"].is_string()
                || !params["clientInfo"]["version"].is_string()
            {
                return error(
                    StatusCode::OK,
                    id,
                    -32602,
                    "initialize requires protocolVersion, capabilities, and clientInfo name/version.",
                );
            }
            json!({
                "protocolVersion": PROTOCOL,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "AnswerGraph", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Guide evidence is not certainty. Preserve unknown and stale fields and source provenance when explaining results. Builds and proposed corrections require operator authorization."
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return error(
                    StatusCode::OK,
                    id,
                    -32602,
                    "tools/call requires a tool name.",
                );
            };
            if !tools().iter().any(|tool| tool["name"] == name) {
                return error(
                    StatusCode::OK,
                    id,
                    -32602,
                    "Unknown tool; use tools/list for available tools.",
                );
            }
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if !arguments.is_object() {
                return error(
                    StatusCode::OK,
                    id,
                    -32602,
                    "Tool arguments must be an object.",
                );
            }
            match super::research::execute(state, name, arguments, authorized).await {
                Ok(value) => {
                    let mut result = json!({"content":[{"type":"text","text":value.to_string()}],"isError":false});
                    if value.is_object() {
                        result["structuredContent"] = value;
                    }
                    result
                }
                Err((status, _)) => {
                    // Backend errors may contain database paths or provider details; never forward them.
                    let message = match status {
                        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                            "Operator authorization is required for this tool. Sign in or supply the configured bearer credential."
                        }
                        StatusCode::NOT_FOUND => {
                            "The requested guide, exploration, version, or subject was not found. Use find_guides and get_guide, or plan_exploration, to select existing identifiers."
                        }
                        StatusCode::CONFLICT => {
                            "The guide version or idempotency key conflicts with current state. Read the current guide before retrying."
                        }
                        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => {
                            "Tool arguments are invalid. Check the required fields, types, and allowed values in tools/list."
                        }
                        _ => {
                            "The tool could not complete. No result is available; try again later or contact the operator."
                        }
                    };
                    let result = json!({"content":[{"type":"text","text":message}],"isError":true});
                    let status = if status == StatusCode::UNAUTHORIZED {
                        status
                    } else {
                        StatusCode::OK
                    };
                    let mut response = (
                        status,
                        Json(json!({"jsonrpc":"2.0","id":id,"result":result})),
                    )
                        .into_response();
                    if status == StatusCode::UNAUTHORIZED {
                        response
                            .headers_mut()
                            .insert(header::WWW_AUTHENTICATE, "Bearer".parse().unwrap());
                    }
                    return response;
                }
            }
        }
        _ => return error(StatusCode::OK, id, -32601, "Method not found."),
    };
    Json(json!({"jsonrpc":"2.0","id":id,"result":result})).into_response()
}

fn error(status: StatusCode, id: Value, code: i64, message: &str) -> Response {
    (
        status,
        Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})),
    )
        .into_response()
}

fn valid_origin(request: &Request, public_origin: Option<&str>) -> bool {
    let mut origins = request.headers().get_all(header::ORIGIN).iter();
    let Some(origin) = origins.next() else {
        return true;
    };
    if origins.next().is_some() {
        return false;
    }
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    if public_origin.is_some_and(|configured| !configured.is_empty() && configured == origin) {
        return true;
    }
    let Ok(uri) = origin.parse::<Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    if !matches!(uri.scheme_str(), Some("http" | "https"))
        || origin != format!("{}://{}", uri.scheme_str().unwrap(), authority)
        || authority.as_str().contains('@')
    {
        return false;
    }
    let host = authority.host();
    let loopback = host.eq_ignore_ascii_case("localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    let mut hosts = request.headers().get_all(header::HOST).iter();
    loopback
        && hosts.next().and_then(|host| host.to_str().ok()) == Some(authority.as_str())
        && hosts.next().is_none()
}

fn tools() -> Vec<Value> {
    let string = json!({"type":"string","minLength":1});
    let version = json!({"type":"integer","minimum":1});
    let answers = json!({"type":"array","items":{"type":"object","properties":{
        "question":{"type":"string","enum":["budget","primary_use","priority"]},"value":{"type":"string"}
    },"required":["question","value"],"additionalProperties":false}});
    let skipped = json!({"type":"array","items":{"type":"string","enum":["budget","primary_use","priority"]}});
    vec![
        tool(
            "resolve_intent",
            "Resolve a shopping intent into supported constraints and clarification questions without network calls. Unknown constraints remain unset; skipped questions record assumptions.",
            json!({"intent":string,"answers":answers,"skipped":skipped}),
            &["intent"],
            true,
            false,
        ),
        tool(
            "find_guides",
            "Find saved guides, optionally filtered by query. This searches existing guides, not the web; use build_guide only when new research is needed.",
            json!({"query":{"type":"string"}}),
            &[],
            true,
            false,
        ),
        tool(
            "get_guide",
            "Read a saved guide by guide_id and optional positive version; omitting version selects the current version. Evidence is not certainty: retain unknown/stale fields and provenance.",
            json!({"guide_id":string,"version":version}),
            &["guide_id"],
            true,
            false,
        ),
        tool(
            "compare_products",
            "Compare products in a saved guide for one priority. Report tradeoffs and missing or stale evidence, not guaranteed superiority.",
            json!({"guide_id":string,"priority":{"type":"string","enum":["portability","video_quality","image_quality","low_light"]}}),
            &["guide_id", "priority"],
            true,
            false,
        ),
        tool(
            "explain_claim",
            "Read evidence and provenance for a subject in a saved guide. Source support is not certainty; explain conflicts, unknown values, and freshness limits.",
            json!({"guide_id":string,"subject_id":string}),
            &["guide_id", "subject_id"],
            true,
            false,
        ),
        tool(
            "build_guide",
            "Research and save a guide for an intent. Requires operator authorization and may use network sources and paid model calls within server limits. Reuse the same idempotency_key only for retries of the same request. New research does not guarantee fresher evidence or greater certainty.",
            json!({"intent":string,"answers":answers,"skipped":skipped,"idempotency_key":string}),
            &["intent", "idempotency_key"],
            false,
            true,
        ),
        tool(
            "plan_exploration",
            "Plan a product exploration from a free-form query, including a category, candidate products, typed criteria and search queries. Requires operator authorization and may use one paid model request. Criteria and products are unverified suggestions, not specifications, prices or stock. Location is not accepted here; local offers are a separate explicit action.",
            json!({"query":{"type":"string","minLength":3,"maxLength":512},"idempotency_key":{"type":"string","minLength":1,"maxLength":128}}),
            &["query"],
            false,
            true,
        ),
        tool(
            "research_exploration",
            "Retrieve bounded, unverified web discovery leads for a saved exploration: one explicit Wikipedia/category query and one product-evidence query, at most five leads. Requires operator authorization. Leads are snippets with a receipt time, never accepted specifications, prices or guaranteed stock. Repeating the call replays stored leads without new searches.",
            json!({"exploration_id":string}),
            &["exploration_id"],
            false,
            true,
        ),
        tool(
            "search_local_offers",
            "Run one explicit, consented local retailer search for a saved exploration using a coarse city or postcode plus an ISO alpha-2 country. Requires operator authorization. Nothing is stored or replayed. Returns at most five unverified snippets with receipt times and, only when unambiguously stated, a price and currency; never confirmed stock. No GPS, street address, result-URL fetch or model call.",
            json!({"exploration_id":string,"city":{"type":"string","maxLength":64},"postcode":{"type":"string","maxLength":12},"country":{"type":"string","minLength":2,"maxLength":2},"consent":{"type":"boolean"}}),
            &["exploration_id", "country", "consent"],
            false,
            true,
        ),
        tool(
            "propose_challenge",
            "Evaluate a sourced correction against expected_version. Requires operator authorization. Use numbers for weight, megapixels, IBIS stops and 4K FPS; strings for lens mount and sensor format; boolean for weather sealing. Only the guide camera's supported Wikipedia URL is accepted. Community-only numeric proposals leave the guide unchanged; compatibility/weather proposals require human review. Reuse idempotency_key only for retries of this proposal.",
            json!({"guide_id":string,"expected_version":version,"subject_id":string,"predicate":{"type":"string","enum":["weight","sensor_megapixels","ibis_stops","max_video_fps_4k","lens_mount","sensor_format","weather_sealed"]},"value":{"type":["number","string","boolean"]},"source_url":{"type":"string","format":"uri"},"idempotency_key":string,"explanation":{"type":"string"}}),
            &[
                "guide_id",
                "expected_version",
                "subject_id",
                "predicate",
                "value",
                "source_url",
                "idempotency_key",
            ],
            false,
            true,
        ),
    ]
}

fn tool(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    read_only: bool,
    open_world: bool,
) -> Value {
    json!({
        "name":name,"description":description,
        "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":read_only,"destructiveHint":false,"openWorldHint":open_world}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_origin_is_exact_and_forwarded_headers_are_not_trusted() {
        let request = Request::builder()
            .header("host", "app.internal")
            .header("origin", "https://answergraph.example")
            .header("x-forwarded-host", "answergraph.example")
            .body(axum::body::Body::empty())
            .unwrap();
        assert!(valid_origin(&request, Some("https://answergraph.example")));
        assert!(!valid_origin(&request, Some("https://other.example")));
        assert!(!valid_origin(&request, None));
    }

    #[test]
    fn loopback_origins_require_the_exact_request_host() {
        for host in ["localhost:3000", "127.0.0.1:3000", "[::1]:3000"] {
            let request = Request::builder()
                .header("host", host)
                .header("origin", format!("http://{host}"))
                .body(axum::body::Body::empty())
                .unwrap();
            assert!(valid_origin(&request, None), "{host}");
        }
        let request = Request::builder()
            .header("host", "evil@localhost:3000")
            .header("origin", "http://evil@localhost:3000")
            .body(axum::body::Body::empty())
            .unwrap();
        assert!(!valid_origin(&request, None));
        let request = Request::builder()
            .header("host", "localhost:3000")
            .header("origin", "http://localhost:3000")
            .header("origin", "https://attacker.example")
            .body(axum::body::Body::empty())
            .unwrap();
        assert!(!valid_origin(&request, None));
    }
}
