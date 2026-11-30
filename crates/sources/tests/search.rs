//! Free discovery search: SSE JSON-RPC parsing, bounds and outbound-link hygiene.
//!
//! Every case uses a fake transport; no test reaches Exa and no result URL is fetched.

use answergraph_sources::search::{
    SearchClient, SearchError, SearchRequest, SearchResponse, SearchTransport,
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const OBJECTIVE_WORDS: [&str; 3] = ["price", "retailer", "unverified"];

#[derive(Clone)]
struct FakeTransport {
    inner: Arc<Inner>,
}

struct Inner {
    response: Mutex<Option<SearchResponse>>,
    calls: AtomicUsize,
    last: Mutex<Option<SearchRequest>>,
}

impl FakeTransport {
    fn reply(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            inner: Arc::new(Inner {
                response: Mutex::new(Some(SearchResponse {
                    status,
                    content_type: content_type.into(),
                    body: body.into(),
                })),
                calls: AtomicUsize::new(0),
                last: Mutex::new(None),
            }),
        }
    }

    fn calls(&self) -> usize {
        self.inner.calls.load(Ordering::SeqCst)
    }

    fn request(&self) -> SearchRequest {
        self.inner.last.lock().unwrap().clone().expect("a request")
    }
}

impl SearchTransport for FakeTransport {
    async fn post(&self, request: SearchRequest) -> Result<SearchResponse, SearchError> {
        self.inner.calls.fetch_add(1, Ordering::SeqCst);
        *self.inner.last.lock().unwrap() = Some(request);
        Ok(self
            .inner
            .response
            .lock()
            .unwrap()
            .take()
            .expect("one reply"))
    }
}

fn record(title: &str, url: &str, text: &str) -> String {
    format!("Title: {title}\nURL: {url}\nPublished: N/A\nAuthor: N/A\nHighlights:\n{text}")
}

fn tool_text(records: &[String]) -> String {
    records.join("\n\n---\n\n")
}

fn sse_payload(records: &[String]) -> Vec<u8> {
    let message = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": {
            "content": [{ "type": "text", "text": tool_text(records) }]
        }
    });
    format!("event: message\ndata: {message}\n\n").into_bytes()
}

fn json_payload(records: &[String]) -> Vec<u8> {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": {
            "content": [{ "type": "text", "text": tool_text(records) }]
        }
    })
    .to_string()
    .into_bytes()
}

async fn search(
    transport: &FakeTransport,
    query: &str,
) -> Result<Vec<answergraph_sources::search::SearchResult>, SearchError> {
    SearchClient::with_transport(transport.clone())
        .search(query)
        .await
}

fn is_rfc3339(value: &str) -> bool {
    let bytes = value.as_bytes();
    value.len() >= 20
        && bytes.get(4) == Some(&b'-')
        && bytes.get(7) == Some(&b'-')
        && bytes.get(10) == Some(&b'T')
        && bytes.get(13) == Some(&b':')
        && bytes.get(16) == Some(&b':')
        && value.ends_with('Z')
}

#[tokio::test]
async fn valid_asymmetric_results_are_parsed_in_order() {
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        sse_payload(&[
            record(
                "Canon EOS R50 review: compact, capable",
                "https://www.dpreview.com/reviews/canon-eos-r50-review/",
                "The R50 is a 24MP APS-C camera. It is priced at $679.99, body-only.",
            ),
            record(
                "Shop Canon EOS R50",
                "https://www.usa.canon.com/shop/p/eos-r50",
                "As low as $679.99.",
            ),
        ]),
    );

    let results = search(&transport, "  Canon EOS R50 price and review  ")
        .await
        .expect("a valid response");

    assert_eq!(results.len(), 2);
    assert_eq!(results[0].title, "Canon EOS R50 review: compact, capable");
    assert_eq!(
        results[0].url,
        "https://www.dpreview.com/reviews/canon-eos-r50-review/"
    );
    assert_eq!(
        results[0].text,
        "The R50 is a 24MP APS-C camera. It is priced at $679.99, body-only."
    );
    assert_eq!(results[1].title, "Shop Canon EOS R50");
    assert_eq!(results[1].url, "https://www.usa.canon.com/shop/p/eos-r50");
    assert_eq!(results[1].text, "As low as $679.99.");
    assert!(
        is_rfc3339(&results[0].observed_at),
        "{}",
        results[0].observed_at
    );
    assert_eq!(results[0].observed_at, results[1].observed_at);

    let request = transport.request();
    let body: Value = serde_json::from_str(&request.body).expect("request JSON");
    assert_eq!(body["jsonrpc"], "2.0");
    assert_eq!(body["method"], "tools/call");
    assert_eq!(body["params"]["name"], "web_search_exa");
    let arguments = &body["params"]["arguments"];
    assert_eq!(arguments["query"], "Canon EOS R50 price and review");
    assert_eq!(arguments["numResults"], 5);
    let objective = arguments["objective"].as_str().expect("objective");
    for word in OBJECTIVE_WORDS {
        assert!(
            objective.contains(word),
            "objective lacks {word}: {objective}"
        );
    }
    let mut keys: Vec<_> = arguments
        .as_object()
        .expect("arguments object")
        .keys()
        .cloned()
        .collect();
    keys.sort();
    assert_eq!(keys, ["numResults", "objective", "query"]);
    assert!(request.timeout.as_secs() > 0);
    assert_eq!(transport.calls(), 1);
}

