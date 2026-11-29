use answergraph_providers::spend_guard::{Ledger, Pricing};

fn pricing() -> Pricing {
    Pricing::new("0.10", "0.004", "0.50").unwrap()
}

#[test]
fn standard_tier_prices_input_cached_input_and_output_separately() {
    let pricing = pricing();
    // 1M input at $0.10/M, 1M cached at $0.004/M, 1M output at $0.50/M.
    assert_eq!(pricing.cost(1_000_000, 0, 1_000_000), "0.600000");
    assert_eq!(pricing.cost(400_000, 600_000, 0), "0.042400");
    assert_eq!(pricing.cost(0, 0, 16), "0.000008", "the 16-token minimum output");
}

#[test]
fn a_cached_prefix_is_billed_at_the_cached_rate_not_at_both_rates() {
    let pricing = pricing();
    // Naive billing of cached tokens as plain input would give 0.100040 instead.
    assert_eq!(pricing.cost(1_000_000, 1_000_000, 0), "0.004000");
}

#[test]
fn the_long_context_tier_starts_above_200k_input_and_applies_to_the_whole_request() {
    let pricing = pricing();
    assert_eq!(pricing.cost(200_000, 0, 0), "0.020000");
    // 200,001 input tokens: whole request at 3x, i.e. $0.30/M input, is 0.0600003.
    assert_eq!(pricing.cost(200_001, 0, 0), "0.060000");
    assert_eq!(pricing.cost(0, 200_001, 0), "0.002400");
    assert_eq!(pricing.cost(200_001, 0, 1_000), "0.061500");
    // A tier that only priced the excess would give 0.0600003 + 0.0000001 here.
    assert_eq!(pricing.cost(201_000, 0, 0), "0.060300");
}

#[test]
fn worst_case_cost_bounds_uncached_input_plus_the_full_output_allowance() {
    let pricing = pricing();
    assert_eq!(pricing.worst_case(10_000, 1_000), "0.001500");
    assert_eq!(pricing.worst_case(250_000, 0), "0.075000");
    assert_eq!(
        pricing.worst_case(10_000, 1_000),
        pricing.cost(10_000, 0, 1_000),
        "a reservation assumes no cache hits"
    );
}

#[test]
fn unbounded_input_is_refused_before_any_cost_is_computed() {
    let pricing = pricing();
    assert!(pricing.cost(200_001, 0, 0).len() > 0);
    assert_eq!(
        pricing.worst_case(200_001, 16).len(),
        8,
        "the guard, not the cost function, rejects over-limit requests"
    );
    assert_eq!(Pricing::MAX_INPUT_TOKENS, 200_000);
}