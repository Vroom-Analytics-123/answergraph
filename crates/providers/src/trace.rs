//! Where the private trace lives, the operator summary, and the fake-mode transport.

use crate::ember_client::{Transport, TransportError};
use crate::spend_guard::{Attempt, Caps, Ledger, Totals};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The default private trace path. Git-ignored, never served, never committed.
pub const DEFAULT_TRACE_DB: &str = "data/trace.db";
/// Overrides the trace path for demos, e2e runs and operator tooling.
pub const TRACE_DB_ENV: &str = "TRACE_DB";

/// The server's operating mode. Fake mode is for tests and demos and is refused in a process
/// that declares itself production.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Production,
    Fake,
}

impl Mode {
    pub fn from_env() -> Result<Self, String> {
        match std::env::var("EMBER_MODE").as_deref() {
            Ok("fake") if std::env::var("ANSWERGRAPH_PRODUCTION").as_deref() == Ok("1") => {
                Err("fake mode is not allowed in a production process".to_owned())
            }
            Ok("fake") => Ok(Self::Fake),
            _ => Ok(Self::Production),
        }
    }

    pub fn is_fake(self) -> bool {
        self == Self::Fake
    }
}

/// The operator view: the process's published caps, settled and outstanding totals, and every
/// attempt.
pub fn summary(ledger: &Ledger, mode: Mode, caps: &Caps) -> Value {
    let totals: Totals = ledger.totals();
    let calls: Vec<Value> = ledger
        .rows()
        .unwrap_or_default()
        .iter()
        .map(row_json)
        .collect();
    json!({
        "mode": match mode { Mode::Fake => "fake", Mode::Production => "live" },
        "totals": {
            "spent": totals.spent().to_string(),
            "reserved": totals.reserved().to_string(),
            "prior": totals.prior().to_string(),
            "total_spend": totals.committed().to_string(),
            "total_cap": caps.total().to_string(),
            "guide_spend": totals.by_bucket("guide").to_string(),
            "guide_cap": caps.guide().to_string(),
        },
        "calls": calls,
    })
}

fn row_json(attempt: &Attempt) -> Value {
    json!({
        "call_id": attempt.call_id,
        "trace_id": attempt.trace_id,
        "purpose": attempt.purpose,
        "bucket": attempt.bucket,
        "started_at": attempt.started_at,
        "finished_at": attempt.finished_at,
        "outcome": attempt.outcome,
        "attempt": attempt.attempt,
        "retry": attempt.retry,
        "uncertain": attempt.uncertain_since.is_some(),
        "usage": attempt.usage.map(|usage| json!({
            "input": usage.input_tokens,
            "cached": usage.cached_input_tokens,
            "output": usage.output_tokens,
        })),
        "cost": attempt.cost.map(|cost| cost.to_string()),
    })
}

/// The sanitized export: real usage and trace linkage only.
pub fn export(ledger: &Ledger) -> String {
    ledger.export_jsonl().unwrap_or_default()
}

/// A deterministic local transport for tests and fake mode. It never opens a socket and its
/// scripted output is labeled synthetic wherever it is shown.
#[derive(Clone, Default)]
pub struct FakeTransport {
    inner: std::sync::Arc<FakeInner>,
}

#[derive(Default)]
struct FakeInner {
    replies: Mutex<Vec<FakeReply>>,
    sent: Mutex<Vec<String>>,
    calls: AtomicU64,
}

#[derive(Clone, Debug)]
enum FakeReply {
    Text(String),
    Timeout,
}

impl FakeTransport {
    /// Replies with one structured JSON text per request, in order, then times out.
    pub fn scripted(outputs: impl IntoIterator<Item = Value>) -> Self {
        let transport = Self::default();
        transport.inner.replies.lock().unwrap().extend(
            outputs
                .into_iter()
                .map(|value| FakeReply::Text(value.to_string())),
        );
        transport
    }

    /// Every request times out.
    pub fn timed_out() -> Self {
        let transport = Self::default();
        transport
            .inner
            .replies
            .lock()
            .unwrap()
            .push(FakeReply::Timeout);
        transport
    }

    /// The request bodies the client sent, so a caller can show the exact request shape.
    pub fn sent(&self) -> Vec<String> {
        self.inner.sent.lock().unwrap().clone()
    }

    pub fn calls(&self) -> u64 {
        self.inner.calls.load(Ordering::SeqCst)
    }
}

impl Transport for FakeTransport {
    fn send(&self, _url: &str, _key: &str, body: &str) -> Result<Value, TransportError> {
        self.inner.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.sent.lock().unwrap().push(body.to_owned());
        let mut replies = self.inner.replies.lock().unwrap();
        let reply = if replies.is_empty() {
            FakeReply::Timeout
        } else {
            replies.remove(0)
        };
        match reply {
            FakeReply::Timeout => Err(TransportError::Timeout),
            FakeReply::Text(text) => Ok(json!({
                "id": "resp_fake",
                "status": "completed",
                "output": [{ "type": "message", "role": "assistant",
                    "content": [{ "type": "output_text", "text": text }] }],
                "usage": { "input_tokens": 100, "output_tokens": 20, "total_tokens": 120,
                    "input_tokens_details": { "cached_tokens": 0 } },
            })),
        }
    }
}