#[tokio::test]
async fn excerpt_lines_that_look_like_metadata_are_kept() {
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        sse_payload(&[record(
            "Review",
            "https://example.com/review",
            "Published: the review says otherwise.\nAuthor: still part of the excerpt.",
        )]),
    );

    let results = search(&transport, "camera")
        .await
        .expect("a valid response");
    assert_eq!(
        results[0].text,
        "Published: the review says otherwise.\nAuthor: still part of the excerpt."
    );
}

#[tokio::test]
async fn plain_json_rpc_response_is_accepted_too() {
    let transport = FakeTransport::reply(
        200,
        "application/json",
        json_payload(&[record(
            "Independent review",
            "https://example.com/review",
            "A measured result.",
        )]),
    );

    let results = search(&transport, "camera review").await.expect("JSON");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].url, "https://example.com/review");
}

#[tokio::test]
async fn unsafe_result_urls_are_dropped_and_safe_ones_kept() {
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        sse_payload(&[
            record("Plain HTTP", "http://example.com/insecure", "text"),
            record("Localhost", "https://localhost/admin", "text"),
            record("Loopback", "https://127.0.0.1/admin", "text"),
            record("Private v4", "https://10.1.2.3/admin", "text"),
            record("Credentials", "https://user:secret@example.com/x", "text"),
            record("Private v6", "https://[::1]/admin", "text"),
            record("Internal name", "https://router.internal/x", "text"),
            record("Safe", "https://example.com/ok", "kept"),
        ]),
    );

    let results = search(&transport, "camera")
        .await
        .expect("a valid response");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].url, "https://example.com/ok");
    assert_eq!(results[0].text, "kept");
}

#[tokio::test]
async fn all_unsafe_results_are_an_explicit_error_not_an_empty_success() {
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        sse_payload(&[
            record("Loopback", "https://127.0.0.1/admin", "text"),
            record("Plain HTTP", "http://example.com/x", "text"),
        ]),
    );

    let error = search(&transport, "camera")
        .await
        .expect_err("no usable URL");
    assert_eq!(error, SearchError::NoUsableResults { returned: 2 });
}

#[tokio::test]
async fn truly_empty_results_are_ok_and_not_an_error() {
    let transport = FakeTransport::reply(200, "text/event-stream", sse_payload(&[]));

    let results = search(&transport, "camera").await.expect("empty is valid");
    assert!(results.is_empty());
}

#[tokio::test]
async fn unrecognized_nonempty_tool_text_is_malformed_not_empty() {
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        sse_payload(&["Sorry, the index returned an unexpected format.".to_string()]),
    );

    let error = search(&transport, "camera")
        .await
        .expect_err("unrecognized text");
    assert!(
        matches!(error, SearchError::MalformedResponse(_)),
        "unrecognized text gave {error:?}"
    );
}

