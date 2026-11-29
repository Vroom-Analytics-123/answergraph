//! The AD-9 fetch sandbox: allowlisted public HTTP(S), bounded bodies, robots,
//! private caching and `snapshot_retrieved` provenance.
//!
//! Everything that reaches the network is decided here. The transport only makes
//! one request to an address this module has already validated, so a second DNS
//! lookup cannot rebind a host to a private address.

use crate::registry::{Registry, Review, Rights, RightsError, SourceEntry};
use crate::text;
use answergraph_core::{AppendError, Clock, EventStore, NewEvent};
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

const ROBOTS_AGENT: &str = "AnswerGraphBot";

#[derive(Debug, Clone)]
pub struct FetchPolicy {
    pub timeout: Duration,
    pub max_redirects: usize,
    pub max_bytes: usize,
    pub max_decompressed_bytes: usize,
    pub user_agent: String,
}

impl Default for FetchPolicy {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            max_redirects: 3,
            max_bytes: 2 * 1024 * 1024,
            max_decompressed_bytes: 8 * 1024 * 1024,
            user_agent: "AnswerGraphBot/0.1 (+https://github.com/vroom-analytics-123/answergraph)"
                .into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    InvalidUrl(String),
    HostNotAllowed(String),
    PortNotAllowed(u16),
    CredentialsInUrl,
    PrivateAddress(IpAddr),
    Dns(String),
    RedirectLoop(String),
    TooManyRedirects,
    Timeout,
    BodyTooLarge(usize),
    DecompressedTooLarge(usize),
    UnsupportedEncoding(String),
    RobotsDisallowed(String),
    HttpStatus(u16),
    PendingReview(String),
    Rights(RightsError),
    Transport(String),
    Io(String),
    Store(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(url) => write!(formatter, "invalid URL: {url}"),
            Self::HostNotAllowed(host) => write!(formatter, "host is not in the registry: {host}"),
            Self::PortNotAllowed(port) => write!(formatter, "port is not allowed: {port}"),
            Self::CredentialsInUrl => formatter.write_str("credentials in a URL are not allowed"),
            Self::PrivateAddress(address) => {
                write!(
                    formatter,
                    "destination resolves to a non-public address: {address}"
                )
            }
            Self::Dns(message) => write!(formatter, "DNS resolution failed: {message}"),
            Self::RedirectLoop(url) => write!(formatter, "redirect loop at {url}"),
            Self::TooManyRedirects => formatter.write_str("too many redirects"),
            Self::Timeout => formatter.write_str("fetch timed out"),
            Self::BodyTooLarge(limit) => {
                write!(formatter, "body exceeds the {limit}-byte limit")
            }
            Self::DecompressedTooLarge(limit) => {
                write!(
                    formatter,
                    "decompressed body exceeds the {limit}-byte limit"
                )
            }
            Self::UnsupportedEncoding(encoding) => {
                write!(formatter, "unsupported content encoding: {encoding}")
            }
            Self::RobotsDisallowed(path) => write!(formatter, "robots.txt disallows {path}"),
            Self::HttpStatus(status) => write!(formatter, "unexpected HTTP status {status}"),
            Self::PendingReview(id) => {
                write!(formatter, "source {id} is pending human review")
            }
            Self::Rights(error) => error.fmt(formatter),
            Self::Transport(message) => write!(formatter, "transport error: {message}"),
            Self::Io(message) => write!(formatter, "I/O error: {message}"),
            Self::Store(message) => write!(formatter, "event store error: {message}"),
        }
    }
}

impl std::error::Error for FetchError {}

pub struct HttpRequest {
    pub url: Url,
    pub host: String,
    pub address: IpAddr,
    pub timeout: Duration,
    pub user_agent: String,
}

pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: BoxStream<'static, Result<Vec<u8>, FetchError>>,
}

