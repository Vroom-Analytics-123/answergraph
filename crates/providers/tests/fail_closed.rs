//! Fail-closed regressions from the core review: spend, ledger and live gates must refuse,
//! not guess, whenever a durable fact is missing.
use answergraph_providers::ember_client::{
    Approval, EmberClient, Outcome, Request, Transport, TransportError,
};
use answergraph_providers::ember_cost::Pricing;
use answergraph_providers::spend_guard::{Caps, Claim, Ledger, Usage};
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
        approval: Approval::Scripted,
    }
}

/// The reviewed blocker (from the reviewer's probe): the tier must round once, after the exact
/// sum is multiplied, not round the standard total and then multiply it.
#[test]
fn the_long_context_tier_rounds_once_after_the_exact_sum_is_multiplied() {
    // (200,001 x $0.10 + 1 x $0.50) / 1M x 3 = 60,001.8 microdollars -> 60,002, not 60,003.
    assert_eq!(pricing().cost(200_001, 0, 1).to_string(), "0.060002");
    // 0.9 + 0.796 + 0.5 = 2.196 microdollars carries the 2, not 1.
    assert_eq!(pricing().cost(208, 199, 1).to_string(), "0.000002");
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
    let client = EmberClient::new(transport.clone(), ledger, pricing(), "fake-key");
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

/// A result whose replay record cannot be stored is still a real, traced, settled answer; it is
/// reported as not replayable rather than as a persistence failure or a silent success.
#[test]
fn an_unstorable_replay_record_is_reported_and_the_attempt_stays_traced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Ledger::open(&path).unwrap();
    // A database that accepts claims and attempts but cannot finish the dedupe update.
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TRIGGER block_remember BEFORE UPDATE ON dedupe BEGIN SELECT RAISE(FAIL, 'dedupe blocked'); END;")
        .unwrap();
    let transport = Script::answering(response());
    let client = EmberClient::new(transport.clone(), ledger, pricing(), "fake-key");
    let outcome = client.send(&request());
    assert!(
        outcome.ok,
        "the answer is real and handed back: {outcome:?}"
    );
    assert!(
        outcome.cache_write_failed,
        "the caller is told the result is not replayable"
    );
    assert!(outcome.trace_id.is_some());
    let rows = Ledger::open(&path).unwrap().rows().unwrap();
    assert_eq!(
        rows.iter().filter(|row| row.outcome == "ok").count(),
        1,
        "the attempt is traced"
    );
    // The next identical call is not sent again: its result was real and the caller already had
    // it, so a second paid call is refused rather than made.
    let again = client.send(&request());
    assert!(!again.ok && !again.replayed, "{again:?}");
    assert_eq!(
        transport.calls(),
        1,
        "no second paid call for a result already delivered"
    );
}

