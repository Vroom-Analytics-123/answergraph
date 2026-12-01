//! Free discovery search through Exa's official keyless MCP endpoint.
//!
//! This is a bounded discovery index, not a licensed source: every result is an
//! unverified lead with a receipt time, and no returned URL is fetched here. The
//! registry/SSRF policy in [`crate::retriever`] is untouched; the only outbound
//! request is the fixed Exa endpoint.

use crate::retriever::is_public_ip;
use crate::text;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

const ENDPOINT: &str = "https://mcp.exa.ai/mcp";
const TOOL: &str = "web_search_exa";
const USER_AGENT: &str = "AnswerGraphBot/0.1 (+https://github.com/vroom-analytics-123/answergraph)";
/// One narrow product-evidence objective for every call; retailer offers are price
/// leads, not authority, and nothing here makes a snippet verified.
const OBJECTIVE: &str = "Rank first-party manufacturer product pages and independent professional \
reviews that state specifications, measured performance and prices for the product or category in \
the query. Also include retailer or marketplace offer pages as unverified dated price leads with \
their listed price and currency. Exclude forum threads, video-only pages and unrelated products.";
const MAX_QUERY_CHARS: usize = 512;
const MAX_RESULTS: usize = 5;
const MAX_TEXT_CHARS: usize = 2_000;
const MAX_RESPONSE_BYTES: usize = 1_048_576;
const TIMEOUT: Duration = Duration::from_secs(15);

/// One unverified discovery hit. `text` is a bounded excerpt, never a licensed snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub text: String,
    /// RFC 3339 receipt time for the whole response, not the page's own date.
    pub observed_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    EmptyQuery,
    QueryTooLong {
        chars: usize,
        max: usize,
    },
    /// HTTP 429 from the free endpoint; callers should surface it, not retry in a loop.
    RateLimited,
    Timeout,
    HttpStatus(u16),
    ResponseTooLarge(usize),
    MalformedResponse(String),
    ServiceError {
        code: i64,
        message: String,
    },
    ToolError(String),
    /// Records arrived but none had a safe public HTTPS URL.
    NoUsableResults {
        returned: usize,
    },
    Transport(String),
}

impl fmt::Display for SearchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyQuery => formatter.write_str("search query is empty"),
            Self::QueryTooLong { chars, max } => {
                write!(
                    formatter,
                    "search query is {chars} characters; the limit is {max}"
                )
            }
            Self::RateLimited => formatter.write_str("the free search endpoint is rate limited"),
            Self::Timeout => formatter.write_str("search timed out"),
            Self::HttpStatus(status) => write!(formatter, "search returned HTTP {status}"),
            Self::ResponseTooLarge(limit) => {
                write!(formatter, "search response exceeds the {limit}-byte limit")
            }
            Self::MalformedResponse(reason) => {
                write!(formatter, "malformed search response: {reason}")
            }
            Self::ServiceError { code, message } => {
                write!(formatter, "search service error {code}: {message}")
            }
            Self::ToolError(message) => write!(formatter, "search tool error: {message}"),
            Self::NoUsableResults { returned } => {
                write!(
                    formatter,
                    "{returned} search results arrived but none had a safe public HTTPS URL"
                )
            }
            Self::Transport(message) => write!(formatter, "search transport error: {message}"),
        }
    }
}

impl std::error::Error for SearchError {}

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub body: String,
    pub timeout: Duration,
}

pub struct SearchResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

/// One POST to the fixed Exa MCP endpoint. Tests script this instead of the network.
pub trait SearchTransport: Send + Sync {
    fn post(
        &self,
        request: SearchRequest,
    ) -> impl Future<Output = Result<SearchResponse, SearchError>> + Send;
}

pub struct HttpSearchTransport;

impl SearchTransport for HttpSearchTransport {
    async fn post(&self, request: SearchRequest) -> Result<SearchResponse, SearchError> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(request.timeout)
            .user_agent(USER_AGENT)
            .build()
            .map_err(|error| SearchError::Transport(error.to_string()))?;
        let response = client
            .post(loopback_endpoint())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .headers(match exa_key(std::env::var("EXA_API_KEY").ok()) {
                Some(key) => {
                    let mut headers = reqwest::header::HeaderMap::new();
                    headers.insert(
                        "x-api-key",
                        reqwest::header::HeaderValue::from_str(&key).map_err(|_| {
                            SearchError::Transport("invalid EXA_API_KEY".to_owned())
                        })?,
                    );
                    headers
                }
                None => reqwest::header::HeaderMap::new(),
            })
            .body(request.body)
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    SearchError::Timeout
                } else {
                    SearchError::Transport(error.to_string())
                }
            })?;
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();
        if !(200..300).contains(&status) {
            return Ok(SearchResponse {
                status,
                content_type,
                body: Vec::new(),
            });
        }
        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|error| SearchError::Transport(error.to_string()))?;
            if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(SearchError::ResponseTooLarge(MAX_RESPONSE_BYTES));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(SearchResponse {
            status,
            content_type,
            body,
        })
    }
}

