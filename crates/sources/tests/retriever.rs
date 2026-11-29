//! Story 2.1: the AD-9 fetch sandbox, private cache and snapshot provenance.
//!
//! Every test is offline: a local fixture server stands in for the public web, and
//! the resolver is scripted so private-address, rebinding and redirect cases are
//! deterministic. No test performs live acquisition or calls Ember.

mod support;

use answergraph_core::{Clock, EventStore, FixedClock};
use answergraph_sources::registry::{
    CameraCoverage, Registry, Review, Rights, RightsError, SourceEntry, SourceKind,
};
use answergraph_sources::retriever::{
    FetchError, FetchPolicy, HttpRequest, HttpResponse, HttpTransport, Resolver, Retriever,
    Transport,
};
use futures_util::StreamExt;
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use support::{FixtureServer, Route};
use tempfile::TempDir;
use url::Url;

const T0: i64 = 1_790_000_000_000;
const PUBLIC: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34));
const PRIVATE: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7));
const FIXTURE: &str = include_str!("../../../fixtures/synthetic-camera-spec.html");
const ROBOTS_ALLOW: &str = "User-agent: *\nAllow: /\n";

fn source(url: &str, rights: Rights, review: Review) -> SourceEntry {
    SourceEntry::new(
        "fixture-source",
        url,
        "Fixture Publisher",
        "fixture-cluster",
        SourceKind::Manufacturer,
        rights,
        review,
    )
}

fn registry(sources: Vec<SourceEntry>) -> Registry {
    Registry::from_cameras(vec![CameraCoverage {
        subject: "fixture-camera".into(),
        label: "Fixture Camera".into(),
        sources,
        gaps: Vec::new(),
    }])
}

fn store(now_ms: i64) -> Arc<EventStore> {
    Arc::new(EventStore::open_in_memory_with_clock(Box::new(FixedClock::new(now_ms))).unwrap())
}

fn policy() -> FetchPolicy {
    FetchPolicy {
        timeout: Duration::from_secs(2),
        ..FetchPolicy::default()
    }
}

fn fixture_retriever<R: Resolver>(
    registry: Registry,
    store: Arc<EventStore>,
    cache: &Path,
    transport: FixtureTransport,
    resolver: R,
    policy: FetchPolicy,
) -> Retriever<FixtureTransport, R> {
    fixture_retriever_at(registry, store, cache, T0, transport, resolver, policy)
}

fn fixture_retriever_at<R: Resolver>(
    registry: Registry,
    store: Arc<EventStore>,
    cache: &Path,
    now_ms: i64,
    transport: FixtureTransport,
    resolver: R,
    policy: FetchPolicy,
) -> Retriever<FixtureTransport, R> {
    Retriever::with_parts(
        registry,
        store,
        cache.to_path_buf(),
        Arc::new(FixedClock::new(now_ms)) as Arc<dyn Clock>,
        policy,
        transport,
        resolver,
    )
    .unwrap()
}

#[derive(Clone)]
struct FixtureTransport {
    addr: SocketAddr,
    calls: Arc<AtomicUsize>,
    yielded: Arc<AtomicUsize>,
    addresses: Arc<Mutex<Vec<IpAddr>>>,
}