/// The reviewed blocker: a trace row that could not be written let the request go out anyway.
#[test]
fn a_failed_trace_insert_never_reaches_transport() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Ledger::open(&path).unwrap();
    ledger.block_attempt_inserts_at(&path).unwrap();
    let transport = Script::answering(response());
    let client = EmberClient::new(transport.clone(), ledger, pricing(), "fake-key");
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
    let client = EmberClient::new(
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
    let client = EmberClient::new(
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
    let first = EmberClient::new(
        Script::answering(response()),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let one = first.send(&request());
    assert!(one.ok, "{one:?}");
    let mut second_request = request();
    second_request.call_key = "probe-call-2";
    let second = EmberClient::new(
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

/// Two identical concurrent calls send once. The second caller sees the call in flight (and is
/// told so); it never sends. Afterwards the winner's result is stored, so a later identical call
/// replays it without new spend.
#[test]
fn concurrent_identical_calls_send_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let transport = Arc::new(Script {
        calls: AtomicUsize::new(0),
        response: response(),
        delay: Some(200),
    });
    let client = Arc::new(EmberClient::new(
        transport.clone(),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    ));
    // A call key no earlier case used: `request()`'s own key belongs to the lost-record case.
    let racing = request();
    let mut racing = Request {
        call_key: "concurrent-call",
        ..racing
    };
    racing.approval = Approval::Scripted;
    let outcomes: Vec<Outcome> = std::thread::scope(|scope| {
        let left = scope.spawn(|| client.send(&racing));
        // Let the first caller reach its send, so the second one meets a call truly in flight.
        std::thread::sleep(std::time::Duration::from_millis(50));
        let right = scope.spawn(|| client.send(&racing));
        vec![left.join().unwrap(), right.join().unwrap()]
    });
    assert_eq!(
        transport.calls(),
        1,
        "one send for two identical calls: {outcomes:?}"
    );
    assert_eq!(
        outcomes.iter().filter(|outcome| outcome.ok).count(),
        1,
        "exactly one caller owns the answer"
    );
    for other in outcomes.iter().filter(|outcome| !outcome.ok) {
        assert_eq!(other.error.as_deref(), Some("in_flight"), "{other:?}");
        assert!(
            other.refused && other.network_attempts == 0,
            "the other caller sent nothing"
        );
    }
    let ledger = Ledger::open(&path).unwrap();
    assert_eq!(ledger.network_requests(), 1);
    // The winner's result is stored, so a later identical call replays it without new spend.
    let replayed = client.send(&racing);
    assert!(replayed.replayed && replayed.ok, "{replayed:?}");
    assert_eq!(transport.calls(), 1);
    assert_eq!(Ledger::open(&path).unwrap().network_requests(), 1);
}

/// A timeout is retried once, with its own reservation and its own trace row; two timeouts end
/// the call with its own reservation kept, and no third attempt is made.
#[test]
fn a_timeout_costs_a_second_reservation_and_never_a_third_attempt() {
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
    let client = EmberClient::new(
        transport.clone(),
        Ledger::open(&path).unwrap(),
        pricing(),
        "fake-key",
    );
    let recovered = client.send(&request());
    assert!(recovered.ok, "{recovered:?}");
    assert_eq!(recovered.network_attempts, 2);
    assert!(recovered.retried && recovered.network_free_retries == 1);
    let rows = Ledger::open(&path).unwrap().rows().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        rows.iter().filter(|row| row.outcome == "timeout").count(),
        1
    );
    assert_eq!(
        rows.iter().filter(|row| row.retry).count(),
        1,
        "the second row is the retry"
    );
    assert_eq!(Ledger::open(&path).unwrap().network_requests(), 2);

    // Two timeouts exhaust the single retry; the call is reported with its reservation kept.
    let mut second = request();
    second.call_key = "dead-call";
    let dead = EmberClient::new(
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
    let rows = Ledger::open(&path).unwrap().rows().unwrap();
    assert_eq!(rows.len(), 4, "two attempts of each call, each traced");
    // Both of the dead call's attempts timed out, so both keep their worst case; the recovered
    // call's first timeout is still uncertain even though its retry succeeded.
    assert_eq!(
        rows.iter()
            .filter(|row| row.uncertain_since.is_some())
            .count(),
        3,
        "every timeout keeps its reservation"
    );
}

/// The reviewed blocker: ownership was inferred from the absence of a reservation, so a second
/// claim in the window between claim and reserve (or reserve and begin, or finish and remember)
/// won the same call and could send it again.
#[test]
fn a_claim_is_owned_durably_from_the_moment_it_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Ledger::open(&path).unwrap();
    let first = ledger.claim("same").unwrap();
    let Claim::Started { call_id } = first else {
        panic!("the first claim wins the call: {first:?}");
    };
    // No reservation exists yet: the call is still owned, and a second claim must not start it.
    assert_eq!(
        ledger.claim("same").unwrap(),
        Claim::InFlight(call_id.clone())
    );

    // A reservation alone does not end the call either; only a durable result or a terminal
    // refusal does.
    let caps = Caps::published();
    let reservation = ledger
        .reserve_for_call(&call_id, "evaluation", "spike", 10, 16, &pricing(), &caps)
        .unwrap();
    assert_eq!(
        ledger.claim("same").unwrap(),
        Claim::InFlight(call_id.clone())
    );
    let trace_id = ledger.begin(&reservation, "evaluation").unwrap();
    assert_eq!(
        ledger.claim("same").unwrap(),
        Claim::InFlight(call_id.clone())
    );
    ledger
        .finish(
            &trace_id,
            "ok",
            Some(Usage {
                input_tokens: 1,
                cached_input_tokens: 0,
                output_tokens: 1,
            }),
            &pricing(),
        )
        .unwrap();
    // Finished, but its result is not stored yet: still the same owner, never a second start.
    assert_eq!(
        ledger.claim("same").unwrap(),
        Claim::InFlight(call_id.clone())
    );
    ledger
        .remember(&call_id, "same", &trace_id, "{\"ok\":true}")
        .unwrap();
    assert!(matches!(
        ledger.claim("same").unwrap(),
        Claim::Finished { .. }
    ));
}

/// A refusal is traced but is never a cached answer. Releasing the failed claim lets the
/// identical request start again instead of replaying the refusal forever.
#[test]
fn a_refusal_is_not_a_cached_answer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Ledger::open(&path).unwrap();
    let Claim::Started { call_id } = ledger.claim("refused-call").unwrap() else {
        panic!("the first claim wins the call");
    };
    ledger.refused(&call_id, "evaluation", "spike").unwrap();
    let Claim::Finished { result, state, .. } = ledger.claim("refused-call").unwrap() else {
        panic!("the refused call is terminal");
    };
    assert_eq!(result, None, "a refusal has no reusable result");
    assert_eq!(state, "refused");
    ledger.release(&call_id).unwrap();
    assert!(
        matches!(ledger.claim("refused-call").unwrap(), Claim::Started { .. }),
        "the same request can be tried again"
    );
}

/// `additionalProperties` with a subschema constrains every undeclared key; it is never ignored.
#[test]
fn a_schema_valued_additional_properties_constrains_undeclared_keys() {
    let schema = r#"{"type":"object","properties":{"name":{"type":"string"}},"additionalProperties":{"type":"string"}}"#;
    let valid = json!({"name": "camera", "note": "weather sealed"});
    let invalid = json!({"name": "camera", "count": true});
    for (index, (label, output, ok)) in [
        ("string extras", valid, true),
        ("boolean extra", invalid, false),
    ]
    .iter()
    .enumerate()
    {
        let transport = Script::answering(json!({
            "output": [{"type": "message", "content": [{"type": "output_text", "text": output.to_string()}]}],
            "usage": {"input_tokens": 10, "output_tokens": 2, "input_tokens_details": {"cached_tokens": 0}}
        }));
        let dir = tempfile::tempdir().unwrap();
        let client = EmberClient::new(
            transport,
            Ledger::open(dir.path().join("trace.db")).unwrap(),
            pricing(),
            "fake-key",
        );
        let mut request = request();
        request.schema = serde_json::from_str(schema).unwrap();
        request.call_key = ["additional-valid", "additional-invalid"][index];
        let outcome = client.send(&request);
        assert_eq!(outcome.ok, *ok, "{label}: {outcome:?}");
        if !ok {
            // The refusal is the extra key's own type, not a missing field or a bad value.
            assert_eq!(
                outcome.error.as_deref(),
                Some("malformed_output"),
                "{label}: {outcome:?}"
            );
        }
    }
}

/// Schema constructs this client does not implement must fail closed, and `$ref` siblings and a
/// schema that states both anyOf and oneOf must be honored rather than partly ignored.
#[test]
fn unimplemented_and_partial_schema_constraints_fail_closed() {
    // Each case gets its own ledger: four malformed answers would open the breaker for the rest.
    let schemas = [
        r#"{"type":"object","not":{"type":"object"}}"#,
        r#"{"type":"object","if":{"properties":{"ok":{"const":true}}},"then":{"required":["missing"]}}"#,
        r#"{"type":"object","patternProperties":{"^ok$":{"type":"boolean"}}}"#,
        r#"{"type":"object","dependentRequired":{"ok":["other"]}}"#,
        r#"{"type":"object","unevaluatedProperties":false}"#,
        r##"{"type":"object","properties":{"ok":{"$ref":"#/$defs/True","const":false}},"$defs":{"True":{"const":true}}}"##,
        r#"{"type":"object","anyOf":[{"required":["ok"]},{"required":["other"]}],"oneOf":[{"required":["ok"]},{"required":["ok"]}]}"#,
    ];
    for (index, schema) in schemas.iter().enumerate() {
        let transport = Script::answering(json!({
            "output": [{"type": "message", "content": [{"type": "output_text", "text": "{\"ok\":true}"}]}],
            "usage": {"input_tokens": 10, "output_tokens": 2, "input_tokens_details": {"cached_tokens": 0}}
        }));
        let dir = tempfile::tempdir().unwrap();
        let client = EmberClient::new(
            transport,
            Ledger::open(dir.path().join("trace.db")).unwrap(),
            pricing(),
            "fake-key",
        );
        let mut request = request();
        request.schema = serde_json::from_str(schema).unwrap();
        request.call_key = Box::leak(format!("schema-{index}").into_boxed_str());
        let outcome = client.send(&request);
        assert_eq!(
            outcome.error.as_deref(),
            Some("malformed_output"),
            "{schema}: {outcome:?}"
        );
    }
}

/// A hosted client must tighten against its own published caps, not the `$10` default. With
/// $9.999999 of reconciled prior spend, the same request is refused by default and accepted
/// under the explicit `$25` allowance.
#[test]
fn a_hosted_client_uses_its_published_caps_instead_of_the_default_ten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Ledger::open(&path).unwrap();
    ledger
        .prior_spend("9.999999", "SYNTHETIC prior spend")
        .unwrap();
    let transport = Script::answering(response());
    let hosted = Caps::hosted("25.00", "25.00").expect("hosted caps parse");
    let client =
        EmberClient::new(transport.clone(), ledger, pricing(), "fake-key").with_published(hosted);
    let mut raised = request();
    raised.cap = "25.00";
    let outcome = client.send(&raised);
    assert!(outcome.ok, "the hosted allowance admits it: {outcome:?}");
    assert_eq!(transport.calls(), 1);
}
