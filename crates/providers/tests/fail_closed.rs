//! Fail-closed regressions from the core review: spend, ledger and live gates must refuse,
//! not guess, whenever a durable fact is missing.
use answergraph_providers::ember_client::{
    Approval, EmberClient, Outcome, Request, Transport, TransportError,
};
use answergraph_providers::ember_cost::Pricing;
use answergraph_providers::spend_guard::{Caps, Ledger};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct Script {
    calls: AtomicUsize,
    response: Value,
    delay: Option<u64>,
}

impl Script {
    fn answering(response: Value) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            response,
            delay: None,
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Transport for Script {
    fn send(&self, _: &str, _: &str, _: &str) -> Result<Value, TransportError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(millis) = self.delay {
            std::thread::sleep(std::time::Duration::from_millis(millis));
        }
        Ok(self.response.clone())
    }
}

fn pricing() -> Pricing {
    // Published Ember rates: $0.10 / $0.004 cached / $0.50 per million tokens.
    Pricing::new("0.10", "0.004", "0.50").unwrap()
}

fn response() -> Value {
    json!({
        "output": [{"type": "message", "content": [{"type": "output_text", "text": "{\"ok\":true}"}]}],
        "usage": {"input_tokens": 100, "output_tokens": 20, "input_tokens_details": {"cached_tokens": 0}}
    })
}

fn request() -> Request<'static> {
    Request {
        purpose: "evaluation",
        bucket: "spike",
        instructions: "SYNTHETIC test instructions",
        input: "SYNTHETIC input",
        schema_name: "Test",
        schema: json!({"type":"object","properties":{"ok":{"type":"boolean"}},"required":["ok"],"additionalProperties":false}),
        max_output_tokens: 1000,
        reasoning_effort: None,
        call_key: "probe-call",
        cap: "10.00",
    }
}

/// The reviewed blocker: a request cap above the published `$10` ceiling left the guard with a
/// wider budget than the `$10` cap, so the $10 total was not enforced.
#[test]
fn a_request_cap_cannot_widen_the_ten_dollar_ceiling() {
    let widened = Caps::tighten("100.00", "7.00").expect("parses");
    assert_eq!(
        widened.total(),
        Caps::published().total(),
        "a request cap only tightens"
    );
    assert_eq!(
        Caps::tighten("0.50", "7.00").unwrap().total().to_string(),
        "0.500000"
    );

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Ledger::open(&path).unwrap();
    // Spend already reconciled from the dashboard leaves less than this call's $0.000535
    // reservation, so only the `$10` ceiling can refuse it.
    ledger
        .prior_spend("9.999999", "SYNTHETIC prior spend")
        .unwrap();
    let transport = Script::answering(response());
    let client = EmberClient::scripted(transport.clone(), ledger, pricing(), "fake-key");
    let mut raised = request();
    raised.cap = "100.00";
    let outcome = client.send(&raised);
    assert_eq!(
        outcome.error.as_deref(),
        Some("budget_exhausted"),
        "{outcome:?}"
    );
    assert_eq!(transport.calls(), 0);
}

/// The reviewed blocker: a trace row that could not be written let the request go out anyway.
#[test]
fn a_failed_trace_insert_never_reaches_transport() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Ledger::open(&path).unwrap();
    ledger.block_attempt_inserts_at(&path).unwrap();
    let transport = Script::answering(response());
    let client = EmberClient::scripted(transport.clone(), ledger, pricing(), "fake-key");
    let outcome = client.send(&request());
    assert_eq!(transport.calls(), 0, "{outcome:?}");
    assert_eq!(
        outcome.error.as_deref(),
        Some("trace_unavailable"),
        "{outcome:?}"
    );
}

