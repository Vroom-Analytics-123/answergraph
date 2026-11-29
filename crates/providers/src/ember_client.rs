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
use crate::spend_guard::{Caps, Claim, GUIDE_CAP, Ledger, Refusal, Usage};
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
    /// The request's own conservative dollar ceiling; `$10` and `$7` always apply, and a cap may
    /// only tighten them.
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
    /// `approval_required`, `live_mode_disabled`, `bucket_mismatch`, `bucket_unknown`,
    /// `circuit_open`, `budget_exhausted`, `context_window_exceeded`, `retry_exhausted`,
    /// `trace_unavailable`, `in_flight`, `timeout`, `malformed_output`, `rate_limited`,
    /// `upstream_unavailable`.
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

/// How a client may reach the real endpoint. [`Approval::check`] is evaluated at the network
/// boundary on every attempt, so no earlier decision can let an unapproved call through.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    approval: Approval,
    key: Option<String>,
}

impl<T: Transport> EmberClient<T> {
    /// A scripted client: its transport is used directly and the live gates do not apply.
    pub fn scripted(transport: T, ledger: Ledger, pricing: Pricing, key: &str) -> Self {
        Self::with_approval(transport, ledger, pricing, key, Approval::Scripted)
    }

    /// The client that may reach the real endpoint when the live gates pass at send time.
    pub fn live(transport: T, ledger: Ledger, pricing: Pricing, key: &str) -> Self {
        Self::with_approval(transport, ledger, pricing, key, Approval::Live)
    }

