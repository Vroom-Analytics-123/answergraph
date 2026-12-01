//! Offline browser/demo server. Production never seeds a trace or supplies a default credential.
use answergraph_api::{Config, app};
use answergraph_providers::ember_client::{Approval, EmberClient, Request};
use answergraph_providers::ember_cost::Pricing;
use answergraph_providers::spend_guard::Ledger;
use answergraph_providers::trace::{FakeTransport, Mode};
use serde_json::json;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let database = root.path().join("trace.db");
    let client = EmberClient::new(
        FakeTransport::scripted([json!({"synthetic": true})]),
        Ledger::open(&database)?,
        Pricing::new("0.10", "0.004", "0.50").unwrap(),
        "fixture-not-a-real-api-key",
    );
    let outcome = client.send(&Request {
        purpose: "synthetic fixture",
        bucket: "guide",
        instructions: "Return the synthetic fixture.",
        input: "SYNTHETIC offline browser test",
        schema_name: "Fixture",
        schema: json!({"type":"object","properties":{"synthetic":{"type":"boolean"}},"required":["synthetic"],"additionalProperties":false}),
        max_output_tokens: 100,
        reasoning_effort: Some("minimal"),
        call_key: "browser-fixture",
        cap: "0.01",
        approval: Approval::Scripted,
    });
    assert!(outcome.ok, "fake fixture failed: {outcome:?}");
    drop(client);
    let application = app(Config {
        web: "web/dist".into(),
        mode: Mode::Fake,
        ledger: Arc::new(Ledger::open(&database)?),
        operator_token: Some("e2e-fixture-operator-token".into()),
        caps: answergraph_providers::spend_guard::Caps::published(),
        public_writes: false,
        trace_dir: root.path().into(),
        // Keep the curated shopper snapshot current in deterministic offline browser tests.
        clock: Arc::new(|| 1_795_995_600),
    });
    let port = std::env::var("PORT").unwrap_or_else(|_| "4173".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await?;
    println!(
        "Offline trace fixture listening on {}",
        listener.local_addr()?
    );
    axum::serve(listener, application)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
