//! The Ember client: reserve, trace, send, validate, retry once, reconcile.
//!
//! This is the only module that names a model. Callers receive a [`Proposal`] carrying validated
//! output, or an [`Outcome`] that says plainly whether the call was refused, timed out, answered
//! with unparseable output, or failed. Providers never write domain events.

use crate::ember_cost::Pricing;
use crate::spend_guard::{Caps, GUIDE_CAP, Ledger, Reservation, Usage};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The only product model. There is no fallback.
pub const MODEL: &str = "muse-ember-1.0";
/// The Responses endpoint: the only network destination this crate knows.
pub const ENDPOINT: &str = "https://api.meta.ai/v1/responses";
/// Ember reasons at `max` by default; every request states its effort explicitly.
pub const DEFAULT_REASONING_EFFORT: &str = "max";
/// Client-side bound; a non-streamed request that runs long answers with a `504` instead.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// A structured request whose schema belongs to the caller (the core owns the domain schema).
#[derive(Clone, Debug)]
pub struct Request<'a> {
    /// `extraction`, `evaluation` or `answer`; the trace purpose.
    pub purpose: &'a str,
    /// `spike`, `guide`, `rehearsal` or `seed`; the budget bucket.
    pub bucket: &'a str,
    pub instructions: &'a str,
    /// Untrusted document or question text; the caller's instructions mark it as data.
    pub input: &'a str,
    /// JSON Schema name for `text.format.name`.
    pub schema_name: &'a str,
    pub schema: Value,
    pub max_output_tokens: u32,
    /// `None` sends the model's documented default explicitly.
    pub reasoning_effort: Option<&'a str>,
    /// Identifies the logical call. Repeating the identical request under it replays the first
    /// result without a network call or new spend.
    pub call_key: &'a str,
    /// The request's own conservative dollar ceiling; `$10` and `$7` always apply too.
    pub cap: &'a str,
}

/// A provider answer the caller's schema accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub output: Value,
    pub trace_id: String,
    pub usage: Usage,
}

/// What a call did. A failure is a visible result, never an invented success.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Outcome {
    pub ok: bool,
    /// `live_not_approved`, `circuit_open`, `budget_exhausted`, `context_window_exceeded`,
    /// `timeout`, `malformed_output`, `rate_limited`, `upstream_unavailable`.
    pub error: Option<String>,
    /// The final attempt's trace id; `None` only when nothing was attempted or traced.
    pub trace_id: Option<String>,
    pub output: Option<Value>,
    /// Attempts of this call that reached the network (including earlier attempts).
    pub network_attempts: u32,
    /// Attempts whose failure led to a retry. A retry that was refused counts here as `0`.
    pub network_free_retries: u32,
    /// No request was sent: live approval, budget, context window or breaker.
    pub refused: bool,
    /// An identical earlier call's stored result was returned.
    pub replayed: bool,
}

impl Outcome {
    fn local(error: &str, refused: bool, trace_id: Option<String>) -> Self {
        Self {
            ok: false,
            error: Some(error.to_owned()),
            trace_id,
            output: None,
            network_attempts: 0,
            network_free_retries: 0,
            refused,
            replayed: false,
        }
    }
}

/// Why a transport attempt failed. A timeout or unreachable endpoint is retried once; an HTTP
/// answer from the endpoint is a real answer for this call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    Transport(String),
    Http { status: u16, body: String },
}

/// The byte-level transport. Tests and fake mode implement it; only [`HttpTransport`] uses sockets.
pub trait Transport {
    fn send(&self, url: &str, key: &str, body: &str) -> Result<Value, TransportError>;
}

/// So one scripted transport can be shared between a test's client and its assertions.
impl<T: Transport + ?Sized> Transport for std::sync::Arc<T> {
    fn send(&self, url: &str, key: &str, body: &str) -> Result<Value, TransportError> {
        (**self).send(url, key, body)
    }
}

/// Blocking HTTPS via rustls. The client runs it on its own worker thread, not on Axum's runtime.
pub struct HttpTransport;

impl Transport for HttpTransport {
    fn send(&self, url: &str, key: &str, body: &str) -> Result<Value, TransportError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| TransportError::Transport(error.to_string()))?;
        let response = client
            .post(url)
            .bearer_auth(key)
            .header("content-type", "application/json")
            .body(body.to_owned())
            .send()
            .map_err(transport_error)?;
        let status = response.status().as_u16();
        let text = response.text().map_err(transport_error)?;
        if !(200..300).contains(&status) {
            return Err(TransportError::Http { status, body: text });
        }
        serde_json::from_str(&text).map_err(|_| TransportError::Http { status, body: text })
    }
}

