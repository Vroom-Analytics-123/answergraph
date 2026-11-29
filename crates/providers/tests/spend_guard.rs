use answergraph_providers::spend_guard::{Cap, Ledger, Pricing, Refusal};
use std::sync::Arc;

/// Per-1M-token Standard pricing, from the Meta Model API pricing page. Prices are strings
/// because they are exact dollar amounts, not binary floats.
pub fn pricing() -> Pricing {
    Pricing::new("0.10", "0.004", "0.50").expect("published Standard prices parse")
}

#[test]
fn every_bucket_and_cap_reports_spent_reserved_and_remaining() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path().join("trace.db")).unwrap();
    assert_eq!(
        ledger.totals().all(),
        Cap::zero(),
        "a fresh ledger has nothing settled or reserved"
    );

    let stamp = ledger
        .reserve(
            "extraction",
            "spike",
            100_000,
            1_000,
            &pricing(),
            "1.00",
        )
        .unwrap();
    // Worst case: 0.1M uncached input at $0.10/M plus 1K output at $0.50/M.
    assert_eq!(stamp.worst_case, "0.010500");
    assert_eq!(stamp.input_bound, 100_000);
    assert_eq!(stamp.max_output_tokens, 1_000);
    assert!(!stamp.share.is_empty(), "a reservation carries its share");

    let totals = ledger.totals();
    assert_eq!(totals.all().reserved, "0.010500");
    assert_eq!(totals.all().spent, "0.000000");
    assert_eq!(totals.all().remaining("10.00").unwrap(), "9.989500");

    ledger
        .settle(
            &stamp,
            answergraph_providers::spend_guard::Usage {
                input_tokens: 90_000,
                cached_input_tokens: 0,
                output_tokens: 200,
            },
            &pricing(),
        )
        .unwrap();
    let totals = ledger.totals();
    assert_eq!(totals.all().spent, "0.009100", "90K input + 200 output");
    assert_eq!(totals.all().reserved, "0.000000");
    assert_eq!(totals.by_bucket("spike").spent, "0.009100");
    assert_eq!(totals.by_bucket("guide").spent, "0.000000");
}

#[test]
fn refusing_requests_left_the_ledger_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path().join("trace.db")).unwrap();

    // 50K output tokens alone cost $0.025... here the cap itself is the smallest offer.
    let small = ledger.reserve("extraction", "spike", 1_000, 16, &pricing(), "0.000001");
    assert!(matches!(small, Err(Refusal::Cap { .. })), "{small:?}");

    // Above the model's 200K-input limit is refused even with an enormous cap.
    let huge = ledger.reserve(
        "extraction",
        "guide",
        200_001,
        16,
        &pricing(),
        "9.99",
    );
    assert!(matches!(huge, Err(Refusal::ContextWindow { .. })), "{huge:?}");

    assert_eq!(ledger.totals().all(), Cap::zero());
}

#[test]
fn prior_spend_is_reported_separately_and_never_available_to_new_calls() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path().join("trace.db")).unwrap();
    let stamp = ledger
        .reserve("evaluation", "guide", 100_000, 1_000, &pricing(), "1.00")
        .unwrap();
    ledger
        .unknown_billing(&stamp, "0.010500")
        .unwrap();
    ledger
        .prior_spend("0.85", "dashboard reconciliation of pre-client spend")
        .unwrap();

    let totals = ledger.totals();
    assert_eq!(totals.prior.spent, "0.850000");
    assert_eq!(totals.reserved().unwrap(), "0.010500");
    // The prior-spend cost is kept out of the trace; it is a reconciled adjustment.
    assert!(
        ledger
            .export_jsonl()
            .unwrap()
            .lines()
            .all(|line| !line.contains("pre-client")),
        "record notes never leak into the export"
    );
}

#[test]
fn concurrent_operators_of_one_ledger_use_disjoint_shares_and_remaining_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Arc::new(Ledger::open(&path).unwrap());
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let ledger = Arc::clone(&ledger);
            std::thread::spawn(move || {
                ledger
                    .reserve("extraction", "guide", 10_000, 100, &pricing(), "0.020000")
                    .expect("a reserved share can always be attempted")
            })
        })
        .collect();
    let stamps: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    let mut shares: Vec<_> = stamps.iter().map(|s| s.share.clone()).collect();
    shares.sort();
    shares.dedup();
    assert_eq!(shares.len(), 8, "every attempt has its own share");
    // Each worst case is 0.01M*0.1 + 100*$0.50/M = $0.001050; 8 of them are $0.008400.
    assert_eq!(ledger.totals().reserved().unwrap(), "0.008400");

    let worst_case = stamps[0].worst_case.clone();
    let outcomes: Vec<_> = (0..8)
        .map(|_| {
            let ledger = Arc::clone(&ledger);
            let worst_case = worst_case.clone();
            std::thread::spawn(move || {
                ledger.reserve("extraction", "guide", 10_000, 100, &pricing(), &worst_case)
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|w| w.join().unwrap())
        .collect();
    assert_eq!(
        outcomes.iter().filter(|o| o.is_ok()).count(),
        1,
        "only one of eight writers can take the last free share"
    );

    let reopened = Ledger::open(&path).unwrap();
    assert_eq!(reopened.totals().reserved().unwrap(), "0.009450");
}