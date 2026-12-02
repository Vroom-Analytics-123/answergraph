//! The Ember client: claim, reserve, trace, send, validate, retry once, settle.
//!
//! This is the only module that names a model. Callers receive a [`Proposal`] carrying validated
//! output, or an [`Outcome`] that says plainly whether the call was refused, timed out, answered
//! with unparseable output, or failed. Providers never write domain events.
//!
//! Every step that can lose money fails closed: the call claim and the attempt's trace row must be
//! durable before the network is touched; a durable finish must succeed before a result is handed
//! back; usage the endpoint did not report keeps its worst-case reservation; and the live gates are
//! evaluated at the network boundary on every attempt.

use crate::ember_cost::Pricing;
use crate::spend_guard::{Caps, Claim, Ledger, Refusal, Usage};
use serde_json::{Value, json};
use std::sync::Mutex;

/// The only product model. There is no fallback.
pub const MODEL: &str = "muse-ember-1.0";
/// The Responses endpoint: the only network destination this crate knows.
pub const ENDPOINT: &str = "https://api.meta.ai/v1/responses";
/// Ember reasons at `max` by default; every request states its effort explicitly.
pub const DEFAULT_REASONING_EFFORT: &str = "max";
/// The only supported hackathon buckets, from test-strategy §6.
pub const BUCKETS: [&str; 4] = ["spike", "guide", "rehearsal", "seed"];
/// Client-side bound; a non-streamed request that runs long answers with a `504` instead.
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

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
    /// The request's own conservative dollar ceiling; the published caps always apply, and a cap
    /// may only tighten them.
    pub cap: &'a str,
    /// What the caller believes it is allowed to do. The client never widens it: a network
    /// transport always needs [`Approval::Live`] and the live environment gates.
    pub approval: Approval,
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
    /// `approval_required`, `live_mode_disabled`, `bucket_mismatch`, `bucket_unknown`,
    /// `circuit_open`, `budget_exhausted`, `context_window_exceeded`, `retry_exhausted`,
    /// `trace_unavailable`, `in_flight`, `timeout`, `malformed_output`, `rate_limited`,
    /// `upstream_unavailable`, `provider_rejected`.
    pub error: Option<String>,
    /// The final attempt's trace id; `None` when nothing was sent or traced.
    pub trace_id: Option<String>,
    pub output: Option<Value>,
    /// Attempts of this call that reached the network (including earlier attempts).
    pub network_attempts: u32,
    /// The one failure that led to a retry, or `0`.
    pub network_free_retries: u32,
    /// No request was sent: approval, budget, context window, breaker, a lost claim race or a
    /// failed claim/trace write.
    pub refused: bool,
    /// An identical earlier call's stored result was returned.
    pub replayed: bool,
    /// This call cost a second network attempt after the first attempt's answer was lost.
    pub retried: bool,
    /// The result was returned but not stored for replay, so an identical later call will be
    /// sent (and spend) again. The attempt itself is durably traced either way.
    #[serde(default)]
    pub cache_write_failed: bool,
}

impl Outcome {
    fn stopped(error: &str, trace_id: Option<String>) -> Self {
        Self {
            ok: false,
            error: Some(error.to_owned()),
            trace_id,
            output: None,
            network_attempts: 0,
            network_free_retries: 0,
            refused: true,
            replayed: false,
            retried: false,
            cache_write_failed: false,
        }
    }
}

/// Why a transport attempt failed. A timeout or an unreachable endpoint is retried once; an HTTP
/// answer from the endpoint is a real answer for this call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    Transport(String),
    Http { status: u16, body: String },
}

/// The byte-level transport. Tests and fake mode implement it; only [`HttpTransport`] uses sockets.
pub trait Transport {
    /// Whether `send` can open a socket. The client refuses to send through such a transport
    /// unless the live gates pass, so choosing a constructor can never enable a live call.
    const NETWORK: bool = false;
    fn send(&self, url: &str, key: &str, body: &str) -> Result<Value, TransportError>;
}