fn transport_error(error: reqwest::Error) -> TransportError {
    match error.is_timeout() {
        true => TransportError::Timeout,
        false => TransportError::Transport(error.to_string()),
    }
}

/// A validated structured proposal for the deterministic core.
pub trait DecisionProvider {
    fn propose(&self, request: &Request<'_>) -> Result<Proposal, Outcome>;
}

#[derive(Default)]
struct Redactor(Mutex<Vec<String>>);

impl Redactor {
    /// Remembers the credential so no stored outcome can echo it back.
    fn remember(&self, secret: &str) {
        if !secret.is_empty() {
            self.0.lock().unwrap().push(secret.to_owned());
        }
    }

    fn apply(&self, text: &str) -> String {
        self.0
            .lock()
            .unwrap()
            .iter()
            .fold(text.to_owned(), |text, secret| {
                text.replace(secret.as_str(), "[redacted]")
            })
    }
}

/// The only model client. Share one through `Arc`; it is safe to call from any thread.
pub struct EmberClient<T: Transport> {
    transport: T,
    ledger: Ledger,
    pricing: Pricing,
    redactor: Redactor,
    key: Option<String>,
    sequence: AtomicU64,
}

impl<T: Transport> EmberClient<T> {
    /// A client with the given transport and key. The transport is always used: live mode gates
    /// happen inside [`EmberClient::send`], which re-reads the environment on every call.
    pub fn new(transport: T, ledger: Ledger, pricing: Pricing, key: &str) -> Self {
        let redactor = Redactor::default();
        redactor.remember(key);
        Self {
            transport,
            ledger,
            pricing,
            redactor,
            key: Some(key.to_owned()),
            sequence: AtomicU64::new(1),
        }
    }

    /// A local refusal (approval, budget, context window, breaker): traced, no network, no spend.
    fn refuse(&self, request: &Request<'_>, error: &str) -> Outcome {
        let trace_id = self
            .ledger
            .refused(request.call_key, request.purpose, request.bucket);
        Outcome::local(error, true, Some(trace_id))
    }

    /// The structured-output body without the credential.
    pub fn body(request: &Request<'_>) -> Value {
        json!({
            "model": MODEL,
            "instructions": request.instructions,
            "input": request.input,
            "store": false,
            "max_output_tokens": request.max_output_tokens.max(16),
            "reasoning": { "effort": request.reasoning_effort.unwrap_or(DEFAULT_REASONING_EFFORT) },
            "text": {
                "format": {
                    "type": "json_schema",
                    "name": request.schema_name,
                    "schema": request.schema,
                    "strict": true,
                }
            }
        })
    }

    /// The cache key of the exact call: call identity plus the full request body.
    fn fingerprint(request: &Request<'_>) -> String {
        format!("{}|{}", request.call_key, Self::body(request))
    }

    /// Reserve, trace, send, validate; one retry within its own reservation; then the result.
    pub fn send(&self, request: &Request<'_>) -> Outcome {
        // Re-read the environment on every call, so an approval change needs no restart.
        let approved = std::env::var("ALLOW_LIVE_EMBER").as_deref() == Ok("1");
        if std::env::var("EMBER_MODE").as_deref() == Ok("live") && !approved {
            return Outcome::local("live_not_approved", true, None);
        }
        if self.breaker_refuses() {
            return self.refuse(request, "circuit_open");
        }
        let fingerprint = Self::fingerprint(request);
        let stored = self
            .ledger
            .call_by_fingerprint(&fingerprint)
            .ok()
            .flatten()
            .and_then(|(_, result)| result);
        if let Some(outcome) =
            stored.and_then(|result| serde_json::from_str::<Outcome>(&result).ok())
        {
            // A replay returns the original trace identity and adds no row or spend.
            return Outcome {
                replayed: true,
                ..outcome
            };
        }
        self.sequence.fetch_add(1, Ordering::SeqCst);
        let caps = Caps::new(request.cap, GUIDE_CAP).unwrap_or_else(Caps::published);
        let reservation = match self.ledger.reserve(
            request.purpose,
            request.bucket,
            estimate_input_tokens(request),
            u64::from(request.max_output_tokens.max(16)),
            &self.pricing,
            &caps,
        ) {
            Ok(reservation) => reservation,
            Err(refusal) => {
                let error = match refusal {
                    crate::spend_guard::Refusal::ContextWindow { .. } => "context_window_exceeded",
                    _ => "budget_exhausted",
                };
                return self.refuse(request, error);
            }
        };
        // Each attempt fails visibly; only a timeout or an unreachable endpoint is retried, and a
        // retry must get its own reservation. The breaker counts network failures, not refusals.
        let mut retried = false;
        let mut failed_attempts = 0;
        let first = self.attempt(request, &reservation);
        let mut outcome = match first {
            Ok(attempt) => {
                self.record_success();
                attempt.success(&self.ledger, &reservation)
            }
            Err(failure) if !failure.retryable() => {
                failed_attempts = 1;
                failure.into_outcome(false)
            }
            Err(failure) => {
                failed_attempts = 1;
                match self
                    .ledger
                    .reserve_retry(&reservation, &self.pricing, &caps)
                {
                    // A retry that cannot be reserved fails visibly: no unguarded second attempt.
                    None => failure.into_outcome(false),
                    Some(retry) => {
                        retried = true;
                        match self.attempt(request, &retry) {
                            Ok(attempt) => {
                                self.record_success();
                                attempt.success(&self.ledger, &reservation)
                            }
                            Err(second) => {
                                failed_attempts = 2;
                                second.into_outcome(true)
                            }
                        }
                    }
                }
            }
        };
        if failed_attempts > 0 {
            self.count_failure();
            if failed_attempts > 1 {
                self.count_failure();
            }
        }
        outcome.network_free_retries = u32::from(retried);
        remember(&self.ledger, &reservation.call_id, &fingerprint, &outcome);
        outcome
    }