/// A stub on this machine may stand in for the fixed endpoint; anything else is ignored, so a
/// search can never be redirected off-host. Production leaves the variable unset.
fn loopback_endpoint() -> String {
    let Ok(raw) = std::env::var("EXA_ENDPOINT") else {
        return ENDPOINT.to_owned();
    };
    let raw = raw.trim();
    let Some(rest) = raw.strip_prefix("http://") else {
        return ENDPOINT.to_owned();
    };
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    let host = authority
        .rsplit_once(':')
        .map(|(host, _)| host)
        .unwrap_or(authority);
    match host {
        "127.0.0.1" | "localhost" | "[::1]" => raw.to_owned(),
        _ => ENDPOINT.to_owned(),
    }
}

/// A trimmed, non-empty Exa API key. Absent or blank means keyless, which stays rate-limited.
fn exa_key(raw: Option<String>) -> Option<String> {
    raw.map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
}

pub struct SearchClient<T = HttpSearchTransport> {
    transport: T,
}

impl SearchClient<HttpSearchTransport> {
    pub fn new() -> Self {
        Self {
            transport: HttpSearchTransport,
        }
    }
}

impl Default for SearchClient<HttpSearchTransport> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: SearchTransport> SearchClient<T> {
    pub fn with_transport(transport: T) -> Self {
        Self { transport }
    }

    pub async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        let query = query.trim();
        if query.is_empty() {
            return Err(SearchError::EmptyQuery);
        }
        let chars = query.chars().count();
        if chars > MAX_QUERY_CHARS {
            return Err(SearchError::QueryTooLong {
                chars,
                max: MAX_QUERY_CHARS,
            });
        }
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": TOOL,
                "arguments": {
                    "query": query,
                    "objective": OBJECTIVE,
                    "numResults": MAX_RESULTS,
                }
            }
        })
        .to_string();
        let response = self
            .transport
            .post(SearchRequest {
                body,
                timeout: TIMEOUT,
            })
            .await?;
        if response.status == 429 {
            return Err(SearchError::RateLimited);
        }
        if !(200..300).contains(&response.status) {
            return Err(SearchError::HttpStatus(response.status));
        }
        if response.body.len() > MAX_RESPONSE_BYTES {
            return Err(SearchError::ResponseTooLarge(MAX_RESPONSE_BYTES));
        }
        let message = rpc_message(&response.body, &response.content_type)?;
        results_from_message(message)
    }
}

/// Search the free discovery index. Results are unverified leads; see [`SearchResult`].
pub async fn web_search(query: &str) -> Result<Vec<SearchResult>, SearchError> {
    SearchClient::new().search(query).await
}

fn rpc_message(body: &[u8], content_type: &str) -> Result<Value, SearchError> {
    let text = std::str::from_utf8(body)
        .map_err(|_| SearchError::MalformedResponse("response is not UTF-8".into()))?;
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        return serde_json::from_str(trimmed)
            .map_err(|error| SearchError::MalformedResponse(format!("invalid JSON: {error}")));
    }
    if content_type.to_ascii_lowercase().contains("event-stream")
        || trimmed.starts_with("event:")
        || trimmed.starts_with("data:")
    {
        return parse_sse(text);
    }
    Err(SearchError::MalformedResponse(
        "unrecognized response body".into(),
    ))
}

fn parse_sse(text: &str) -> Result<Value, SearchError> {
    let mut events = Vec::new();
    let mut data = String::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            if !data.is_empty() {
                events.push(std::mem::take(&mut data));
            }
            continue;
        }
        if let Some(value) = line.strip_prefix("data:") {
            data.push_str(value.trim_start());
            data.push('\n');
        }
    }
    if !data.is_empty() {
        events.push(data);
    }
    let mut failure = None;
    for event in events {
        match serde_json::from_str::<Value>(&event) {
            Ok(message) if message.get("result").is_some() || message.get("error").is_some() => {
                return Ok(message);
            }
            Ok(_) => {
                failure = Some(SearchError::MalformedResponse(
                    "SSE event is not a JSON-RPC result".into(),
                ));
            }
            Err(error) => {
                failure = Some(SearchError::MalformedResponse(format!(
                    "invalid SSE JSON: {error}"
                )));
            }
        }
    }
    Err(failure.unwrap_or_else(|| SearchError::MalformedResponse("no SSE data events".into())))
}