/// Resolve a host once per hop; the transport must use the returned address.
pub trait Resolver: Send + Sync {
    fn resolve(&self, host: &str) -> impl Future<Output = Result<Vec<IpAddr>, FetchError>> + Send;
}

/// One HTTP request to a host and address that the retriever has already validated.
pub trait Transport: Send + Sync {
    fn get(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, FetchError>> + Send;
}

pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn resolve(&self, host: &str) -> impl Future<Output = Result<Vec<IpAddr>, FetchError>> + Send {
        let host = host.to_string();
        async move {
            let addresses = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|error| FetchError::Dns(error.to_string()))?
                .map(|address| address.ip())
                .collect::<Vec<_>>();
            if addresses.is_empty() {
                return Err(FetchError::Dns(format!("no addresses for {host}")));
            }
            Ok(addresses)
        }
    }
}

pub struct HttpTransport;

impl Transport for HttpTransport {
    async fn get(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let port = request
            .url
            .port_or_known_default()
            .ok_or_else(|| FetchError::InvalidUrl(request.url.to_string()))?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(request.timeout)
            .user_agent(request.user_agent)
            .resolve(&request.host, SocketAddr::new(request.address, port))
            .build()
            .map_err(|error| FetchError::Transport(error.to_string()))?;
        let response = client
            .get(request.url)
            .send()
            .await
            .map_err(|error| FetchError::Transport(error.to_string()))?;
        let status = response.status().as_u16();
        let mut headers = BTreeMap::new();
        for (name, value) in response.headers() {
            headers.insert(
                name.as_str().to_ascii_lowercase(),
                value.to_str().unwrap_or("").to_string(),
            );
        }
        let body = response.bytes_stream().map(|chunk| {
            chunk
                .map(|bytes| bytes.to_vec())
                .map_err(|error| FetchError::Transport(error.to_string()))
        });
        Ok(HttpResponse {
            status,
            headers,
            body: Box::pin(body),
        })
    }
}

pub struct Retriever<T = HttpTransport, R = SystemResolver> {
    registry: Registry,
    store: Arc<EventStore>,
    clock: Arc<dyn Clock>,
    policy: FetchPolicy,
    transport: T,
    resolver: R,
    cache: Cache,
    memory: Mutex<HashMap<String, RetrievedDocument>>,
    robots: Mutex<HashMap<String, RobotsRules>>,
}

#[derive(Debug, Clone)]
pub struct RetrievedDocument {
    snapshot_id: String,
    url: String,
    publisher: String,
    origin_cluster: String,
    rights: Rights,
    content_hash: String,
    text: String,
    bytes: usize,
    fetch_ms: u64,
    retrieved_at: String,
    from_cache: bool,
    retained_path: Option<PathBuf>,
}

impl RetrievedDocument {
    pub fn snapshot_id(&self) -> &str {
        &self.snapshot_id
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn publisher(&self) -> &str {
        &self.publisher
    }

    pub fn origin_cluster(&self) -> &str {
        &self.origin_cluster
    }

    pub fn rights(&self) -> Rights {
        self.rights
    }

    pub fn content_hash(&self) -> &str {
        &self.content_hash
    }

    /// Text for deterministic validation. This is not an export or a redistribution.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn fetch_ms(&self) -> u64 {
        self.fetch_ms
    }

    pub fn retrieved_at(&self) -> &str {
        &self.retrieved_at
    }

    pub fn from_cache(&self) -> bool {
        self.from_cache
    }

    pub fn retained_path(&self) -> Option<&Path> {
        self.retained_path.as_deref()
    }

    /// A full private snapshot is exported only when the registry permits it.
    pub fn export_snapshot(&self) -> Result<&str, RightsError> {
        match self.rights {
            Rights::SnapshotOk => Ok(&self.text),
            Rights::ExcerptOnly => Err(RightsError::FullSnapshotNotPermitted),
            Rights::Unknown => Err(RightsError::UnknownNotPermitted),
        }
    }