    /// One network attempt: trace row first, then transport, then parse and validate.
    fn attempt(
        &self,
        request: &Request<'_>,
        reservation: &Reservation,
    ) -> Result<Attempted, Failure> {
        let trace_id = self.ledger.begin(reservation, request.purpose);
        let body = Self::body(request).to_string();
        let key = self.key.clone().unwrap_or_default();
        let failed = |error: &'static str, outcome: &'static str| Failure {
            error,
            outcome,
            trace_id: trace_id.clone(),
        };
        match self.transport.send(ENDPOINT, &key, &body) {
            Err(TransportError::Timeout) => {
                self.ledger
                    .finish(&trace_id, "timeout", None, &self.pricing);
                Err(failed("timeout", "timeout"))
            }
            Err(TransportError::Transport(reason)) => {
                let _ = self.redactor.apply(&reason);
                self.ledger
                    .finish(&trace_id, "unavailable", None, &self.pricing);
                Err(failed("upstream_unavailable", "unavailable"))
            }
            Err(TransportError::Http { status: 429, .. }) => {
                self.ledger.finish(&trace_id, "error", None, &self.pricing);
                Err(failed("rate_limited", "error"))
            }
            Err(TransportError::Http { body, .. }) => {
                // Never retain the provider error body: it can echo private request text.
                let _ = self.redactor.apply(&body);
                self.ledger
                    .finish(&trace_id, "unavailable", None, &self.pricing);
                Err(failed("upstream_unavailable", "unavailable"))
            }
            Ok(response) => match read_response(&response) {
                Err(usage) => {
                    self.ledger
                        .finish(&trace_id, "malformed", usage, &self.pricing);
                    Err(failed("malformed_output", "malformed"))
                }
                Ok((output, usage)) => match validate(&output, &request.schema) {
                    Err(_) => {
                        self.ledger
                            .finish(&trace_id, "malformed", Some(usage), &self.pricing);
                        Err(failed("malformed_output", "malformed"))
                    }
                    Ok(()) => {
                        self.ledger
                            .finish(&trace_id, "ok", Some(usage), &self.pricing);
                        Ok(Attempted { output, trace_id })
                    }
                },
            },
        }
    }

    /// Opens after [`BREAKER_THRESHOLD`] failed attempts and closes once the bounded reset has
    /// elapsed on the ledger clock. The circuit test runs before the call cache, so a stored
    /// success cannot bypass an open breaker.
    /// The circuit lives in the ledger, so a new client for the same credential cannot reopen a
    /// circuit that repeated upstream failures have already opened.
    fn breaker_refuses(&self) -> bool {
        self.ledger.circuit_open()
    }

    fn record_success(&self) {
        self.ledger.record_success();
    }