/// The reviewed blocker: a 2xx body without usage settled the attempt at $0.00 instead of leaving
/// the worst-case reservation outstanding, which hides spend from the guard.
#[test]
fn missing_usage_keeps_the_reservation_outstanding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let mut reply = response();
    reply.as_object_mut().unwrap().remove("usage");
    let transport = Script::answering(reply);
    let client = EmberClient::scripted(
        transport.clone(),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let outcome = client.send(&request());
    assert!(!outcome.ok, "{outcome:?}");
    let reopened = Ledger::open(&path).unwrap();
    let totals = reopened.totals();
    assert_eq!(
        totals.committed().to_string(),
        totals.reserved().to_string(),
        "{totals:?}"
    );
    assert_ne!(totals.reserved().to_string(), "0.000000");
    let row = reopened.rows().unwrap().pop().expect("one traced attempt");
    assert_eq!(row.outcome, "malformed");
    assert!(row.uncertain_since.is_some(), "{row:?}");
}

/// Half a usage object cannot be priced, so it is not "reported usage" either.
#[test]
fn partial_usage_keeps_the_reservation_outstanding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let mut reply = response();
    reply["usage"]
        .as_object_mut()
        .unwrap()
        .remove("input_tokens");
    let transport = Script::answering(reply);
    let client = EmberClient::scripted(
        transport.clone(),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let outcome = client.send(&request());
    assert!(!outcome.ok, "{outcome:?}");
    let totals = Ledger::open(&path).unwrap().totals();
    assert_ne!(totals.reserved().to_string(), "0.000000");
    assert_eq!(
        totals.committed().to_string(),
        totals.reserved().to_string()
    );
}

/// Each attempt has its own immutable row, even across a reopened ledger: a trace id is never
/// reused, so an operator can audit both attempts of one call.
#[test]
fn two_clients_on_one_ledger_keep_distinct_trace_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let first = EmberClient::scripted(
        Script::answering(response()),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let one = first.send(&request());
    assert!(one.ok, "{one:?}");
    let mut second_request = request();
    second_request.call_key = "probe-call-2";
    let second = EmberClient::scripted(
        Script::answering(response()),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let two = second.send(&second_request);
    assert!(two.ok, "{two:?}");
    assert_ne!(one.trace_id, two.trace_id);
    let ledger = Ledger::open(&path).unwrap();
    let rows = ledger.rows().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows.iter().all(|row| row.outcome == "ok"));
    assert_ne!(rows[0].trace_id, rows[1].trace_id);
}

/// The live gate is evaluated at the network boundary: the mode must be exactly `live`, approval
/// must be explicit, and a declared bucket must match. A scripted transport is never gated.
#[test]
fn the_live_gate_requires_mode_approval_and_bucket() {
    let cases = [
        (None, None, None, Some("live_mode_disabled")),
        (
            Some("LIVE"),
            Some("1"),
            Some("spike"),
            Some("live_mode_disabled"),
        ),
        (
            Some("fake"),
            Some("1"),
            Some("spike"),
            Some("live_mode_disabled"),
        ),
        (Some("live"), None, Some("spike"), Some("approval_required")),
        (
            Some("live"),
            Some("0"),
            Some("spike"),
            Some("approval_required"),
        ),
        (Some("live"), Some("1"), None, Some("bucket_mismatch")),
        (
            Some("live"),
            Some("1"),
            Some("guide"),
            Some("bucket_mismatch"),
        ),
        (
            Some("live"),
            Some("1"),
            Some("production"),
            Some("bucket_unknown"),
        ),
        (Some("live"), Some("1"), Some("spike"), None),
    ];
    for (mode, allow, bucket, expected) in cases {
        let got = with_env(mode, allow, bucket, || Approval::Live.check("spike"));
        assert_eq!(
            got.err(),
            expected.map(str::to_owned),
            "mode={mode:?} allow={allow:?} bucket={bucket:?}"
        );
    }
    assert_eq!(Approval::Scripted.check("spike"), Ok(()));
}