fn results_from_message(message: Value) -> Result<Vec<SearchResult>, SearchError> {
    if let Some(error) = message.get("error") {
        let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
        let text = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unknown error");
        return Err(SearchError::ServiceError {
            code,
            message: bound(text, 500),
        });
    }
    let result = message
        .get("result")
        .ok_or_else(|| SearchError::MalformedResponse("missing JSON-RPC result".into()))?;
    let content = result
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| SearchError::MalformedResponse("missing result content".into()))?;
    let tool_text = content.iter().find_map(|block| {
        if block.get("type").and_then(Value::as_str) == Some("text") {
            block.get("text").and_then(Value::as_str)
        } else {
            None
        }
    });
    if result
        .get("isError")
        .and_then(Value::as_bool)
        .is_some_and(|error| error)
    {
        return Err(SearchError::ToolError(bound(
            tool_text.unwrap_or("tool error"),
            500,
        )));
    }
    if content.is_empty() {
        return Ok(Vec::new());
    }
    let text = tool_text
        .ok_or_else(|| SearchError::MalformedResponse("result has no text block".into()))?;
    let records = parse_records(text);
    if records.is_empty() && !text.trim().is_empty() {
        return Err(SearchError::MalformedResponse(
            "unrecognized result format".into(),
        ));
    }
    let returned = records.len();
    let observed_at = now_rfc3339();
    let mut results = Vec::new();
    for record in records {
        if !is_safe_public_https(&record.url) {
            continue;
        }
        results.push(SearchResult {
            title: record.title,
            url: record.url,
            text: bound(&record.text, MAX_TEXT_CHARS),
            observed_at: observed_at.clone(),
        });
        if results.len() == MAX_RESULTS {
            break;
        }
    }
    if results.is_empty() && returned > 0 {
        return Err(SearchError::NoUsableResults { returned });
    }
    Ok(results)
}

struct Record {
    title: String,
    url: String,
    text: String,
}

fn parse_records(text: &str) -> Vec<Record> {
    let mut records = Vec::new();
    let mut current: Option<Record> = None;
    let mut in_highlights = false;
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("Title: ") {
            if let Some(done) = current.take() {
                records.push(done);
            }
            current = Some(Record {
                title: title.trim().to_string(),
                url: String::new(),
                text: String::new(),
            });
            in_highlights = false;
        } else if let Some(url) = line.strip_prefix("URL: ") {
            if let Some(record) = current.as_mut() {
                record.url = url.trim().to_string();
            }
        } else if !in_highlights
            && (line.starts_with("Published: ") || line.starts_with("Author: "))
        {
            // The receipt time is ours; the page's own dates are not part of this contract.
        } else if line.trim() == "Highlights:" {
            in_highlights = true;
        } else if in_highlights && line.trim() == "---" {
            // Exa separates records with a bare rule; it is not excerpt text.
            if let Some(done) = current.take() {
                records.push(done);
            }
            in_highlights = false;
        } else if in_highlights && let Some(record) = current.as_mut() {
            if !record.text.is_empty() {
                record.text.push('\n');
            }
            record.text.push_str(line);
        }
    }
    if let Some(done) = current {
        records.push(done);
    }
    for record in &mut records {
        record.text = record.text.trim().to_string();
    }
    records
}

/// Presentation hygiene for an outbound link; this is not a DNS-public guarantee.
fn is_safe_public_https(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    if url.scheme() != "https" {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if let Ok(address) = host.parse::<IpAddr>() {
        return is_public_ip(address);
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return false;
    }
    host.contains('.')
}

fn bound(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut bounded: String = text.chars().take(max.saturating_sub(1)).collect();
    bounded.push('…');
    bounded
}

fn now_rfc3339() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0);
    text::rfc3339(ms)
}

#[cfg(test)]
mod tests {
    use super::exa_key;

    #[test]
    fn a_blank_key_stays_keyless_and_a_real_key_is_trimmed() {
        assert_eq!(exa_key(None), None);
        assert_eq!(exa_key(Some(String::new())), None);
        assert_eq!(exa_key(Some("   ".to_owned())), None);
        assert_eq!(
            exa_key(Some("  exa-test-key  ".to_owned())),
            Some("exa-test-key".to_owned())
        );
    }
}