/// So one scripted transport can be shared between a test's client and its assertions. The
/// wrapper reports the inner transport's reach, so wrapping a socket transport cannot hide it.
impl<T: Transport + ?Sized> Transport for std::sync::Arc<T> {
    const NETWORK: bool = T::NETWORK;

    fn send(&self, url: &str, key: &str, body: &str) -> Result<Value, TransportError> {
        (**self).send(url, key, body)
    }
}

/// Blocking HTTPS via rustls. The client runs it on its own worker thread, not on Axum's runtime.
pub struct HttpTransport;

impl Transport for HttpTransport {
    const NETWORK: bool = true;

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
            eprintln!("Ember Responses HTTP {status}");
            if let Ok(error) = serde_json::from_str::<Value>(&text) {
                for field in ["code", "param", "type"] {
                    if let Some(value) = error["error"][field].as_str()
                        && value.len() <= 160
                        && value
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "_.$[]-".contains(c))
                    {
                        eprintln!("Ember error {field}: {value}");
                    }
                }
            }
            return Err(TransportError::Http { status, body: text });
        }
        serde_json::from_str(&text).map_err(|_| TransportError::Http { status, body: text })
    }
}

/// A stub on this machine may stand in for the endpoint, and nothing else may: the API key must
/// never be sent off-host, so a non-loopback value is ignored rather than trusted. Production
/// leaves the variable unset and keeps the fixed endpoint.
fn loopback_endpoint(variable: &str, default: &str) -> String {
    let Ok(raw) = std::env::var(variable) else {
        return default.to_owned();
    };
    let raw = raw.trim();
    let Some(rest) = raw.strip_prefix("http://") else {
        return default.to_owned();
    };
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    let host = authority
        .rsplit_once(':')
        .map(|(host, _)| host)
        .unwrap_or(authority);
    match host {
        "127.0.0.1" | "localhost" | "[::1]" => raw.to_owned(),
        _ => default.to_owned(),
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

/// How a call may reach the real endpoint. [`Approval::check`] is evaluated at the network
/// boundary on every attempt, so no earlier decision can let an unapproved call through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approval {
    /// Tests: a scripted or in-process transport that never reaches the endpoint.
    Scripted,
    /// The live mode, judged from the process environment for each attempt.
    Live,
}

impl Approval {
    /// The live gates from AGENTS.md: `EMBER_MODE=live`, `ALLOW_LIVE_EMBER=1`, and a declared
    /// bucket that matches `EMBER_BUCKET`. Anything else is a refusal with the reason.
    pub fn check(&self, bucket: &str) -> Result<(), &'static str> {
        if *self == Approval::Scripted {
            return Ok(());
        }
        if !BUCKETS.contains(&bucket) {
            return Err("bucket_unknown");
        }
        match std::env::var("EMBER_MODE").as_deref() {
            Ok("live") => {}
            _ => return Err("live_mode_disabled"),
        }
        match std::env::var("ALLOW_LIVE_EMBER").as_deref() {
            Ok("1") => {}
            _ => return Err("approval_required"),
        }
        match std::env::var("EMBER_BUCKET").as_deref() {
            Ok(declared) if declared == bucket => Ok(()),
            Ok(declared) if !BUCKETS.contains(&declared) => Err("bucket_unknown"),
            _ => Err("bucket_mismatch"),
        }
    }
}

#[derive(Default)]
struct Redactor(Mutex<Vec<String>>);

impl Redactor {
    /// Remembers the credential so no returned text can echo it back.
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
    /// The published allowance this process enforces. Defaults to the `$10`/`$7` hackathon caps.
    published: Caps,
}

impl<T: Transport> EmberClient<T> {
    /// A client for the given transport. Approval is the request's, never the constructor's: a
    /// network transport still needs [`Approval::Live`] and the live gates at every attempt.
    pub fn new(transport: T, ledger: Ledger, pricing: Pricing, key: &str) -> Self {
        let redactor = Redactor::default();
        redactor.remember(key);
        Self {
            transport,
            ledger,
            pricing,
            redactor,
            key: Some(key.to_owned()),
            published: Caps::published(),
        }
    }