impl FixtureTransport {
    fn new(addr: SocketAddr) -> Self {
        Self {
            addr,
            calls: Arc::new(AtomicUsize::new(0)),
            yielded: Arc::new(AtomicUsize::new(0)),
            addresses: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn yielded(&self) -> usize {
        self.yielded.load(Ordering::SeqCst)
    }

    fn addresses(&self) -> Vec<IpAddr> {
        self.addresses.lock().unwrap().clone()
    }
}

impl Transport for FixtureTransport {
    async fn get(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.addresses.lock().unwrap().push(request.address);
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(request.timeout)
            .pool_max_idle_per_host(0)
            .build()
            .map_err(|error| FetchError::Transport(error.to_string()))?;
        let mut target = format!("http://{}{}", self.addr, request.url.path());
        if let Some(query) = request.url.query() {
            target.push('?');
            target.push_str(query);
        }
        let send = || {
            client
                .get(target.clone())
                .header("Host", request.host.clone())
                .send()
        };
        let response = match send().await {
            Ok(response) => response,
            Err(_) => {
                // A just-closed fixture listener can recycle its ephemeral port; retry once.
                tokio::time::sleep(Duration::from_millis(10)).await;
                send()
                    .await
                    .map_err(|error| FetchError::Transport(error.to_string()))?
            }
        };
        let status = response.status().as_u16();
        let mut headers = BTreeMap::new();
        for (name, value) in response.headers() {
            headers.insert(
                name.as_str().to_ascii_lowercase(),
                value.to_str().unwrap_or("").to_string(),
            );
        }
        let yielded = self.yielded.clone();
        let body = response.bytes_stream().map(move |chunk| {
            let chunk = chunk.map_err(|error| FetchError::Transport(error.to_string()))?;
            yielded.fetch_add(chunk.len(), Ordering::SeqCst);
            Ok(chunk.to_vec())
        });
        Ok(HttpResponse {
            status,
            headers,
            body: Box::pin(body),
        })
    }
}

struct ResolverState {
    addresses: Mutex<VecDeque<Vec<IpAddr>>>,
    fallback: Vec<IpAddr>,
    calls: AtomicUsize,
}

#[derive(Clone)]
struct FixtureResolver {
    state: Arc<ResolverState>,
}

impl FixtureResolver {
    fn new(addresses: Vec<IpAddr>) -> Self {
        Self {
            state: Arc::new(ResolverState {
                addresses: Mutex::new(VecDeque::new()),
                fallback: addresses,
                calls: AtomicUsize::new(0),
            }),
        }
    }

    fn sequence(sequence: Vec<Vec<IpAddr>>) -> Self {
        let fallback = sequence.last().cloned().unwrap_or_default();
        Self {
            state: Arc::new(ResolverState {
                addresses: Mutex::new(sequence.into()),
                fallback,
                calls: AtomicUsize::new(0),
            }),
        }
    }

    fn calls(&self) -> usize {
        self.state.calls.load(Ordering::SeqCst)
    }
}

impl Resolver for FixtureResolver {
    async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, FetchError> {
        self.state.calls.fetch_add(1, Ordering::SeqCst);
        let mut addresses = self.state.addresses.lock().unwrap();
        Ok(addresses
            .pop_front()
            .unwrap_or_else(|| self.state.fallback.clone()))
    }
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

#[tokio::test]
async fn rejects_a_host_not_in_the_registry_allowlist() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![Route::ok("/article", "text/html", FIXTURE)]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://evil.test/article")
        .await
        .unwrap_err();
    assert!(
        matches!(error, FetchError::HostNotAllowed(ref host) if host == "evil.test"),
        "unexpected error: {error}"
    );
}

#[tokio::test]
async fn rejects_a_hostname_resolving_to_loopback_private_link_local_or_metadata_addresses() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![Route::ok("/article", "text/html", FIXTURE)]);
    let addresses = [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "::1",
        "fe80::1",
        "fc00::1",
        "::ffff:127.0.0.1",
    ];

    for address in addresses {
        let address: IpAddr = address.parse().unwrap();
        let transport = FixtureTransport::new(server.addr());
        let retriever = fixture_retriever(
            registry(vec![source(
                "https://fixture.test/",
                Rights::SnapshotOk,
                Review::Approved,
            )]),
            store(T0),
            cache.path(),
            transport,
            FixtureResolver::new(vec![address]),
            policy(),
        );
        let error = retriever
            .retrieve("https://fixture.test/article")
            .await
            .unwrap_err();
        assert!(
            matches!(error, FetchError::PrivateAddress(blocked) if blocked == address),
            "{address}: unexpected error: {error}"
        );
    }
}

#[tokio::test]
async fn rejects_a_redirect_from_an_allowlisted_host_to_a_private_ip() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::redirect("/redirect", "https://internal.test/secret"),
        Route::ok("/secret", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![
            source(
                "https://fixture.test/",
                Rights::SnapshotOk,
                Review::Approved,
            ),
            source(
                "https://internal.test/",
                Rights::SnapshotOk,
                Review::Approved,
            ),
        ]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::sequence(vec![vec![PUBLIC], vec![PRIVATE]]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/redirect")
        .await
        .unwrap_err();
    assert!(
        matches!(error, FetchError::PrivateAddress(blocked) if blocked == PRIVATE),
        "unexpected error: {error}"
    );
}

#[tokio::test]
async fn rejects_a_body_over_two_megabytes_without_buffering_it_all() {
    let cache = TempDir::new().unwrap();
    let body = vec![b'a'; 3 * 1024 * 1024];
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/big", "text/plain", body.clone()).slow(Duration::from_millis(1)),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let probe = transport.clone();
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/big")
        .await
        .unwrap_err();
    assert!(
        matches!(error, FetchError::BodyTooLarge(limit) if limit == 2 * 1024 * 1024),
        "unexpected error: {error}"
    );
    assert!(
        probe.yielded() < body.len(),
        "the retriever buffered the whole body ({} bytes)",
        probe.yielded()
    );
    assert!(
        probe.yielded() < 2 * 1024 * 1024,
        "the retriever read past the cap ({} bytes)",
        probe.yielded()
    );
}

#[tokio::test]
async fn strips_script_style_and_nav_and_returns_readable_text() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/article", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let document = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    let text = document.text();
    assert!(text.contains("SYNTHETIC"), "text: {text}");
    assert!(
        text.contains("Weight (including battery and memory card): 493 g & ready."),
        "text: {text}"
    );
    for stripped in ["Menu", "tracker", "evil", ".tracker"] {
        assert!(!text.contains(stripped), "{stripped} leaked into: {text}");
    }
}

