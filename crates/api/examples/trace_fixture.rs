//! Offline fixture server: fake mode, so no model is called and the parse is rules-only.
use answergraph_api::{Config, app};
use answergraph_providers::spend_guard::{Caps, Ledger};
use answergraph_providers::trace::Mode;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let database = root.path().join("trace.db");
    let application = app(Config {
        web: "web/dist".into(),
        mode: Mode::Fake,
        ledger: Arc::new(Ledger::open(&database)?),
        caps: Caps::published(),
        clock: Arc::new(|| 1_795_995_600),
    });
    let port = std::env::var("PORT").unwrap_or_else(|_| "4173".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await?;
    println!(
        "Offline app fixture listening on {}",
        listener.local_addr()?
    );
    axum::serve(listener, application)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