    fn cached_copy(mut self) -> Self {
        self.from_cache = true;
        self.fetch_ms = 0;
        self
    }
}

impl Retriever<HttpTransport, SystemResolver> {
    pub fn new(
        registry: Registry,
        store: Arc<EventStore>,
        cache_dir: impl Into<PathBuf>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, FetchError> {
        Self::with_parts(
            registry,
            store,
            cache_dir,
            clock,
            FetchPolicy::default(),
            HttpTransport,
            SystemResolver,
        )
    }
}

impl<T: Transport, R: Resolver> Retriever<T, R> {
    pub fn with_parts(
        registry: Registry,
        store: Arc<EventStore>,
        cache_dir: impl Into<PathBuf>,
        clock: Arc<dyn Clock>,
        policy: FetchPolicy,
        transport: T,
        resolver: R,
    ) -> Result<Self, FetchError> {
        Ok(Self {
            registry,
            store,
            clock,
            policy,
            transport,
            resolver,
            cache: Cache::new(cache_dir)?,
            memory: Mutex::new(HashMap::new()),
            robots: Mutex::new(HashMap::new()),
        })
    }

    pub fn cache_dir(&self) -> &Path {
        self.cache.path()
    }

    pub async fn retrieve(&self, url: &str) -> Result<RetrievedDocument, FetchError> {
        let url = Url::parse(url).map_err(|error| FetchError::InvalidUrl(error.to_string()))?;
        let (entry, _, _) = self.validate_url(&url)?;
        if let Some(document) = self.cached(&url, entry)? {
            return Ok(document);
        }

        let started = Instant::now();
        let deadline = started + self.policy.timeout;
        let fetched =
            match tokio::time::timeout(self.policy.timeout, self.fetch(url, deadline)).await {
                Ok(result) => result?,
                Err(_) => return Err(FetchError::Timeout),
            };
        let fetch_ms = started.elapsed().as_millis() as u64;
        let text = text::normalize_text(&text::readable_text(&fetched.content_type, &fetched.body));
        let content_hash = text::text_hash(&text);
        let snapshot_id = snapshot_id(&fetched.url, &content_hash);
        let retrieved_at = rfc3339(self.clock.now_ms());
        let mut document = RetrievedDocument {
            snapshot_id,
            url: fetched.url.as_str().to_string(),
            publisher: fetched.entry.publisher.clone(),
            origin_cluster: fetched.entry.origin_cluster.clone(),
            rights: fetched.entry.rights,
            content_hash,
            text,
            bytes: fetched.encoded_len,
            fetch_ms,
            retrieved_at,
            from_cache: false,
            retained_path: None,
        };
        self.record(&document, fetched.status)?;
        document.retained_path = self.remember(&document)?;
        self.memory
            .lock()
            .unwrap()
            .insert(document.url.clone(), document.clone());
        Ok(document)
    }

    fn validate_url(&self, url: &Url) -> Result<(&SourceEntry, String, u16), FetchError> {
        if !matches!(url.scheme(), "http" | "https") {
            return Err(FetchError::InvalidUrl(url.to_string()));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(FetchError::CredentialsInUrl);
        }
        let host = url
            .host_str()
            .ok_or_else(|| FetchError::InvalidUrl(url.to_string()))?;
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let port = url
            .port_or_known_default()
            .ok_or_else(|| FetchError::InvalidUrl(url.to_string()))?;
        if !matches!(port, 80 | 443) {
            return Err(FetchError::PortNotAllowed(port));
        }
        let entry = self
            .registry
            .entry_for_host(&host)
            .ok_or_else(|| FetchError::HostNotAllowed(host.clone()))?;
        if entry.review != Review::Approved {
            return Err(FetchError::PendingReview(entry.id.clone()));
        }
        if entry.rights == Rights::Unknown {
            return Err(FetchError::Rights(RightsError::UnknownNotPermitted));
        }
        Ok((entry, host, port))
    }