#[tokio::test]
async fn malformed_sse_and_json_are_reported_as_malformed() {
    for body in [
        "event: message\ndata: {\"result\":{\"content\":"
            .as_bytes()
            .to_vec(),
        b"event: message\ndata: not json\n\n".to_vec(),
        b"event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\n".to_vec(),
        b"".to_vec(),
    ] {
        let transport = FakeTransport::reply(200, "text/event-stream", body.clone());
        let error = search(&transport, "camera").await.expect_err("malformed");
        assert!(
            matches!(error, SearchError::MalformedResponse(_)),
            "body {:?} gave {error:?}",
            String::from_utf8_lossy(&body)
        );
    }
}

#[tokio::test]
async fn json_rpc_errors_and_tool_errors_are_not_results() {
    let rpc = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "error": { "code": -32000, "message": "upstream exploded" }
    });
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        format!("event: message\ndata: {rpc}\n\n"),
    );
    let error = search(&transport, "camera").await.expect_err("rpc error");
    assert_eq!(
        error,
        SearchError::ServiceError {
            code: -32000,
            message: "upstream exploded".into()
        }
    );

    let tool = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": {
            "isError": true,
            "content": [{ "type": "text", "text": "search quota exhausted" }]
        }
    });
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        format!("event: message\ndata: {tool}\n\n"),
    );
    let error = search(&transport, "camera").await.expect_err("tool error");
    assert_eq!(
        error,
        SearchError::ToolError("search quota exhausted".into())
    );
}

#[tokio::test]
async fn rate_limit_and_http_failures_are_distinct() {
    let limited = FakeTransport::reply(429, "application/json", b"{}".to_vec());
    assert_eq!(
        search(&limited, "camera").await.expect_err("429"),
        SearchError::RateLimited
    );

    let unavailable = FakeTransport::reply(503, "text/plain", b"down".to_vec());
    assert_eq!(
        search(&unavailable, "camera").await.expect_err("503"),
        SearchError::HttpStatus(503)
    );
}

#[tokio::test]
async fn query_bounds_are_enforced_before_any_request() {
    let empty = FakeTransport::reply(200, "text/event-stream", sse_payload(&[]));
    assert_eq!(
        search(&empty, "   ").await.expect_err("empty"),
        SearchError::EmptyQuery
    );
    assert_eq!(empty.calls(), 0);

    let overlong = "x".repeat(513);
    let too_long = FakeTransport::reply(200, "text/event-stream", sse_payload(&[]));
    assert_eq!(
        search(&too_long, &overlong).await.expect_err("513 chars"),
        SearchError::QueryTooLong {
            chars: 513,
            max: 512
        }
    );
    assert_eq!(too_long.calls(), 0);

    let boundary = FakeTransport::reply(200, "text/event-stream", sse_payload(&[]));
    let exactly = "x".repeat(512);
    search(&boundary, &exactly)
        .await
        .expect("512 chars is allowed");
    assert_eq!(boundary.calls(), 1);
}

#[tokio::test]
async fn oversized_responses_are_rejected_before_parsing() {
    let transport = FakeTransport::reply(200, "text/event-stream", vec![b'x'; 1_048_577]);
    assert_eq!(
        search(&transport, "camera").await.expect_err("too large"),
        SearchError::ResponseTooLarge(1_048_576)
    );
}

#[tokio::test]
async fn result_text_is_bounded_on_a_character_boundary() {
    let long = "é".repeat(5_000);
    let transport = FakeTransport::reply(
        200,
        "text/event-stream",
        sse_payload(&[record("Long", "https://example.com/long", &long)]),
    );

    let results = search(&transport, "camera")
        .await
        .expect("a valid response");
    assert_eq!(results[0].text.chars().count(), 2_000);
    assert!(results[0].text.ends_with('…'));
    assert!(results[0].text.starts_with('é'));
}

#[tokio::test]
async fn at_most_five_results_are_returned() {
    let records: Vec<String> = (1..=6)
        .map(|index| {
            record(
                &format!("Result {index}"),
                &format!("https://example.com/{index}"),
                &format!("excerpt {index}"),
            )
        })
        .collect();
    let transport = FakeTransport::reply(200, "text/event-stream", sse_payload(&records));

    let results = search(&transport, "camera")
        .await
        .expect("a valid response");
    assert_eq!(results.len(), 5);
    assert_eq!(results[0].title, "Result 1");
    assert_eq!(results[4].title, "Result 5");
}
