//! Transport performance: text and JSON responses compress when the client offers an encoding.

use answergraph_api::{Config, app};
use answergraph_providers::spend_guard::Ledger;
use answergraph_providers::trace;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use std::sync::Arc;
use tower::ServiceExt;

/// A page large enough that compression wins clearly, and its temp root so it outlives the router.
fn app_with_page(page: &str) -> (Router, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let web = root.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), page).unwrap();
    let ledger = Arc::new(Ledger::open(root.path().join("trace.db")).unwrap());
    let router = app(Config {
        web,
        mode: trace::Mode::Fake,
        ledger,
        operator_token: None,
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: std::env::temp_dir(),
        clock: Arc::new(|| 1_767_000_000),
    });
    (router, root)
}

async fn get(
    router: Router,
    path: &str,
    accept_encoding: Option<&str>,
) -> (StatusCode, Option<String>, Vec<u8>) {
    let mut request = Request::builder().uri(path);
    if let Some(encoding) = accept_encoding {
        request = request.header(header::ACCEPT_ENCODING, encoding);
    }
    let request = request.body(Body::empty()).unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let encoding = response
        .headers()
        .get(header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = to_bytes(response.into_body(), 10 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    (status, encoding, body)
}

#[tokio::test]
async fn the_page_is_compressed_when_the_client_asks_and_plain_when_it_does_not() {
    let page = "<!doctype html><div id=\"root\"></div>".repeat(1_000);
    let (router, _root) = app_with_page(&page);

    let (status, encoding, body) = get(router.clone(), "/", Some("gzip")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(encoding.as_deref(), Some("gzip"));
    assert!(
        body.len() < page.len() / 2,
        "gzip body {} bytes vs {} plain",
        body.len(),
        page.len()
    );

    let (status, encoding, body) = get(router, "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(encoding, None, "no encoding was offered");
    assert_eq!(body.len(), page.len());
}

#[tokio::test]
async fn the_status_json_is_compressed_when_the_client_asks() {
    let (router, _root) = app_with_page("<!doctype html>");

    let (status, encoding, _) = get(router, "/api/research/status", Some("br, gzip")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        matches!(encoding.as_deref(), Some("br" | "gzip")),
        "expected a compressed status response, got {encoding:?}"
    );
}