    async fn fetch(&self, mut url: Url, deadline: Instant) -> Result<Fetched, FetchError> {
        let mut visited = HashSet::new();
        let mut redirects = 0;
        loop {
            let (entry, host, _) = self.validate_url(&url)?;
            let entry = entry.clone();
            // Pin the URL host to the allowlisted form so the transport's resolved address is used.
            if url.host_str() != Some(host.as_str()) {
                url.set_host(Some(&host))
                    .map_err(|_| FetchError::InvalidUrl(url.to_string()))?;
            }
            if !visited.insert(url.as_str().to_string()) {
                return Err(FetchError::RedirectLoop(url.to_string()));
            }
            let addresses = self.resolve(&host, deadline).await?;
            if let Some(private) = addresses.iter().find(|address| !is_public_ip(**address)) {
                return Err(FetchError::PrivateAddress(*private));
            }
            let address = *addresses
                .first()
                .ok_or_else(|| FetchError::Dns(format!("no addresses for {host}")))?;
            self.check_robots(&url, &host, address, deadline).await?;

            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(FetchError::Timeout);
            }
            let request = HttpRequest {
                url: url.clone(),
                host: host.clone(),
                address,
                timeout: remaining,
                user_agent: self.policy.user_agent.clone(),
            };
            let response = self.send(request, remaining, deadline).await?;

            if (300..400).contains(&response.status) {
                let location = header(&response.headers, "location")
                    .ok_or_else(|| FetchError::Transport("redirect without Location".into()))?;
                redirects += 1;
                if redirects > self.policy.max_redirects {
                    return Err(FetchError::TooManyRedirects);
                }
                url = url
                    .join(location)
                    .map_err(|error| FetchError::InvalidUrl(error.to_string()))?;
                continue;
            }
            if !(200..300).contains(&response.status) {
                return Err(FetchError::HttpStatus(response.status));
            }
            let status = response.status;
            let content_type = header(&response.headers, "content-type")
                .unwrap_or("application/octet-stream")
                .to_string();
            let (encoded_len, body) = read_body(response, &self.policy, deadline).await?;
            return Ok(Fetched {
                url,
                entry,
                status,
                encoded_len,
                body,
                content_type,
            });
        }
    }

