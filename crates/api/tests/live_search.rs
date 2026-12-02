//! The live product search, proven against loopback stubs. A stub page of real cards answers
//! an ordinary search; a stub that rate-limits both sources never shows unrelated products.

use answergraph_api::{Config, app};
use answergraph_providers::spend_guard::{Caps, Ledger};
use answergraph_providers::trace::Mode;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use serde_json::Value;
use std::io::{Read, Write};
use std::sync::Arc;
use tower::ServiceExt;

const PAGE: &str = r#"<div data-component-type="s-search-result" data-asin="B0C1TODLR1">
<h2>Toddler Socks with Grips, 6 Pairs, Cotton, Non-Slip</h2>
<span class="a-offscreen">$12.99</span>
<span class="a-icon-alt">4.6 out of 5 stars</span>
<span>(2,431)</span>
<span>3K+ bought in past month</span>
</div>
<div data-component-type="s-search-result" data-asin="B0C2TODLR2">
<h2>Toddler Socks, 10 Pairs, Bamboo, Seamless</h2>
<span class="a-offscreen">$15.49</span>
<span class="a-icon-alt">4.4 out of 5 stars</span>
<span>(1,204)</span>
</div>
<div data-component-type="s-search-result" data-asin="B0C3TODLR3">
<h2>Kids Socks 12 Pairs, Cotton Crew, Boys and Girls</h2>
<span class="a-offscreen">$18.99</span>
<span class="a-icon-alt">4.7 out of 5 stars</span>
<span>(845)</span>
</div>"#;

/// A loopback stub: Amazon's search page for `/s`, a rate limit for everything else.
fn stub() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut request = [0u8; 4096];
            let read = stream.read(&mut request).unwrap_or(0);
            let line = String::from_utf8_lossy(&request[..read]);
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let (status, body) = if path.starts_with("/s?k=") {
                ("200 OK", PAGE)
            } else {
                ("429 Too Many Requests", "")
            };
            let head = format!(
                "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
            let _ = stream.flush();
        }
    });
    format!("http://127.0.0.1:{}", address.port())
}

fn server() -> Router {
    let root = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(root.path().join("trace.db")).unwrap();
    std::mem::forget(root);
    app(Config {
        web: "web/dist".into(),
        mode: Mode::Production,
        ledger: Arc::new(ledger),
        caps: Caps::published(),
        clock: Arc::new(|| 0),
    })
}

async fn post(body: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri("/api/search")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = server().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4_000_000).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn a_live_search_reads_real_cards_and_never_shows_unrelated_products() {
    let base = stub();
    // SAFETY: this test binary sets its own loopback endpoints, and no other test in it
    // reads them.
    unsafe {
        std::env::set_var("AMAZON_ENDPOINT", format!("{base}/s"));
        std::env::set_var("EXA_ENDPOINT", format!("{base}/exa"));
    }

    let (status, map) = post(r#"{"query":"toddler socks"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["supported"], true);
    let products = map["products"].as_array().unwrap();
    assert_eq!(products.len(), 3);
    for product in products {
        let name = product["name"].as_str().unwrap();
        assert!(name.to_lowercase().contains("socks"), "{name}");
        assert!(product["values"]["price"].as_f64().unwrap() > 0.0);
        assert!(product["values"]["rating"].as_f64().unwrap() > 0.0);
    }
    assert!(
        map["steps"]
            .to_string()
            .contains("Searched live product pages")
    );

    // Both sources then refuse: the page says so and shows no unrelated product.
    // SAFETY: the same test binary owns these loopback endpoints.
    unsafe {
        std::env::set_var("AMAZON_ENDPOINT", format!("{base}/blocked"));
    }
    let (status, map) = post(r#"{"query":"toddler socks"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map["supported"], false);
    assert!(map["products"].as_array().is_none());
    let note = map["note"].as_str().unwrap();
    assert!(note.contains("No live product pages"), "{note}");
    assert!(!map["categories"].as_array().unwrap().is_empty());
}
