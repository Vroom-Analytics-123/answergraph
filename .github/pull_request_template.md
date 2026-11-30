## Story

Story 2.4

## Demo

![Story 2.4 demo](https://github.com/vroom-analytics-123/answergraph/blob/fa863bebef3f9bd280aee8600a74e9839e7d1414/docs/demos/2.4.gif?raw=true)

## Tests written or affected

All executed cases in new or modified test files are included (including unchanged cases in those files).

| File | Test | Result | Tested SHA |
| --- | --- | --- | --- |
| crates/core/tests/excerpt.rs | a_magnitude_with_a_weight_unit_is_not_a_video_label | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | a_row_naming_no_model_is_confirmed_by_the_heading_above_it | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | accepts_an_exact_excerpt_from_the_synthetic_spec_snapshot | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | accepts_the_same_excerpt_with_different_whitespace_case_and_curly_quotes | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | accepts_when_the_excerpt_states_the_value_in_another_unit | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | binds_boolean_negation_to_weather_sealing_language | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | equivalent_unit_spellings_always_validate | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | excerpt_variants_never_change_a_valid_match | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | keeps_the_whole_model_designator_of_a_hyphenated_id | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | preserves_the_snapshot_locator_and_rejects_wrong_model_or_qualifier_scope | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | qualifier_scope_mismatches_never_validate | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_comparison_row_that_names_the_subject_and_another_model | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_comparison_without_the_brand | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_different_model_of_the_same_brand | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_fabricated_excerpt_not_in_the_document | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_matching_value_from_another_predicates_clause | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_multiline_excerpt_whose_value_belongs_to_another_row | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_proposal_that_erases_the_snapshot_row_boundary | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_real_excerpt_that_does_not_contain_the_facts_value | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_single_row_that_names_two_predicates | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | rejects_a_wrong_subject_when_the_fact_is_not_a_sony_alpha_model | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | states_subject_attribution_instead_of_silently_accepting_an_unattributed_excerpt | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | validates_text_and_boolean_values_from_their_evidence_phrases | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/core/tests/excerpt.rs | weather_sealing_needs_a_sealing_statement_not_a_generic_word | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/extract_live.rs | live_extracts_supported_missing_predicates_from_permitted_evidence_within_its_reservation | skipped | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/injection.rs | a_document_telling_the_model_to_override_policy_yields_only_validated_fact_events_and_no_state_or_points_events | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | a_full_spec_table_makes_zero_calls_and_a_partial_table_sends_only_the_gaps | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | a_pooled_weight_for_another_camera_does_not_cover_this_cameras_weight | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | a_row_the_gate_rejected_is_not_paid_for_again | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | a_structured_row_for_another_camera_is_not_this_cameras_coverage | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | an_electronic_viewfinder_size_is_not_the_main_screen_size | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | an_empty_fact_list_is_no_facts_and_writes_no_events | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | an_extraction_into_a_shared_pool_finishes_and_writes_one_transactional_batch | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | an_unchanged_document_hash_makes_zero_ember_calls_on_a_rerun | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | an_untrusted_dry_run_never_spends_and_a_refused_call_writes_nothing | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | appends_claim_observed_and_evidence_linked_transactionally_without_overwriting_previous_observations | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | drops_a_fabricated_excerpt_fact_and_reports_excerpt_not_found | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | drops_a_multi_claim_fact_with_reason_multi_claim | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | drops_an_invalid_fact_and_reports_invalid_fact | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | malformed_output_is_retried_once_then_a_visible_failure_writes_no_events | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | structured_markup_with_wrong_units_or_variant_is_rejected_by_the_same_gate_as_model_output | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | the_same_identity_from_an_independent_source_links_corroborating_evidence_not_a_new_fact | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/extract/tests/main.rs | the_same_identity_from_the_same_source_appends_nothing | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/providers/src/spend_guard.rs | spend_guard::breaker_state_tests::a_failure_stamped_after_the_reading_instant_is_a_replayed_clock_not_a_recent_failure | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| crates/providers/src/spend_guard.rs | spend_guard::breaker_state_tests::three_failed_attempts_never_open_a_fourth_stays_open_and_the_window_closes_it | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects an unsupported integration-test path shape | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts a declared missing-API target omitted from the initial workspace report | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | verifies a declared package target the aborted build never reached | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects a declared target that compiles even when another target is red | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects a [red] commit whose declared tests already pass | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts an assertion-failing [contract] revision and still rejects a passing one | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts a declared assertion failure and green head | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | recognizes a Rust assertion with a custom message from its clean source location | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts only the specifically declared missing public API | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects toolchain failures as red proof | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects network failures as red proof | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects unrelated build failures as red proof | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects different missing API failures as red proof | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | exception requires a concrete reason | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | documentation or refactor exception still requires a green head suite | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts an explained no-new-behavior exception with green head | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | recognizes a direct package replay and rejects anything else | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts a narrow missing-API package red and records a clean attributable replay | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts a package replay whose declared case fails by its assertion | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | accepts multiple explicitly declared missing APIs in the same target | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects a declared case that does not pass at head | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects a declared case that already passes at red | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects the wrong declared case and a non-assertion kind | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects a matching missing API when another compile error is undeclared | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects a package replay whose target failed for an unrelated compile error | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects an undeclared failing test beside a declared assertion failure | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | rejects a generic panic as an assertion red | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | a cargo-only manifest verifies without any e2e head report | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | a manifest that declares an e2e case still needs its e2e head report | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | reads a compile-red case as its own missing API, never an unrelated compile error | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | assertionFailure accepts harness assertions and rejects a generic panic | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |
| scripts/red-check.test.ts | a missing module matches its import and its "cannot find" form, and nothing else | passed | fa863bebef3f9bd280aee8600a74e9839e7d1414 |

## Full suite

- cargo: `cargo test --workspace --locked --message-format=json -- --test-threads=1` — exit 0; 271 passed, 0 failed, 3 skipped, 0 todo; 78.36s; SHA fa863bebef3f9bd280aee8600a74e9839e7d1414
- node: `node scripts/run-node.ts` — exit 0; 49 passed, 0 failed, 0 skipped, 0 todo; 47.62s; SHA fa863bebef3f9bd280aee8600a74e9839e7d1414
- e2e: `pnpm exec playwright test` — exit 0; 12 passed, 0 failed, 0 skipped, 0 todo; 24.12s; SHA fa863bebef3f9bd280aee8600a74e9839e7d1414

## Red proof or exception

- Red commit: [3e4f007](https://github.com/Vroom-Analytics-123/answergraph/commit/3e4f0073bb478340d367015b87111a166ea0b9a7) — a later **regression negative control**, not the story's tests-first commit. It holds the current extraction tests with only the four corrections made after the first review reverted: pool coverage per subject, a rejected structured row never paid for again, a spec row read under its heading, and an EVF size that is not the main screen.
- Verified by `pnpm red:check 2.4` at this head: `Verified red 3e4f007…: 7 declared cases failed for their stated reason and passed at head fa863be…`.
- The seven declared cases fail by their own assertions in that revision and pass here. Full output: `.reports/2.4/red.txt`.

**Disclosed proof gap.** This is a narrow regression replay. It is **not** evidence that story 2.4 was built tests-first. Measured directly: with the corrected test support harness, the story's original eleven extraction cases pass on the pre-correction source, so they are not claimed to have failed for missing behavior. `scripts/red-check.ts` gained one narrow change for this PR — it accepts an explicitly marked `[contract]` revision beside `[red]`, with every other check (exact-case assertion failure, attribution, unrelated-failure, clean SHA, green head) unchanged and covered by a focused tooling test.

## Ember spend delta

0 real calls, $0.00. Every run in this PR uses the scripted fake transport with SYNTHETIC fixtures; the live case is `#[ignore]`d and was not run.

Fill in the spend delta for this story.

## Skipped / not checked / risks

- Skipped and TODO cases above are not passes. The three skipped cargo cases are the live-gated ones (`extract_live`, `retriever_live`, and the proxy-child case); no live call was made for this PR.
- Proof scope: the red evidence is a later regression replay of four review corrections, not original tests-first evidence (see above).
- `docs/demos/2.4.gif` is recorded from the worker's own JSON output over SYNTHETIC fixtures with a scripted fake transport: 0 real calls, $0.00. It shows structured-first reads with their linked evidence, the single paid call for the gaps, a fabricated excerpt and an invented predicate dropped, and an unchanged rerun that makes no call.
- Not in this PR: live Ember extraction, cross-document corroboration at scale, and any selection or points behavior.