    async fn resolve(&self, host: &str, deadline: Instant) -> Result<Vec<IpAddr>, FetchError> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(FetchError::Timeout);
        }
        let addresses = tokio::time::timeout(remaining, self.resolver.resolve(host))
            .await
            .map_err(|_| FetchError::Timeout)??;
        if addresses.is_empty() {
            return Err(FetchError::Dns(format!("no addresses for {host}")));
        }
        Ok(addresses)
    }

    async fn send(
        &self,
        request: HttpRequest,
        remaining: Duration,
        deadline: Instant,
    ) -> Result<HttpResponse, FetchError> {
        match tokio::time::timeout(remaining, self.transport.get(request)).await {
            Ok(Ok(response)) => Ok(response),
            // A transport may enforce its own shorter timeout; the retriever's deadline is the contract.
            Ok(Err(_)) if Instant::now() >= deadline => Err(FetchError::Timeout),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(FetchError::Timeout),
        }
    }

    async fn check_robots(
        &self,
        url: &Url,
        host: &str,
        address: IpAddr,
        deadline: Instant,
    ) -> Result<(), FetchError> {
        let origin = format!("{}://{}", url.scheme(), host);
        let cached = self.robots.lock().unwrap().get(&origin).cloned();
        let rules = match cached {
            Some(rules) => rules,
            None => {
                let rules = self.fetch_robots(url, host, address, deadline).await?;
                self.robots.lock().unwrap().insert(origin, rules.clone());
                rules
            }
        };
        let mut target = url.path().to_string();
        if let Some(query) = url.query() {
            target.push('?');
            target.push_str(query);
        }
        if rules.allows(&target) {
            Ok(())
        } else {
            Err(FetchError::RobotsDisallowed(target))
        }
    }

    async fn fetch_robots(
        &self,
        url: &Url,
        host: &str,
        address: IpAddr,
        deadline: Instant,
    ) -> Result<RobotsRules, FetchError> {
        let mut robots = url.clone();
        robots.set_path("/robots.txt");
        robots.set_query(None);
        robots.set_fragment(None);
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(FetchError::Timeout);
        }
        let request = HttpRequest {
            url: robots,
            host: host.to_string(),
            address,
            timeout: remaining,
            user_agent: self.policy.user_agent.clone(),
        };
        let response = self.send(request, remaining, deadline).await?;
        match response.status {
            200..=299 => {
                let (_, body) = read_body(response, &self.policy, deadline).await?;
                Ok(RobotsRules::parse(&String::from_utf8_lossy(&body)))
            }
            404 | 410 => Ok(RobotsRules::allow_all()),
            _ => Ok(RobotsRules::disallow_all()),
        }
    }

    fn cached(
        &self,
        url: &Url,
        entry: &SourceEntry,
    ) -> Result<Option<RetrievedDocument>, FetchError> {
        if entry.rights == Rights::Unknown {
            return Ok(None);
        }
        if let Some(document) = self.memory.lock().unwrap().get(url.as_str()).cloned() {
            return Ok(Some(document.cached_copy()));
        }
        if entry.rights.may_retain_snapshot() {
            return self.cache.read(url, entry);
        }
        Ok(None)
    }

    fn remember(&self, document: &RetrievedDocument) -> Result<Option<PathBuf>, FetchError> {
        if document.rights.may_retain_snapshot() {
            self.cache.write(document)
        } else {
            self.cache.write_metadata(document, None)?;
            Ok(None)
        }
    }

    fn record(&self, document: &RetrievedDocument, status: u16) -> Result<(), FetchError> {
        let payload = json!({
            "snapshot_id": document.snapshot_id,
            "url": document.url,
            "publisher": document.publisher,
            "origin_cluster": document.origin_cluster,
            "content_hash": document.content_hash,
            "retrieved_at": document.retrieved_at,
            "rights": document.rights.as_str(),
            "bytes": document.bytes,
            "text_bytes": document.text.len(),
            "fetch_ms": document.fetch_ms,
            "http_status": status,
        });
        let event = NewEvent::new("snapshot_retrieved", payload);
        let stream = format!("snapshot/{}", document.snapshot_id);
        // A later retrieval of unchanged content is new provenance, not a retry of the first.
        let idem_key = format!(
            "snapshot:{}:{}:{}:{}:{}:{}",
            document.url,
            document.content_hash,
            document.rights.as_str(),
            document.retrieved_at,
            document.fetch_ms,
            document.bytes
        );
        for _ in 0..3 {
            let expected = self
                .store
                .stream_len(&stream)
                .map_err(|error| FetchError::Store(error.to_string()))?;
            match self
                .store
                .append(&stream, Some(expected), vec![event.clone()], &idem_key)
            {
                Ok(_) | Err(AppendError::Replayed(_)) => return Ok(()),
                Err(AppendError::Conflict { .. }) => continue,
                Err(error) => return Err(FetchError::Store(error.to_string())),
            }
        }
        Err(FetchError::Store(
            "snapshot provenance conflicted repeatedly".into(),
        ))
    }
}

struct Fetched {
    url: Url,
    entry: SourceEntry,
    status: u16,
    encoded_len: usize,
    body: Vec<u8>,
    content_type: String,
}