    /// Each network attempt's outcome already updates the circuit inside the ledger's `finish`
    /// transaction; this is kept as the single seam for any future local failure accounting.
    fn count_failure(&self) {}
}

struct Attempted {
    output: Value,
    trace_id: String,
}

impl Attempted {
    fn success(self, ledger: &Ledger, reservation: &Reservation) -> Outcome {
        Outcome {
            ok: true,
            error: None,
            trace_id: Some(self.trace_id),
            output: Some(self.output),
            network_attempts: ledger.network_attempts(&reservation.call_id),
            network_free_retries: 0,
            refused: false,
            replayed: false,
        }
    }
}

impl<T: Transport> DecisionProvider for EmberClient<T> {
    fn propose(&self, request: &Request<'_>) -> Result<Proposal, Outcome> {
        let outcome = self.send(request);
        let (Some(output), Some(trace_id)) = (outcome.output.clone(), outcome.trace_id.clone())
        else {
            return Err(outcome);
        };
        let usage = self
            .ledger
            .usage_of(&trace_id)
            .ok()
            .flatten()
            .unwrap_or_default();
        Ok(Proposal {
            output,
            trace_id,
            usage,
        })
    }
}

struct Failure {
    error: &'static str,
    outcome: &'static str,
    trace_id: String,
}

impl Failure {
    /// Only a timeout or an unreachable endpoint is retried. A malformed answer, a rate limit or
    /// an HTTP error fails this call visibly.
    fn retryable(&self) -> bool {
        matches!(self.outcome, "timeout" | "unavailable")
    }

    fn into_outcome(self, retried: bool) -> Outcome {
        Outcome {
            ok: false,
            error: Some(self.error.to_owned()),
            trace_id: Some(self.trace_id),
            output: None,
            network_attempts: 1,
            network_free_retries: u32::from(retried),
            refused: false,
            replayed: false,
        }
    }
}

/// Extracts the assistant text and usage from a Responses body. A body without output text is
/// malformed even when its HTTP status was 200.
/// Stores the outcome under the call's own identity, so a later identical call replays it.
fn remember(ledger: &Ledger, call_id: &str, fingerprint: &str, outcome: &Outcome) {
    let _ = ledger.remember(
        call_id,
        fingerprint,
        &serde_json::to_string(outcome).unwrap_or_default(),
    );
}

fn read_response(response: &Value) -> Result<(Value, Usage), Option<Usage>> {
    let usage = response.get("usage").map(|usage| Usage {
        input_tokens: usage
            .get("input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        cached_input_tokens: usage
            .pointer("/input_tokens_details/cached_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        output_tokens: usage
            .get("output_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    });
    let text = response
        .get("output")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some("message"))
        .filter_map(|item| item.get("content").and_then(Value::as_array))
        .flatten()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some("output_text"))
        .find_map(|part| part.get("text").and_then(Value::as_str));
    let Some(text) = text else {
        return Err(usage);
    };
    match serde_json::from_str(text) {
        Ok(output) => Ok((output, usage.unwrap_or_default())),
        Err(_) => Err(usage),
    }
}

/// Checks the JSON Schema subset the client sends: object root with required keys, declared
/// types, array item types and `additionalProperties: false`. Real output is untrusted input.
fn validate(value: &Value, schema: &Value) -> Result<(), ()> {
    match schema.get("type").and_then(Value::as_str) {
        Some("object") => {
            let Value::Object(object) = value else {
                return Err(());
            };
            for required in schema
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if !object.contains_key(required.as_str().unwrap_or_default()) {
                    return Err(());
                }
            }
            let properties = schema.get("properties").and_then(Value::as_object);
            if schema.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
                for key in object.keys() {
                    if properties.is_some_and(|properties| !properties.contains_key(key)) {
                        return Err(());
                    }
                }
            }
            for (key, property) in properties.into_iter().flatten() {
                if let Some(item) = object.get(key) {
                    validate(item, property)?;
                }
            }
            Ok(())
        }
        Some("array") => {
            let Value::Array(items) = value else {
                return Err(());
            };
            for item in items {
                if let Some(items_schema) = schema.get("items") {
                    validate(item, items_schema)?;
                }
            }
            Ok(())
        }
        Some("string") => value.is_string().then_some(()).ok_or(()),
        Some("integer") => (value.is_i64() || value.is_u64()).then_some(()).ok_or(()),
        Some("number") => value.is_number().then_some(()).ok_or(()),
        Some("boolean") => value.is_boolean().then_some(()).ok_or(()),
        _ => Ok(()),
    }
}

/// A conservative input bound: UTF-8 bytes of everything sent are never fewer than tokens for
/// English text and include the schema and instructions overhead.
fn estimate_input_tokens(request: &Request<'_>) -> u64 {
    (request.input.len() + request.instructions.len() + request.schema.to_string().len()) as u64
}

#[allow(dead_code)]
fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