    /// A hosted process publishes its own allowance (up to `$25`); every request is still
    /// tightened against it, so this never widens a request beyond the configured caps.
    pub fn with_published(mut self, published: Caps) -> Self {
        self.published = published;
        self
    }

    /// The spend guard this client actually uses; the operator trace reads its totals.
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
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

    /// The gate at the network boundary, judged for this attempt: a transport that can open a
    /// socket always needs the caller's [`Approval::Live`] and the environment gates, whatever
    /// constructor was used, so choosing the transport can never widen the request's approval.
    fn boundary(&self, bucket: &str, approval: Approval) -> Result<(), &'static str> {
        if T::NETWORK && approval != Approval::Live {
            return Err("approval_required");
        }
        approval.check(bucket)
    }

    /// Claim, reserve, trace, send, validate, retry once within its own reservation, settle.
    pub fn send(&self, request: &Request<'_>) -> Outcome {
        if let Err(error) = self.boundary(request.bucket, request.approval) {
            return Outcome::stopped(error, None);
        }
        let guide = self.published.guide().to_string();
        let caps = match Caps::tighten_within(&self.published, request.cap, &guide) {
            Some(caps) => caps,
            None => return Outcome::stopped("budget_exhausted", None),
        };
        let fingerprint = Self::fingerprint(request);
        let call_id = match self.ledger.claim(&fingerprint) {
            Ok(Claim::Started { call_id }) => call_id,
            Ok(Claim::Finished {
                call_id,
                result,
                state,
                ..
            }) => {
                if let Some(cached) = Self::cached_success(result.as_deref()) {
                    return self.replayed(&call_id, cached);
                }
                // A result already delivered but not stored is never re-sent. Every other
                // terminal outcome (refusal, provider error) is stale: drop it and let this call
                // be made for real instead of replaying a failure forever.
                if state == "unreplayable" {
                    return Outcome::stopped("in_flight", None);
                }
                if self.ledger.release(&call_id).is_err() {
                    return Outcome::stopped("trace_unavailable", None);
                }
                match self.ledger.claim(&fingerprint) {
                    Ok(Claim::Started { call_id }) => call_id,
                    Ok(Claim::Finished {
                        call_id, result, ..
                    }) => {
                        // A concurrent caller won the retry. Reuse only a real success.
                        return match Self::cached_success(result.as_deref()) {
                            Some(cached) => self.replayed(&call_id, cached),
                            None => Outcome::stopped("in_flight", None),
                        };
                    }
                    Ok(Claim::InFlight(_)) => return Outcome::stopped("in_flight", None),
                    Err(_) => return Outcome::stopped("trace_unavailable", None),
                }
            }
            Ok(Claim::InFlight(_)) => return Outcome::stopped("in_flight", None),
            Err(_) => return Outcome::stopped("trace_unavailable", None),
        };
        if self.ledger.circuit_open() {
            return self.refuse(&call_id, request, "circuit_open");
        }
        let mut outcome = match self.attempt(&call_id, request, &caps) {
            Ok(attempted) => attempted.settle(self, &call_id),
            // A local refusal of the first attempt is traced like any other refusal.
            Err(Failure::Stopped(error)) => return self.refuse(&call_id, request, error),
            // A lost answer keeps its reservation, so the retry reserves from what is left.
            Err(failure) if failure.retryable() => match self.attempt(&call_id, request, &caps) {
                Ok(attempted) => {
                    let mut outcome = attempted.settle(self, &call_id);
                    outcome.network_free_retries = 1;
                    outcome.retried = true;
                    outcome
                }
                Err(Failure::Stopped(error)) => {
                    return self.finish_refused(&call_id, request, error);
                }
                Err(second) => {
                    let mut outcome = second.outcome(true);
                    outcome.retried = true;
                    outcome.network_attempts = self.ledger.network_attempts(&call_id);
                    return self.finish_failed(&call_id, outcome);
                }
            },
            Err(failure) => {
                return self.finish_failed(&call_id, failure.outcome(false));
            }
        };
        self.remember(&call_id, &fingerprint, &mut outcome);
        outcome
    }

    /// A local refusal of a claimed call (breaker or budget): traced, no reservation, no network,
    /// and never cached. The next identical call is allowed to try again.
    fn refuse(&self, call_id: &str, request: &Request<'_>, error: &str) -> Outcome {
        let trace_id = self
            .ledger
            .refused(call_id, request.purpose, request.bucket)
            .ok();
        let _ = self.ledger.release(call_id);
        Outcome::stopped(error, trace_id)
    }

    /// A refused retry after a lost first attempt: its own refusal row, consuming the retry.
    fn finish_refused(&self, call_id: &str, request: &Request<'_>, error: &str) -> Outcome {
        let trace_id = self
            .ledger
            .retry_refused(call_id, request.purpose, request.bucket)
            .ok();
        let _ = self.ledger.release(call_id);
        Outcome::stopped(error, trace_id)
    }

    fn finish_failed(&self, call_id: &str, outcome: Outcome) -> Outcome {
        // A timeout, provider error or malformed answer is traced and settled, but it is not an
        // answer: drop its claim so an identical later call can be attempted again.
        let _ = self.ledger.release(call_id);
        outcome
    }

    /// Replays a validated success only; a stored refusal or error is never an answer.
    fn cached_success(result: Option<&str>) -> Option<Outcome> {
        let outcome: Outcome = serde_json::from_str(result?).ok()?;
        (outcome.ok && outcome.output.is_some()).then_some(outcome)
    }

    fn replayed(&self, call_id: &str, outcome: Outcome) -> Outcome {
        Outcome {
            replayed: true,
            network_attempts: self.ledger.network_attempts(call_id),
            ..outcome
        }
    }

    /// Stores a validated success for replay. A failure here does not invalidate the durable
    /// attempt trace or the settled spend; it only means a later identical call is sent again,
    /// so the caller is told with `cache_write_failed` rather than a claim that everything
    /// persisted.
    fn remember(&self, call_id: &str, fingerprint: &str, outcome: &mut Outcome) {
        // Only a validated success is a reusable answer; a refusal or error must stay retryable.
        if !outcome.ok || outcome.output.is_none() {
            let _ = self.ledger.release(call_id);
            return;
        }
        let stored = serde_json::to_string(&*outcome).unwrap_or_default();
        let trace_id = outcome.trace_id.as_deref().unwrap_or_default();
        outcome.cache_write_failed = self
            .ledger
            .remember(call_id, fingerprint, trace_id, &stored)
            .is_err();
        if outcome.cache_write_failed {
            // The result is real and already handed back; it is simply not replayable.
            let _ = self.ledger.mark_unreplayable(call_id);
        }
    }

    /// One network attempt under its own reservation: the durable trace row comes first.
    fn attempt(
        &self,
        call_id: &str,
        request: &Request<'_>,
        caps: &Caps,
    ) -> Result<Attempted, Failure> {
        let reservation = self
            .ledger
            .reserve_for_call(
                call_id,
                request.purpose,
                request.bucket,
                estimate_input_tokens(request),
                u64::from(request.max_output_tokens.max(16)),
                &self.pricing,
                caps,
            )
            .map_err(|refusal| match refusal {
                Refusal::ContextWindow { .. } => Failure::Stopped("context_window_exceeded"),
                Refusal::RetryExhausted => Failure::Stopped("retry_exhausted"),
                _ => Failure::Stopped("budget_exhausted"),
            })?;
        // The gate is re-checked at the boundary, for the reservation's bucket, on every attempt.
        if let Err(error) = self.boundary(&reservation.bucket, request.approval) {
            return Err(Failure::Stopped(error));
        }
        let Ok(trace_id) = self.ledger.begin(&reservation, request.purpose) else {
            // No durable trace row means the request must not reach the network at all.
            return Err(Failure::TraceUnavailable);
        };
        let body = Self::body(request).to_string();
        let key = self.key.clone().unwrap_or_default();
        let endpoint = loopback_endpoint("EMBER_ENDPOINT", ENDPOINT);
        let sent = self.transport.send(&endpoint, &key, &body);
        let parsed = match &sent {
            Ok(response) => Some(read_response(response)),
            Err(_) => None,
        };
        let outcome = match &sent {
            Err(TransportError::Timeout) => "timeout",
            Err(TransportError::Transport(reason)) => {
                let _ = self.redactor.apply(reason);
                "unavailable"
            }
            Err(TransportError::Http { status: 429, .. }) => "error",
            Err(TransportError::Http {
                status: 400..=499, ..
            }) => "rejected",
            Err(TransportError::Http { body, .. }) => {
                // Never retain the provider error body: it can echo private request text.
                let _ = self.redactor.apply(body);
                "unavailable"
            }
            Ok(_) => match &parsed {
                Some(Ok((output, _))) => match validate(output, &request.schema) {
                    Ok(()) => "ok",
                    Err(error) => {
                        eprintln!("Ember output failed schema validation: {error}");
                        "malformed"
                    }
                },
                _ => "malformed",
            },
        };
        let (output, usage) = match parsed {
            Some(Ok((output, usage))) if outcome == "ok" => (Some(output), Some(usage)),
            Some(Ok((_, usage))) => (None, Some(usage)),
            Some(Err(usage)) => (None, usage),
            _ => (None, None),
        };
        // The finish is durable or the attempt is not accounted: never use its result.
        if self
            .ledger
            .finish(&trace_id, outcome, usage, &self.pricing)
            .is_err()
        {
            return Err(Failure::TraceUnavailable);
        }
        match output {
            Some(output) => Ok(Attempted { output, trace_id }),
            None => Err(Failure::Ended(trace_id, outcome)),
        }
    }
}