struct Cache {
    dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct CacheEntry {
    url: String,
    publisher: String,
    origin_cluster: String,
    rights: Rights,
    content_hash: String,
    bytes: usize,
    text_bytes: usize,
    fetched_at: String,
    text_file: Option<String>,
}

impl Cache {
    fn new(dir: impl Into<PathBuf>) -> Result<Self, FetchError> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir).map_err(|error| FetchError::Io(error.to_string()))?;
        Ok(Self { dir })
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn read(
        &self,
        url: &Url,
        entry: &SourceEntry,
    ) -> Result<Option<RetrievedDocument>, FetchError> {
        let metadata_path = self.dir.join(format!("{}.json", cache_key(url.as_str())));
        if !metadata_path.exists() {
            return Ok(None);
        }
        let metadata: CacheEntry =
            serde_json::from_slice(&std::fs::read(&metadata_path).map_err(io_error)?)
                .map_err(|error| FetchError::Io(error.to_string()))?;
        if metadata.url != url.as_str() || metadata.rights != entry.rights {
            return Ok(None);
        }
        let Some(text_file) = metadata.text_file else {
            return Ok(None);
        };
        let text_path = self.dir.join(&text_file);
        let text = std::fs::read_to_string(&text_path).map_err(io_error)?;
        Ok(Some(RetrievedDocument {
            snapshot_id: snapshot_id(url, &metadata.content_hash),
            url: metadata.url,
            publisher: metadata.publisher,
            origin_cluster: metadata.origin_cluster,
            rights: metadata.rights,
            content_hash: metadata.content_hash,
            text,
            bytes: metadata.bytes,
            fetch_ms: 0,
            retrieved_at: metadata.fetched_at,
            from_cache: true,
            retained_path: Some(text_path),
        }))
    }

    fn write(&self, document: &RetrievedDocument) -> Result<Option<PathBuf>, FetchError> {
        if !document.rights.may_retain_snapshot() {
            self.write_metadata(document, None)?;
            return Ok(None);
        }
        let text_name = format!(
            "{}.txt",
            document.content_hash.trim_start_matches("sha256:")
        );
        let text_path = self.dir.join(&text_name);
        std::fs::write(&text_path, document.text.as_bytes()).map_err(io_error)?;
        self.write_metadata(document, Some(text_name))?;
        Ok(Some(text_path))
    }

    fn write_metadata(
        &self,
        document: &RetrievedDocument,
        text_file: Option<String>,
    ) -> Result<(), FetchError> {
        let metadata = CacheEntry {
            url: document.url.clone(),
            publisher: document.publisher.clone(),
            origin_cluster: document.origin_cluster.clone(),
            rights: document.rights,
            content_hash: document.content_hash.clone(),
            bytes: document.bytes,
            text_bytes: document.text.len(),
            fetched_at: document.retrieved_at.clone(),
            text_file,
        };
        let path = self.dir.join(format!("{}.json", cache_key(&document.url)));
        std::fs::write(
            path,
            serde_json::to_vec(&metadata).map_err(|error| FetchError::Io(error.to_string()))?,
        )
        .map_err(io_error)
    }
}

#[derive(Clone, Debug, Default)]
struct RobotsRules {
    rules: Vec<RobotRule>,
}

#[derive(Clone, Debug)]
struct RobotRule {
    allow: bool,
    pattern: String,
}

impl RobotsRules {
    fn allow_all() -> Self {
        Self::default()
    }

    fn disallow_all() -> Self {
        Self {
            rules: vec![RobotRule {
                allow: false,
                pattern: "/".into(),
            }],
        }
    }