#[tokio::test]
async fn the_sha256_of_normalized_text_is_stable_across_fetches() {
    let cache = TempDir::new().unwrap();
    let spaced = FIXTURE.replace("</p>", "</p>\n\n   ");
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/a", "text/html", FIXTURE),
        Route::ok("/b", "text/html", spaced),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let first = retriever.retrieve("https://fixture.test/a").await.unwrap();
    let second = retriever.retrieve("https://fixture.test/b").await.unwrap();
    assert!(first.content_hash().starts_with("sha256:"));
    assert_eq!(first.content_hash().len(), 71);
    assert_eq!(first.content_hash(), second.content_hash());
}

#[tokio::test]
async fn a_second_retrieval_is_served_from_cache_with_no_network_call() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/article", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let probe = transport.clone();
    let store = store(T0);
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store.clone(),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let first = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    let calls = probe.calls();
    let second = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    assert!(!first.from_cache());
    assert!(second.from_cache());
    assert_eq!(first.content_hash(), second.content_hash());
    assert_eq!(calls, probe.calls());
    assert_eq!(store.read_all().unwrap().len(), 1);
    assert!(second.retained_path().is_some());
}

#[tokio::test]
async fn appends_snapshot_retrieved_with_url_ts_hash_bytes_fetch_ms_and_rights() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/article", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let store =
        Arc::new(EventStore::open_in_memory_with_clock(Box::new(FixedClock::new(0))).unwrap());
    let retriever = Retriever::with_parts(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store.clone(),
        cache.path().to_path_buf(),
        Arc::new(FixedClock::new(0)) as Arc<dyn Clock>,
        policy(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
    )
    .unwrap();

    let document = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    let events = store.read_all().unwrap();
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.event_type, "snapshot_retrieved");
    let payload = &event.payload;
    assert_eq!(payload["url"], "https://fixture.test/article");
    assert_eq!(payload["publisher"], "Fixture Publisher");
    assert_eq!(payload["origin_cluster"], "fixture-cluster");
    assert_eq!(payload["rights"], "snapshot_ok");
    assert_eq!(payload["content_hash"], document.content_hash());
    assert_eq!(payload["bytes"], serde_json::json!(FIXTURE.len()));
    assert_eq!(payload["retrieved_at"], "1970-01-01T00:00:00Z");
    assert!(payload["fetch_ms"].is_u64(), "payload: {payload}");
    assert!(
        payload["snapshot_id"]
            .as_str()
            .unwrap()
            .starts_with("snap_")
    );
}

#[tokio::test]
async fn rejects_credentials_non_web_schemes_and_non_web_ports() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![Route::ok("/article", "text/html", FIXTURE)]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://user:pass@fixture.test/article")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::CredentialsInUrl), "{error}");

    let error = retriever
        .retrieve("https://fixture.test:8443/article")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::PortNotAllowed(8443)), "{error}");

    let error = retriever
        .retrieve("ftp://fixture.test/article")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::InvalidUrl(_)), "{error}");
}

#[tokio::test]
async fn resolves_once_per_hop_to_prevent_dns_rebinding() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/article", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let transport_probe = transport.clone();
    let resolver = FixtureResolver::sequence(vec![vec![PUBLIC], vec![PRIVATE]]);
    let resolver_probe = resolver.clone();
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        resolver,
        policy(),
    );

    retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    let addresses = transport_probe.addresses();
    assert_eq!(resolver_probe.calls(), 1);
    assert!(
        addresses.iter().all(|address| *address == PUBLIC),
        "transport used {addresses:?}"
    );
}

