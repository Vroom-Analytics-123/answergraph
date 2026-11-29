//! Live-only source validation. Never part of the offline suite or CI.
//!
//! The human sanity-check gate for the curated URLs is still open, so the
//! proposed registry has no approved sources and this test is ignored. Running
//! it requires a person to approve the URLs and rights first.

use answergraph_core::{Clock, EventStore, FixedClock};
use answergraph_sources::registry::Registry;
use answergraph_sources::retriever::Retriever;
use std::sync::Arc;
use tempfile::TempDir;

#[tokio::test]
#[ignore = "live: requires approved registry URLs, network access and a person's source review"]
async fn live_registry_sources_return_usable_evidence() {
    let registry = Registry::proposed();
    let approved = registry.approved_sources().collect::<Vec<_>>();
    assert!(
        !approved.is_empty(),
        "no approved sources: the story 2.1 human sanity-check gate is still open"
    );
    let cache = TempDir::new().unwrap();
    let store =
        Arc::new(EventStore::open_in_memory_with_clock(Box::new(FixedClock::new(0))).unwrap());
    let retriever = Retriever::new(
        registry.clone(),
        store,
        cache.path(),
        Arc::new(FixedClock::new(0)) as Arc<dyn Clock>,
    )
    .unwrap();

    for source in approved {
        let document = retriever
            .retrieve(&source.url)
            .await
            .unwrap_or_else(|error| panic!("{}: {error}", source.id));
        assert!(
            !document.text().trim().is_empty(),
            "{} returned no usable text; report a changed or blocked source instead of replacing it",
            source.id
        );
    }
}