    fn parse(text: &str) -> Self {
        let mut groups: Vec<(Vec<String>, Vec<RobotRule>)> = Vec::new();
        let mut agents: Vec<String> = Vec::new();
        let mut rules: Vec<RobotRule> = Vec::new();
        for raw in text.lines() {
            let raw = raw.trim();
            if raw.is_empty() {
                if !agents.is_empty() || !rules.is_empty() {
                    groups.push((std::mem::take(&mut agents), std::mem::take(&mut rules)));
                }
                continue;
            }
            // A comment-only line is not a blank line: it must not end the group.
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "user-agent" => {
                    if !rules.is_empty() {
                        groups.push((std::mem::take(&mut agents), std::mem::take(&mut rules)));
                    }
                    let agent = value.split('/').next().unwrap_or("").to_ascii_lowercase();
                    if !agent.is_empty() {
                        agents.push(agent);
                    }
                }
                "disallow" | "allow" if !agents.is_empty() && !value.is_empty() => {
                    rules.push(RobotRule {
                        allow: key == "allow",
                        pattern: value.into(),
                    });
                }
                _ => {}
            }
        }
        if !agents.is_empty() || !rules.is_empty() {
            groups.push((agents, rules));
        }

        // A specific group wins outright; the wildcard group is only a fallback.
        let our_agent = ROBOTS_AGENT.to_ascii_lowercase();
        let has_specific = groups
            .iter()
            .any(|(agents, _)| agents.iter().any(|agent| agent == &our_agent));
        let rules = groups
            .iter()
            .filter(|(agents, _)| {
                if has_specific {
                    agents.iter().any(|agent| agent == &our_agent)
                } else {
                    agents.iter().any(|agent| agent == "*")
                }
            })
            .flat_map(|(_, rules)| rules.iter().cloned())
            .collect();
        Self { rules }
    }

    fn allows(&self, path: &str) -> bool {
        let mut best: Option<(usize, bool)> = None;
        for rule in &self.rules {
            if robot_pattern_matches(&rule.pattern, path) {
                let length = rule.pattern.len();
                let replace = match best {
                    None => true,
                    Some((best_length, best_allow)) => {
                        length > best_length || (length == best_length && rule.allow && !best_allow)
                    }
                };
                if replace {
                    best = Some((length, rule.allow));
                }
            }
        }
        best.is_none_or(|(_, allow)| allow)
    }
}

// shortcut: robots wildcards and `$` only; no crawl-delay or sitemaps until a source needs them.
fn robot_pattern_matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(pattern) => (pattern, true),
        None => (pattern, false),
    };
    if !pattern.contains('*') {
        return if anchored {
            path == pattern
        } else {
            path.starts_with(pattern)
        };
    }
    let parts = pattern.split('*').collect::<Vec<_>>();
    if !path.starts_with(parts[0]) {
        return false;
    }
    let mut rest = &path[parts[0].len()..];
    for part in parts.iter().skip(1) {
        if part.is_empty() {
            continue;
        }
        let Some(position) = rest.find(part) else {
            return false;
        };
        rest = &rest[position + part.len()..];
    }
    !anchored || rest.is_empty()
}

async fn read_body(
    mut response: HttpResponse,
    policy: &FetchPolicy,
    deadline: Instant,
) -> Result<(usize, Vec<u8>), FetchError> {
    if let Some(length) =
        header(&response.headers, "content-length").and_then(|value| value.parse::<usize>().ok())
        && length > policy.max_bytes
    {
        return Err(FetchError::BodyTooLarge(policy.max_bytes));
    }
    let encoding = header(&response.headers, "content-encoding")
        .unwrap_or("identity")
        .to_string();
    let mut encoded = Vec::new();
    while let Some(chunk) = response.body.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            // A transport timeout during the body is still the retriever's deadline.
            Err(_) if Instant::now() >= deadline => return Err(FetchError::Timeout),
            Err(error) => return Err(error),
        };
        encoded.extend_from_slice(&chunk);
        if encoded.len() > policy.max_bytes {
            return Err(FetchError::BodyTooLarge(policy.max_bytes));
        }
    }
    let decoded = decode(&encoded, &encoding, policy.max_decompressed_bytes)?;
    Ok((encoded.len(), decoded))
}