#[tokio::test]
async fn blocks_redirect_loops() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::redirect("/loop-a", "https://fixture.test/loop-b"),
        Route::redirect("/loop-b", "https://fixture.test/loop-a"),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/loop-a")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::RedirectLoop(_)), "{error}");
}

#[tokio::test]
async fn rejects_a_decompression_bomb() {
    let cache = TempDir::new().unwrap();
    let bomb = gzip(&vec![0u8; 10 * 1024 * 1024]);
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/bomb", "text/html", bomb).with_header("Content-Encoding", "gzip"),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/bomb")
        .await
        .unwrap_err();
    assert!(
        matches!(error, FetchError::DecompressedTooLarge(limit) if limit == 8 * 1024 * 1024),
        "unexpected error: {error}"
    );
}

#[tokio::test]
async fn obeys_the_timeout_cap() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/slow", "text/html", FIXTURE).slow(Duration::from_millis(300)),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        FetchPolicy {
            timeout: Duration::from_millis(50),
            ..FetchPolicy::default()
        },
    );

    let error = retriever
        .retrieve("https://fixture.test/slow")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::Timeout), "{error}");
}

#[tokio::test]
async fn obeys_the_redirect_cap() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::redirect("/r1", "https://fixture.test/r2"),
        Route::redirect("/r2", "https://fixture.test/r3"),
        Route::redirect("/r3", "https://fixture.test/r4"),
        Route::redirect("/r4", "https://fixture.test/ok"),
        Route::ok("/ok", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        FetchPolicy {
            max_redirects: 3,
            ..FetchPolicy::default()
        },
    );

    let error = retriever
        .retrieve("https://fixture.test/r1")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::TooManyRedirects), "{error}");
}

#[tokio::test]
async fn obeys_robots_restrictions() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok(
            "/robots.txt",
            "text/plain",
            "User-agent: *\nDisallow: /private\nAllow: /private/public\n",
        ),
        Route::ok("/private/secret", "text/html", FIXTURE),
        Route::ok("/private/public/ok", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/private/secret")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::RobotsDisallowed(_)), "{error}");
    retriever
        .retrieve("https://fixture.test/private/public/ok")
        .await
        .unwrap();
}

#[tokio::test]
async fn rights_excerpt_only_never_exports_a_full_document_or_writes_one_to_disk() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/article", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::ExcerptOnly,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let first = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    assert!(matches!(
        first.export_snapshot(),
        Err(RightsError::FullSnapshotNotPermitted)
    ));
    assert!(first.retained_path().is_none());
    for entry in std::fs::read_dir(cache.path()).unwrap() {
        let path = entry.unwrap().path();
        assert_ne!(
            path.extension().and_then(|value| value.to_str()),
            Some("txt")
        );
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            !content.contains("493 g"),
            "full document text leaked into {}",
            path.display()
        );
    }

    let second = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    assert!(second.from_cache());
    assert_eq!(first.content_hash(), second.content_hash());
}

#[tokio::test]
async fn unknown_rights_are_not_fetched_or_cached() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![Route::ok("/article", "text/html", FIXTURE)]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::Unknown,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap_err();
    assert!(
        matches!(error, FetchError::Rights(RightsError::UnknownNotPermitted)),
        "unexpected error: {error}"
    );
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn pending_review_sources_are_never_fetched() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![Route::ok("/article", "text/html", FIXTURE)]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Proposed,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/article")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::PendingReview(_)), "{error}");
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
}

async fn hello_through_http_transport() {
    let server = FixtureServer::start(vec![Route::ok("/article", "text/plain", "hello")]);
    let url = Url::parse(&format!(
        "http://fixture.test:{}/article",
        server.addr().port()
    ))
    .unwrap();
    let request = HttpRequest {
        url,
        host: "fixture.test".into(),
        address: IpAddr::V4(Ipv4Addr::LOCALHOST),
        timeout: Duration::from_secs(2),
        user_agent: "AnswerGraphBot/0.1".into(),
    };

    let response = HttpTransport.get(request).await.unwrap();
    assert_eq!(response.status, 200);
    let chunks = response.body.collect::<Vec<_>>().await;
    let body = chunks
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .concat();
    assert_eq!(body, b"hello");
}

#[tokio::test]
async fn http_transport_connects_to_the_validated_address() {
    hello_through_http_transport().await;
}