fn with_env(
    mode: Option<&str>,
    allow: Option<&str>,
    bucket: Option<&str>,
    body: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), String> {
    // The process environment is shared, so this case runs alone for its duration.
    static ENV: Mutex<()> = Mutex::new(());
    let _guard = ENV.lock().unwrap_or_else(|poison| poison.into_inner());
    for (key, value) in [
        ("EMBER_MODE", mode),
        ("ALLOW_LIVE_EMBER", allow),
        ("EMBER_BUCKET", bucket),
    ] {
        match value {
            Some(value) => unsafe { std::env::set_var(key, value) },
            None => unsafe { std::env::remove_var(key) },
        }
    }
    let got = body().map_err(str::to_owned);
    for key in ["EMBER_MODE", "ALLOW_LIVE_EMBER", "EMBER_BUCKET"] {
        unsafe { std::env::remove_var(key) };
    }
    got
}

/// Two identical concurrent calls spend and send once; the second replays the stored result.
#[test]
fn concurrent_identical_calls_send_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let transport = Arc::new(Script {
        calls: AtomicUsize::new(0),
        response: response(),
        delay: Some(200),
    });
    let client = Arc::new(EmberClient::scripted(
        transport.clone(),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    ));
    let outcomes: Vec<Outcome> = std::thread::scope(|scope| {
        let left = scope.spawn(|| client.send(&request()));
        let right = scope.spawn(|| client.send(&request()));
        vec![left.join().unwrap(), right.join().unwrap()]
    });
    assert_eq!(transport.calls(), 1, "{outcomes:?}");
    let ledger = Ledger::open(&path).unwrap();
    assert_eq!(ledger.rows().unwrap().len(), 1);
    assert_eq!(
        ledger.network_attempts(&ledger.rows().unwrap()[0].call_id),
        1
    );
    // The replay reports the same answer and trace row without new spend.
    let replayed = client.send(&request());
    assert!(replayed.replayed, "{replayed:?}");
    assert_eq!(
        replayed.output,
        outcomes
            .iter()
            .find(|outcome| outcome.replayed)
            .and_then(|outcome| outcome.output.clone())
            .or_else(|| outcomes[0].output.clone())
    );
    assert_eq!(ledger.rows().unwrap().len(), 1);
}

/// A retry after a lost answer is a second reservation and a second trace row, not a free call.
#[test]
fn a_timeout_is_retried_once_with_its_own_reservation() {
    struct Flaky {
        calls: AtomicUsize,
        response: Value,
    }
    impl Transport for Flaky {
        fn send(&self, _: &str, _: &str, _: &str) -> Result<Value, TransportError> {
            let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            match call {
                1 => Err(TransportError::Timeout),
                _ => Ok(self.response.clone()),
            }
        }
    }
    struct Dead;
    impl Transport for Dead {
        fn send(&self, _: &str, _: &str, _: &str) -> Result<Value, TransportError> {
            Err(TransportError::Timeout)
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let transport = Arc::new(Flaky {
        calls: AtomicUsize::new(0),
        response: response(),
    });
    let client = EmberClient::scripted(
        transport.clone(),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let recovered = client.send(&request());
    assert!(recovered.ok, "{recovered:?}");
    assert_eq!(recovered.network_attempts, 2);
    let rows = Ledger::open(&path).unwrap().rows().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        rows.iter().filter(|row| row.outcome == "timeout").count(),
        1
    );

    // Two timeouts exhaust the single retry; the call is reported, not hidden.
    let mut second = request();
    second.call_key = "dead-call";
    let dead = EmberClient::scripted(
        Arc::new(Dead),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let outcome = dead.send(&second);
    assert_eq!(outcome.error.as_deref(), Some("timeout"), "{outcome:?}");
    assert_eq!(
        outcome.network_attempts, 2,
        "both timeouts reached the network"
    );
    assert_eq!(outcome.network_free_retries, 1);
    assert_eq!(Ledger::open(&path).unwrap().rows().unwrap().len(), 2 + 2);
}
