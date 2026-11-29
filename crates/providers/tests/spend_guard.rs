use answergraph_providers::spend_guard::{Caps, Ledger, Refusal, Usage};
use std::sync::Arc;

fn pricing() -> answergraph_providers::ember_cost::Pricing {
    answergraph_providers::ember_cost::Pricing::new("0.10", "0.004", "0.50")
        .expect("published prices parse")
}

fn caps() -> Caps {
    Caps::published()
}

#[test]
fn every_bucket_and_cap_reports_spent_reserved_and_remaining() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Arc::new(Ledger::open(dir.path().join("trace.db")).unwrap());
    assert_eq!(
        ledger.totals().committed().to_string(),
        "0.000000",
        "fresh ledger"
    );
    assert_eq!(
        ledger.totals().remaining("10.00").unwrap().to_string(),
        "10.000000"
    );

    let reservation = ledger
        .reserve("extraction", "spike", 100_000, 1_000, &pricing(), &caps())
        .unwrap();
    // Worst case: 0.1M uncached input at $0.10/M + 1K output at $0.50/M.
    assert_eq!(reservation.worst_case.to_string(), "0.010500");
    assert_eq!(reservation.input_bound, 100_000);
    assert!(
        !reservation.share.is_empty(),
        "a reservation carries its share"
    );
    let totals = ledger.totals();
    assert_eq!(totals.reserved().to_string(), "0.010500");
    assert_eq!(totals.spent().to_string(), "0.000000");
    assert_eq!(totals.remaining("10.00").unwrap().to_string(), "9.989500");

    let trace = ledger.begin(&reservation, "extraction").unwrap();
    ledger
        .finish(
            &trace,
            "ok",
            Some(Usage {
                input_tokens: 90_000,
                cached_input_tokens: 0,
                output_tokens: 200,
            }),
            &pricing(),
        )
        .unwrap();
    let totals = ledger.totals();
    assert_eq!(
        totals.spent().to_string(),
        "0.009100",
        "90K input + 200 output"
    );
    assert_eq!(
        totals.reserved().to_string(),
        "0.000000",
        "settlement releases the share"
    );
    assert_eq!(totals.by_bucket("spike").to_string(), "0.009100");
    assert_eq!(totals.by_bucket("guide").to_string(), "0.000000");
    assert_eq!(totals.remaining("10.00").unwrap().to_string(), "9.990900");
}

#[test]
fn refusing_requests_left_the_ledger_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path().join("trace.db")).unwrap();
    let tiny = Caps::new("0.000001", "0.000001").unwrap();
    assert!(matches!(
        ledger.reserve("extraction", "spike", 1_000, 16, &pricing(), &tiny),
        Err(Refusal::Cap { .. })
    ));
    assert!(matches!(
        ledger.reserve("extraction", "guide", 200_001, 16, &pricing(), &caps()),
        Err(Refusal::ContextWindow {
            input_bound: 200_001,
            limit: 200_000
        })
    ));
    assert_eq!(ledger.totals().committed().to_string(), "0.000000");
    assert!(
        ledger.rows().unwrap().is_empty(),
        "a refusal is not a provider attempt"
    );
}

#[test]
fn prior_spend_is_reported_separately_and_never_available_to_new_calls() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path().join("trace.db")).unwrap();
    let reservation = ledger
        .reserve("evaluation", "guide", 100_000, 1_000, &pricing(), &caps())
        .unwrap();
    let trace = ledger.begin(&reservation, "evaluation").unwrap();
    ledger.finish(&trace, "timeout", None, &pricing()).unwrap();
    ledger
        .prior_spend("0.85", "dashboard reconciliation of pre-client spend")
        .unwrap();

    let totals = ledger.totals();
    assert_eq!(totals.prior().to_string(), "0.850000");
    assert_eq!(
        totals.reserved().to_string(),
        "0.010500",
        "a timeout keeps its worst case"
    );
    assert_eq!(totals.remaining("1.00").unwrap().to_string(), "0.139500");
    assert_eq!(
        totals.by_bucket("guide").to_string(),
        "0.000000",
        "prior spend has no bucket"
    );
    // A prior-spend note is an operational adjustment, never a provider attempt in the export.
    let export = ledger.export_jsonl().unwrap();
    assert_eq!(export.lines().count(), 1);
    assert!(!export.contains("pre-client"));
}

#[test]
fn concurrent_operators_of_one_ledger_use_disjoint_shares_and_remaining_budget() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Arc::new(Ledger::open(dir.path().join("trace.db")).unwrap());
    let attempt = |ledger: Arc<Ledger>, cap: &'static str| {
        std::thread::spawn(move || {
            ledger.reserve(
                "extraction",
                "guide",
                10_000,
                100,
                &pricing(),
                &Caps::new(cap, cap).unwrap(),
            )
        })
    };
    let reservations: Vec<_> = (0..8)
        .map(|_| attempt(Arc::clone(&ledger), "0.020000"))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|worker| {
            worker
                .join()
                .unwrap()
                .expect("each share fits under $0.020000")
        })
        .collect();
    let mut shares: Vec<_> = reservations.iter().map(|r| r.share.clone()).collect();
    shares.sort();
    shares.dedup();
    assert_eq!(
        shares.len(),
        8,
        "every concurrent attempt has its own share"
    );
    // Each worst case is 0.01M x $0.10/M + 100 x $0.50/M = $0.001050; eight are $0.008400.
    assert_eq!(ledger.totals().reserved().to_string(), "0.008400");

    // Eight writers race for a cap with room for only one more worst case.
    let outcomes: Vec<_> = (0..8)
        .map(|_| attempt(Arc::clone(&ledger), "0.009450"))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(
        outcomes.iter().filter(|outcome| outcome.is_ok()).count(),
        1,
        "one winner"
    );
    assert_eq!(ledger.totals().reserved().to_string(), "0.009450");

    let reopened = Ledger::open(dir.path().join("trace.db")).unwrap();
    assert_eq!(
        reopened.totals().reserved().to_string(),
        "0.009450",
        "durable across handles"
    );
}