#[test]
fn proxy_environment_cannot_redirect_the_pinned_transport() {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command.args([
        "proxy_environment_child",
        "--exact",
        "--ignored",
        "--nocapture",
    ]);
    for name in [
        "HTTP_PROXY",
        "http_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        command.env(name, "http://127.0.0.1:9");
    }
    command.env("NO_PROXY", "").env("no_proxy", "");
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let output = loop {
        if child.try_wait().unwrap().is_some() {
            break child.wait_with_output().unwrap();
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let output = child.wait_with_output().unwrap();
            panic!(
                "proxy child timed out after 30s\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(
        output.status.success(),
        "child failed under proxy env:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
#[ignore = "run by proxy_environment_cannot_redirect_the_pinned_transport in an isolated process"]
async fn proxy_environment_child() {
    hello_through_http_transport().await;
}

#[tokio::test]
async fn robots_specific_group_is_not_merged_with_wildcard_rules() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok(
            "/robots.txt",
            "text/plain",
            "User-agent: AnswerGraphBot\nDisallow: /specific\n\nUser-agent: *\nDisallow: /wildcard\n",
        ),
        Route::ok("/specific", "text/html", FIXTURE),
        Route::ok("/wildcard", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/specific")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::RobotsDisallowed(_)), "{error}");
    retriever
        .retrieve("https://fixture.test/wildcard")
        .await
        .unwrap();
}

#[tokio::test]
async fn robots_consecutive_user_agents_share_their_rules() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok(
            "/robots.txt",
            "text/plain",
            "User-agent: Googlebot\nUser-agent: AnswerGraphBot\nDisallow: /private\n",
        ),
        Route::ok("/private/secret", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/private/secret")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::RobotsDisallowed(_)), "{error}");
}

#[tokio::test]
async fn robots_comments_do_not_end_a_group() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok(
            "/robots.txt",
            "text/plain",
            "User-agent: *\n# keep this group\nDisallow: /private\n",
        ),
        Route::ok("/private/secret", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/private/secret")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::RobotsDisallowed(_)), "{error}");
}

#[tokio::test]
async fn robots_matches_the_query_string() {
    let cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok(
            "/robots.txt",
            "text/plain",
            "User-agent: *\nDisallow: /private?token=\n",
        ),
        Route::ok("/private", "text/html", FIXTURE),
    ]);
    let transport = FixtureTransport::new(server.addr());
    let retriever = fixture_retriever(
        registry(vec![source(
            "https://fixture.test/",
            Rights::SnapshotOk,
            Review::Approved,
        )]),
        store(T0),
        cache.path(),
        transport,
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let error = retriever
        .retrieve("https://fixture.test/private?token=abc")
        .await
        .unwrap_err();
    assert!(matches!(error, FetchError::RobotsDisallowed(_)), "{error}");
    retriever
        .retrieve("https://fixture.test/private")
        .await
        .unwrap();
}

#[tokio::test]
async fn a_second_retriever_records_a_new_snapshot_provenance_after_restart() {
    let first_cache = TempDir::new().unwrap();
    let second_cache = TempDir::new().unwrap();
    let server = FixtureServer::start(vec![
        Route::ok("/robots.txt", "text/plain", ROBOTS_ALLOW),
        Route::ok("/article", "text/html", FIXTURE),
    ]);
    let store = store(T0);
    let first = fixture_retriever_at(
        registry(vec![source(
            "https://fixture.test/",
            Rights::ExcerptOnly,
            Review::Approved,
        )]),
        store.clone(),
        first_cache.path(),
        T0,
        FixtureTransport::new(server.addr()),
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );
    let second = fixture_retriever_at(
        registry(vec![source(
            "https://fixture.test/",
            Rights::ExcerptOnly,
            Review::Approved,
        )]),
        store.clone(),
        second_cache.path(),
        T0 + 1_000,
        FixtureTransport::new(server.addr()),
        FixtureResolver::new(vec![PUBLIC]),
        policy(),
    );

    let first_document = first
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    let second_document = second
        .retrieve("https://fixture.test/article")
        .await
        .unwrap();
    assert_eq!(first_document.snapshot_id(), second_document.snapshot_id());
    assert_ne!(
        first_document.retrieved_at(),
        second_document.retrieved_at()
    );

    let events = store.read_all().unwrap();
    assert_eq!(events.len(), 2, "events: {events:?}");
    assert_eq!(events[0].stream_rev, 1);
    assert_eq!(events[1].stream_rev, 2);
    assert_ne!(
        events[0].payload["retrieved_at"],
        events[1].payload["retrieved_at"]
    );
    assert!(
        events
            .iter()
            .all(|event| event.payload["rights"] == "excerpt_only")
    );
}