    fn with_approval(
        transport: T,
        ledger: Ledger,
        pricing: Pricing,
        key: &str,
        approval: Approval,
    ) -> Self {
        let redactor = Redactor::default();
        redactor.remember(key);
        Self {
            transport,
            ledger,
            pricing,
            redactor,
            approval,
            key: Some(key.to_owned()),
        }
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

    /// Claim, reserve, trace, send, validate, retry once within its own reservation, settle.
    pub fn send(&self, request: &Request<'_>) -> Outcome {
        if let Err(error) = self.approval.check(request.bucket) {
            return Outcome::stopped(error, None);
        }
        let caps = match Caps::tighten(request.cap, GUIDE_CAP) {
            Some(caps) => caps,
            None => return Outcome::stopped("budget_exhausted", None),
        };
        let fingerprint = Self::fingerprint(request);
        let call_id = match self.ledger.claim(&fingerprint) {
            Ok(Claim::Started { call_id }) => call_id,
            Ok(Claim::Finished {
                call_id, result, ..
            }) => {
                return match serde_json::from_str::<Outcome>(&result) {
                    Ok(outcome) => Outcome {
                        replayed: true,
                        network_attempts: self.ledger.network_attempts(&call_id),
                        ..outcome
                    },
                    Err(_) => Outcome::stopped("trace_unavailable", None),
                };
            }
            Ok(Claim::InFlight(_)) => return Outcome::stopped("in_flight", None),
            Err(_) => return Outcome::stopped("trace_unavailable", None),
        };
        if self.ledger.circuit_open() {
            return self.refuse(&call_id, request, "circuit_open");
        }
        let first = match self.attempt(&call_id, request, &caps) {
            Ok(attempted) => attempted.settle(self, &call_id),
            // A local refusal of the first attempt is traced like any other refusal.
            Err(Failure::Stopped(error)) => return self.refuse(&call_id, request, error),
            // A lost answer keeps its reservation, so the retry reserves from what is left.
            Err(failure) if failure.retryable() => match self.attempt(&call_id, request, &caps) {
                Ok(attempted) => {
                    let mut outcome = attempted.settle(self, &call_id);
                    outcome.network_free_retries = 1;
                    outcome.retried = true;
                    self.remember(&call_id, &fingerprint, &outcome);
                    return outcome;
                }
                Err(Failure::Stopped(error)) => {
                    self.finish_refused(&call_id, request, &fingerprint, error)
                }
                Err(second) => {
                    let mut outcome = second.outcome(true);
                    outcome.retried = true;
                    outcome.network_attempts = self.ledger.network_attempts(&call_id);
                    self.finish_failed(&call_id, &fingerprint, outcome)
                }
            },
            Err(failure) => {
                return self.finish_failed(&call_id, &fingerprint, failure.outcome(false));
            }
        };
        self.remember(&call_id, &fingerprint, &first);
        first
    }

    /// A local refusal of a claimed call (breaker or budget): traced, no reservation, no network.
    fn refuse(&self, call_id: &str, request: &Request<'_>, error: &str) -> Outcome {
        let trace_id = self
            .ledger
            .refused(call_id, request.purpose, request.bucket)
            .ok();
        Outcome::stopped(error, trace_id)
    }

    /// A refused retry after a lost first attempt: its own refusal row, consuming the retry.
    fn finish_refused(
        &self,
        call_id: &str,
        request: &Request<'_>,
        fingerprint: &str,
        error: &str,
    ) -> Outcome {
        let trace_id = self
            .ledger
            .retry_refused(call_id, request.purpose, request.bucket)
            .ok();
        let outcome = Outcome::stopped(error, trace_id);
        self.remember(call_id, fingerprint, &outcome);
        outcome
    }

    fn finish_failed(&self, call_id: &str, fingerprint: &str, outcome: Outcome) -> Outcome {
        if outcome.trace_id.is_some() {
            self.remember(call_id, fingerprint, &outcome);
        }
        outcome
    }

    fn remember(&self, call_id: &str, fingerprint: &str, outcome: &Outcome) {
        let stored = serde_json::to_string(outcome).unwrap_or_default();
        let trace_id = outcome.trace_id.as_deref().unwrap_or_default();
        let _ = self
            .ledger
            .remember(call_id, fingerprint, trace_id, &stored);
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
        if let Err(error) = self.approval.check(&reservation.bucket) {
            return Err(Failure::Stopped(error));
        }
        let Ok(trace_id) = self.ledger.begin(&reservation, request.purpose) else {
            // No durable trace row means the request must not reach the network at all.
            return Err(Failure::TraceUnavailable);
        };
        let body = Self::body(request).to_string();
        let key = self.key.clone().unwrap_or_default();
        let sent = self.transport.send(ENDPOINT, &key, &body);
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
            Err(TransportError::Http { body, .. }) => {
                // Never retain the provider error body: it can echo private request text.
                let _ = self.redactor.apply(body);
                "unavailable"
            }
            Ok(_) => match &parsed {
                Some(Ok((output, _))) => match validate(output, &request.schema) {
                    Ok(()) => "ok",
                    Err(_) => "malformed",
                },
                _ => "malformed",
            },
        };
        let (output, usage) = match parsed {
            Some(Ok((output, usage))) if outcome == "ok" => (Some(output), Some(usage)),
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
    // A parsed answer without reported usage keeps its reservation, so its attempt fails closed.
    let usage = match usage {
        Some(usage) => usage,
        None => return Err(None),
    };
    match serde_json::from_str(text) {
        Ok(output) => Ok((output, usage)),
        Err(_) => Err(Some(usage)),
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

/// Validates the JSON Schema subset the client sends: object root with required keys, declared
/// types, array item types and bounds, `additionalProperties: false`, and enum members. Provider
/// output is untrusted input.
fn validate(value: &Value, schema: &Value) -> Result<(), String> {
    if let Some(members) = schema.get("enum").and_then(Value::as_array)
        && !members.contains(value)
    {
        return Err("schema_violation: value outside enum".to_owned());
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("object") => {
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
            if schema.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
                for key in object.keys() {
                    if properties.is_some_and(|properties| !properties.contains_key(key)) {
                        return Err("schema_violation: unexpected key".to_owned());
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
                return Err("schema_violation: expected array".to_owned());
            };
            if let Some(minimum) = schema.get("minItems").and_then(Value::as_u64)
                && (items.len() as u64) < minimum
            {
                return Err("schema_violation: too few items".to_owned());
            }
            for item in items {
                if let Some(items_schema) = schema.get("items") {
                    validate(item, items_schema)?;
                }
            }
            Ok(())
        }
        Some("string") if !value.is_string() => Err("schema_violation: expected string".to_owned()),
        Some("integer") => match value.as_f64() {
            Some(number) if number.fract() == 0.0 => within_bounds(schema, number),
            _ => Err("schema_violation: expected integer".to_owned()),
        },
        Some("number") => match value.as_f64() {
            Some(number) => within_bounds(schema, number),
            None => Err("schema_violation: expected number".to_owned()),
        },
        Some("boolean") if !value.is_boolean() => {
            Err("schema_violation: expected boolean".to_owned())
        }
        Some(kind) if !matches!(kind, "string" | "boolean" | "object" | "array") => {
            Err(format!("schema_violation: unsupported type {kind}"))
        }
        _ => Ok(()),
    }
}

fn within_bounds(schema: &Value, value: f64) -> Result<(), String> {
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