struct Attempted {
    output: Value,
    trace_id: String,
}

impl Attempted {
    /// A validated answer is handed back only after its durable settlement.
    fn settle<T: Transport>(self, client: &EmberClient<T>, call_id: &str) -> Outcome {
        Outcome {
            ok: true,
            error: None,
            trace_id: Some(self.trace_id),
            output: Some(self.output),
            network_attempts: client.ledger.network_attempts(call_id),
            network_free_retries: 0,
            refused: false,
            replayed: false,
            retried: false,
            cache_write_failed: false,
        }
    }
}

/// A failed attempt or a local stop, with the error the caller sees.
enum Failure {
    Stopped(&'static str),
    TraceUnavailable,
    Ended(String, &'static str),
}

impl Failure {
    fn retryable(&self) -> bool {
        matches!(
            self,
            Failure::Ended(_, "timeout") | Failure::Ended(_, "unavailable")
        )
    }

    fn outcome(self, retried: bool) -> Outcome {
        let (error, trace_id) = match self {
            Failure::Stopped(error) => (error.to_owned(), None),
            Failure::TraceUnavailable => ("trace_unavailable".to_owned(), None),
            Failure::Ended(trace_id, outcome) => {
                let error = match outcome {
                    "timeout" => "timeout",
                    "unavailable" => "upstream_unavailable",
                    "rejected" => "provider_rejected",
                    "error" => "rate_limited",
                    "malformed" => "malformed_output",
                    other => other,
                };
                (error.to_owned(), Some(trace_id))
            }
        };
        Outcome {
            ok: false,
            error: Some(error),
            trace_id,
            output: None,
            network_attempts: 1,
            network_free_retries: u32::from(retried),
            refused: false,
            replayed: false,
            retried: false,
            cache_write_failed: false,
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
        let usage = match self.ledger.usage_of(&trace_id).ok().flatten() {
            Some(usage) => usage,
            None => return Err(Outcome::stopped("trace_unavailable", Some(trace_id))),
        };
        Ok(Proposal {
            output,
            trace_id,
            usage,
        })
    }
}

/// Extracts the assistant text and usage from a Responses body. A body without output text is
/// malformed even when its HTTP status was 200; a 2xx answer without a complete usage object is
/// reported as usage-free so its reservation stays outstanding.
fn read_response(response: &Value) -> Result<(Value, Usage), Option<Usage>> {
    let usage = response.get("usage").and_then(complete_usage);
    if response
        .get("status")
        .and_then(Value::as_str)
        .is_some_and(|status| status != "completed")
    {
        eprintln!(
            "Ember response was not completed; output limit reached: {}",
            response
                .pointer("/incomplete_details/reason")
                .and_then(Value::as_str)
                == Some("max_output_tokens")
        );
        return Err(usage);
    }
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
        eprintln!("Ember response contained no output text");
        return Err(usage);
    };
    // A parsed answer without reported usage keeps its reservation, so its attempt fails closed.
    let usage = match usage {
        Some(usage) => usage,
        None => return Err(None),
    };
    match serde_json::from_str(text) {
        Ok(output) => Ok((output, usage)),
        Err(_) => {
            eprintln!("Ember output was not JSON ({} bytes)", text.len());
            Err(Some(usage))
        }
    }
}

/// A usage object that reports the two token counts billing depends on. A partial usage object
/// (say, output tokens only) cannot price the request, so it is not treated as reported usage.
fn complete_usage(usage: &Value) -> Option<Usage> {
    let input = usage.get("input_tokens").and_then(Value::as_u64)?;
    let output = usage.get("output_tokens").and_then(Value::as_u64)?;
    let cached = usage
        .pointer("/input_tokens_details/cached_tokens")
        .and_then(Value::as_u64);
    Some(Usage {
        input_tokens: input,
        cached_input_tokens: cached.unwrap_or(0),
        output_tokens: output,
    })
}

/// The keywords this client's schema contract understands. Anything else is refused, so a
/// schemars-generated schema with a construct this does not implement can never validate by
/// accident: the proposal fails as malformed instead of passing unvalidated.
const SUPPORTED_KEYWORDS: [&str; 26] = [
    "$schema",
    "$id",
    "$defs",
    "$comment",
    "$ref",
    "title",
    "description",
    "default",
    "deprecated",
    "examples",
    "readOnly",
    "writeOnly",
    "type",
    "enum",
    "const",
    "properties",
    "required",
    "items",
    "additionalProperties",
    "minItems",
    "maxItems",
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "format",
];
/// The combinators this validator evaluates. Every other keyword is refused, so a construct it
/// does not implement (`not`, `if`/`then`, `patternProperties`, ...) fails the proposal closed
/// instead of being accepted unchecked.
const SUPPORTED_COMBINATORS: [&str; 3] = ["anyOf", "oneOf", "allOf"];

/// Validates a proposal against the request's schema. Provider output is untrusted input.
///
/// The supported draft 2020-12 contract is deliberately narrow: object `properties`, `required`
/// and `additionalProperties: false`; arrays with `items`, `minItems` and `maxItems`; the
/// string/number/integer/boolean types, including a union of them; `enum`, `const`, numeric
/// bounds, `minLength`; `anyOf`, `oneOf` and `allOf`; and local `$ref` into `$defs`. Everything
/// else — an unimplemented keyword, an external or missing `$ref` — is a violation, never a pass.
fn validate(value: &Value, schema: &Value) -> Result<(), String> {
    validate_at(value, schema, schema, 0)
}

fn validate_at(value: &Value, schema: &Value, root: &Value, depth: usize) -> Result<(), String> {
    if depth > 32 {
        return Err("schema_violation: schema nests too deeply".to_owned());
    }
    let Value::Object(schema) = schema else {
        // `true` accepts anything; `false` and non-objects accept nothing.
        return match schema {
            Value::Bool(true) => Ok(()),
            _ => Err("schema_violation: unsupported schema".to_owned()),
        };
    };
    for keyword in schema.keys() {
        if !SUPPORTED_KEYWORDS.contains(&keyword.as_str())
            && !SUPPORTED_COMBINATORS.contains(&keyword.as_str())
        {
            return Err(format!("schema_violation: unsupported keyword {keyword}"));
        }
    }
    // `$ref` and its siblings both apply in draft 2020-12: the reference does not replace them.
    if let Some(reference) = schema.get("$ref") {
        let target = resolve_reference(root, reference.as_str().unwrap_or_default())
            .ok_or_else(|| "schema_violation: unresolvable $ref".to_owned())?;
        validate_at(value, target, root, depth + 1)?;
        let siblings: serde_json::Map<String, Value> = schema
            .iter()
            .filter(|(keyword, _)| keyword.as_str() != "$ref")
            .map(|(keyword, argument)| (keyword.clone(), argument.clone()))
            .collect();
        return validate_at(value, &Value::Object(siblings), root, depth + 1);
    }
    if let Some(branches) = schema.get("allOf").and_then(Value::as_array) {
        for branch in branches {
            validate_at(value, branch, root, depth + 1)?;
        }
    }
    // `anyOf` and `oneOf` are separate constraints: a schema may state both, and each applies.
    if let Some(branches) = schema.get("anyOf").and_then(Value::as_array) {
        let matching = branches
            .iter()
            .filter(|branch| validate_at(value, branch, root, depth + 1).is_ok())
            .count();
        if matching == 0 {
            return Err("schema_violation: no anyOf branch matches".to_owned());
        }
    }
    if let Some(branches) = schema.get("oneOf").and_then(Value::as_array) {
        let matching = branches
            .iter()
            .filter(|branch| validate_at(value, branch, root, depth + 1).is_ok())
            .count();
        if matching != 1 {
            return Err("schema_violation: oneOf needs exactly one matching branch".to_owned());
        }
    }
    if let Some(members) = schema.get("enum").and_then(Value::as_array)
        && !members.contains(value)
    {
        return Err("schema_violation: value outside enum".to_owned());
    }
    if let Some(expected) = schema.get("const")
        && expected != value
    {
        return Err("schema_violation: value is not the const".to_owned());
    }
    let kinds: Vec<&str> = match schema.get("type") {
        Some(Value::String(kind)) => vec![kind.as_str()],
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    if !kinds.is_empty() && !kinds.iter().any(|kind| matches_type(value, kind)) {
        return Err(format!("schema_violation: expected {}", kinds.join(" or ")));
    }
    if kinds.contains(&"object") || schema.contains_key("properties") {
        validate_object(value, schema, root, depth)?;
    }
    if kinds.contains(&"array") || schema.contains_key("items") {
        validate_array(value, schema, root, depth)?;
    }
    // Numeric and length bounds apply to a value of that kind, whatever the declared type union.
    if value.is_number() {
        within_bounds(schema, value.as_f64().unwrap_or_default())?;
    }
    if let Some(minimum) = schema.get("minLength").and_then(Value::as_u64)
        && value
            .as_str()
            .is_some_and(|text| (text.chars().count() as u64) < minimum)
    {
        return Err("schema_violation: string too short".to_owned());
    }
    if let Some(maximum) = schema.get("maxLength").and_then(Value::as_u64)
        && value
            .as_str()
            .is_some_and(|text| (text.chars().count() as u64) > maximum)
    {
        return Err("schema_violation: string too long".to_owned());
    }
    Ok(())
}

fn matches_type(value: &Value, kind: &str) -> bool {
    match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => value.as_f64().is_some_and(|number| number.fract() == 0.0),
        _ => false,
    }
}

fn validate_object(
    value: &Value,
    schema: &serde_json::Map<String, Value>,
    root: &Value,
    depth: usize,
) -> Result<(), String> {
    let Value::Object(object) = value else {
        return Err("schema_violation: expected object".to_owned());
    };
    for required in schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if !object.contains_key(required.as_str().unwrap_or_default()) {
            return Err("schema_violation: missing required key".to_owned());
        }
    }
    let properties = schema.get("properties").and_then(Value::as_object);
    let declared = |key: &String| properties.is_some_and(|properties| properties.contains_key(key));
    // `additionalProperties` applies to every key not in `properties`: `false` forbids it and a
    // subschema constrains it. Any other value is not a shape this validator implements.
    match schema.get("additionalProperties") {
        None => {}
        Some(Value::Bool(false)) => {
            if let Some(key) = object.keys().find(|key| !declared(key)) {
                return Err(format!("schema_violation: unexpected key {key}"));
            }
        }
        Some(Value::Bool(true)) => {}
        Some(additional) => {
            for (key, item) in object.iter().filter(|(key, _)| !declared(key)) {
                validate_at(item, additional, root, depth + 1).map_err(|error| {
                    format!("schema_violation: additional property {key}: {error}")
                })?;
            }
        }
    }
    for (key, property) in properties.into_iter().flatten() {
        if let Some(item) = object.get(key) {
            validate_at(item, property, root, depth + 1)?;
        }
    }
    Ok(())
}

fn validate_array(
    value: &Value,
    schema: &serde_json::Map<String, Value>,
    root: &Value,
    depth: usize,
) -> Result<(), String> {
    let Value::Array(items) = value else {
        return Err("schema_violation: expected array".to_owned());
    };
    if let Some(minimum) = schema.get("minItems").and_then(Value::as_u64)
        && (items.len() as u64) < minimum
    {
        return Err("schema_violation: too few items".to_owned());
    }
    if let Some(maximum) = schema.get("maxItems").and_then(Value::as_u64)
        && (items.len() as u64) > maximum
    {
        return Err("schema_violation: too many items".to_owned());
    }
    if let Some(item_schema) = schema.get("items") {
        for item in items {
            validate_at(item, item_schema, root, depth + 1)?;
        }
    }
    Ok(())
}

/// A local JSON pointer such as `#/$defs/Fact`, resolved against the schema document.
fn resolve_reference<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    let pointer = reference.strip_prefix('#')?;
    if !pointer.is_empty() && !pointer.starts_with('/') {
        return None;
    }
    root.pointer(pointer)
}