fn decode(encoded: &[u8], encoding: &str, limit: usize) -> Result<Vec<u8>, FetchError> {
    let encodings = encoding
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    let mut data = encoded.to_vec();
    for encoding in encodings.iter().rev() {
        data = match encoding.to_ascii_lowercase().as_str() {
            "identity" => data,
            "gzip" | "x-gzip" => read_limited(flate2::read::GzDecoder::new(&data[..]), limit)?,
            "deflate" => read_limited(flate2::read::ZlibDecoder::new(&data[..]), limit)?,
            "br" => read_limited(brotli::Decompressor::new(&data[..], 4096), limit)?,
            other => return Err(FetchError::UnsupportedEncoding(other.to_string())),
        };
    }
    if data.len() > limit {
        return Err(FetchError::DecompressedTooLarge(limit));
    }
    Ok(data)
}

fn read_limited(reader: impl Read, limit: usize) -> Result<Vec<u8>, FetchError> {
    let mut out = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(io_error)?;
    if out.len() > limit {
        return Err(FetchError::DecompressedTooLarge(limit));
    }
    Ok(out)
}

fn header<'a>(headers: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    headers.get(name).map(String::as_str)
}

fn io_error(error: std::io::Error) -> FetchError {
    FetchError::Io(error.to_string())
}

fn cache_key(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    hex(&hasher.finalize())
}

fn snapshot_id(url: &Url, content_hash: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_str().as_bytes());
    hasher.update(b"\n");
    hasher.update(content_hash.as_bytes());
    format!("snap_{}", &hex(&hasher.finalize())[..16])
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => {
            if let Some(mapped) = address.to_ipv4_mapped() {
                return is_public_v4(mapped);
            }
            let segments = address.segments();
            !(address.is_loopback()
                || address.is_unspecified()
                || address.is_multicast()
                || address.is_unique_local()
                || address.is_unicast_link_local()
                || (segments[0] == 0x2001 && segments[1] == 0x0db8)
                || (segments[0] == 0x2001 && segments[1] == 0x0000)
                || segments[0] == 0x2002
                || (segments[0] == 0x0064 && segments[1] == 0xff9b))
        }
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let octets = address.octets();
    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_documentation()
        || address.is_unspecified()
        || address.is_multicast()
        || octets[0] == 0
        || (octets[0] == 100 && (octets[1] & 0xc0) == 64)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 198 && (octets[1] & 0xfe) == 18)
        || octets[0] >= 240)
}

/// RFC 3339 UTC without a fractional part: the snapshot event's retrieval time.
fn rfc3339(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    let millis = ms.rem_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = second_of_day / 3600;
    let minute = (second_of_day % 3600) / 60;
    let second = second_of_day % 60;
    if millis == 0 {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
    } else {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    (
        if month <= 2 { year + 1 } else { year },
        month as u32,
        day as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_formats_the_epoch_and_a_known_instant() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_790_000_000_000), "2026-09-21T14:13:20Z");
        assert_eq!(rfc3339(1_790_000_000_123), "2026-09-21T14:13:20.123Z");
    }

    #[test]
    fn robots_longest_match_and_allow_override() {
        let rules =
            RobotsRules::parse("User-agent: *\nDisallow: /private\nAllow: /private/public\n");
        assert!(!rules.allows("/private/secret"));
        assert!(rules.allows("/private/public/ok"));
        assert!(rules.allows("/public"));
        let wildcard = RobotsRules::parse("User-agent: *\nDisallow: /*.pdf$\n");
        assert!(!wildcard.allows("/manual.pdf"));
        assert!(wildcard.allows("/manual.pdf?download=1"));
    }

    #[test]
    fn private_and_metadata_addresses_are_not_public() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
        ] {
            assert!(
                !is_public_ip(address.parse().unwrap()),
                "{address} must not be public"
            );
        }
        assert!(is_public_ip("93.184.216.34".parse().unwrap()));
        assert!(is_public_ip("2606:4700:4700::1111".parse().unwrap()));
    }
}
