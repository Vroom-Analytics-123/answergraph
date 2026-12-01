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

/// A hosted process may publish up to $25, but the default stays $10/$7 and nothing can widen
/// past the absolute maximum.
#[test]
fn hosted_caps_reach_the_full_advertised_total_and_never_exceed_it() {
    let hosted = Caps::hosted("25.00", "25.00").expect("the hosted maximum parses");
    assert_eq!(hosted.total().to_string(), "25.000000");
    assert_eq!(hosted.guide().to_string(), "25.000000");
    assert!(
        Caps::hosted("25.000001", "25.00").is_none(),
        "above the max"
    );
    assert!(
        Caps::hosted("25.00", "25.000001").is_none(),
        "guide above the max"
    );
    assert!(
        Caps::hosted("20.00", "25.00").is_none(),
        "a guide envelope above the total would make the advertised total unreachable"
    );

    // The default request cap still clamps to $10 and the $7 guide envelope.
    let tightened = Caps::tighten("100.00", "100.00").unwrap();
    assert_eq!(tightened.total().to_string(), "10.000000");
    assert_eq!(tightened.guide().to_string(), "7.000000");
    // A hosted process tightens against its own published caps instead.
    let hosted_tightened = Caps::tighten_within(&hosted, "100.00", "100.00").unwrap();
    assert_eq!(hosted_tightened.total().to_string(), "25.000000");
    assert_eq!(hosted_tightened.guide().to_string(), "25.000000");
}

/// The advertised hosted total must be reachable in the bucket the app actually uses. A guide
/// reservation above the old $7 envelope fits under the hosted $25 and is refused under $10/$7.
#[test]
fn the_guide_bucket_can_use_the_hosted_total_instead_of_the_old_seven_dollar_sublimit() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path().join("trace.db")).unwrap();
    // 16M output tokens at $0.50/M = $8.00, above $7 and below $25.
    assert!(matches!(
        ledger.reserve("planning", "guide", 0, 16_000_000, &pricing(), &caps()),
        Err(Refusal::Cap { .. })
    ));
    let hosted = Caps::hosted("25.00", "25.00").unwrap();
    let reservation = ledger
        .reserve("planning", "guide", 0, 16_000_000, &pricing(), &hosted)
        .expect("the hosted total is reachable in the guide bucket");
    assert_eq!(reservation.worst_case.to_string(), "8.000000");
}

/// Concurrent reservations under the hosted $25 serialise on the ledger, and a restart keeps
/// both the settled reservations and the reduced remaining budget.
#[test]
fn hosted_reservations_serialise_concurrently_and_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.db");
    let ledger = Arc::new(Ledger::open(&path).unwrap());
    let hosted = Caps::hosted("25.00", "25.00").unwrap();
    // Each worst case is 8M output tokens at $0.50/M = $4.00; six fit under $25, two do not.
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let ledger = Arc::clone(&ledger);
            let caps = hosted.clone();
            std::thread::spawn(move || {
                ledger.reserve("planning", "guide", 0, 8_000_000, &pricing(), &caps)
            })
        })
        .collect();
    let outcomes: Vec<_> = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(
        outcomes.iter().filter(|outcome| outcome.is_ok()).count(),
        6,
        "the hosted total admits exactly six concurrent $4 worst cases"
    );
    assert_eq!(ledger.totals().reserved().to_string(), "24.000000");

    let reopened = Ledger::open(&path).unwrap();
    assert_eq!(
        reopened.totals().reserved().to_string(),
        "24.000000",
        "a restart keeps outstanding reservations"
    );
    assert!(
        matches!(
            reopened.reserve("planning", "guide", 0, 4_000_000, &pricing(), &hosted),
            Err(Refusal::Cap { .. })
        ),
        "only $1 remains, so a $2 worst case is refused after the restart"
    );
    assert_eq!(
        reopened.totals().reserved().to_string(),
        "24.000000",
        "a refusal reserves nothing"
    );
}