fn within_bounds(schema: &serde_json::Map<String, Value>, value: f64) -> Result<(), String> {
    if let Some(minimum) = schema.get("minimum").and_then(Value::as_f64)
        && value < minimum
    {
        return Err("schema_violation: below minimum".to_owned());
    }
    if let Some(maximum) = schema.get("maximum").and_then(Value::as_f64)
        && value > maximum
    {
        return Err("schema_violation: above maximum".to_owned());
    }
    Ok(())
}

/// A conservative input bound: UTF-8 bytes of everything sent are never fewer than tokens for
/// English text and include the schema and instructions overhead.
fn estimate_input_tokens(request: &Request<'_>) -> u64 {
    (request.input.len() + request.instructions.len() + request.schema.to_string().len()) as u64
}

#[cfg(test)]
mod endpoint_guard_tests {
    use super::loopback_endpoint;

    /// The key may only travel to an on-machine stub: a public override is ignored, not trusted.
    #[test]
    fn only_a_loopback_override_replaces_the_fixed_endpoint() {
        let variable = "ANSWERGRAPH_TEST_EMBER_ENDPOINT";
        unsafe {
            std::env::set_var(variable, "https://api.meta.ai/v1/responses");
        }
        assert_eq!(loopback_endpoint(variable, "fixed"), "fixed");
        unsafe {
            std::env::set_var(variable, "http://127.0.0.1:9/v1/responses");
        }
        assert_eq!(
            loopback_endpoint(variable, "fixed"),
            "http://127.0.0.1:9/v1/responses"
        );
        unsafe {
            std::env::set_var(variable, "http://localhost:9/v1/responses");
        }
        assert_eq!(
            loopback_endpoint(variable, "fixed"),
            "http://localhost:9/v1/responses"
        );
        unsafe {
            std::env::set_var(variable, "http://evil.example.com/v1/responses");
        }
        assert_eq!(loopback_endpoint(variable, "fixed"), "fixed");
        unsafe {
            std::env::remove_var(variable);
        }
    }
}
