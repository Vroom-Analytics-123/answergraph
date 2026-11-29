# Test strategy: TDD, demo GIFs and PR evidence

This is a planned delivery contract, not a claim that tests or GIF tooling already exist. Story 1.1 builds the tooling. Every completed story PR embeds an inspected demo GIF, enumerates all new/modified tests, and links the actual successful runs. GIFs illustrate behavior; test results are the machine-checkable evidence.

## 1. Red, green, refactor, demo

1. **Red:** write a public-contract test from the story's `tests` list, watch it fail for the missing behavior, and retain the output plus test identifier in a `test(<story>): ... [red]` commit. A narrowly identified missing public API is a legitimate Rust compile-red; toolchain, dependency, network and unrelated compile failures are not. Set up the runner first, and do not write production behavior just to manufacture an assertion-only red phase.
2. **Green:** implement the smallest complete behavior under Ponytail's rules. Run that test and the affected suite, then refactor without changing the contract. Use independent expected values and inputs that distinguish plausible wrong implementations.
3. **Evidence:** run `pnpm test` (Rust workspace plus Node tooling tests) and `pnpm e2e` on the exact candidate SHA. Include exit status, test names/results, totals, failures, skips, duration and CI links in the PR. Never report a skipped live test as passing.
4. **Demo:** `pnpm demo <story>` records and converts the representative scenario into `docs/demos/<story>.gif`. Inspect it before embedding. Record pointer/keyboard interactions for affected states; include reduced-motion/failure states where relevant.
5. **PR:** `pnpm pr:evidence <story>` produces the test table, red/green evidence, spend delta, limitations and GIF embed. It must list additions to existing test files as well as new files; changed filenames alone cannot identify test cases.

CI verifies declared red cases fail at the red SHA for the stated reason and pass at head. Commit labels alone do not prove TDD. The PR head's complete offline suite must pass. Infrastructure-only bootstrap, documentation-only work, live-validation-only steps and behavior-preserving refactors record a specific no-new-behavior exception rather than inventing a failing test. Behavioral tooling in story 1.1 still needs red/green evidence. Exceptions still report checks and embed the story's demo GIF. Live tests validate the provider contract but are not the red/green loop for deterministic logic.

Keep red artifacts tied to the tested SHA in CI artifacts. Do not commit credentials, source documents, raw traces or private test input. A PR cannot be called successful while required checks are missing or failing.

## 2. Test layers and commands

| Layer | Runner | Boundary | Network |
| --- | --- | --- | --- |
| Unit/contract | `cargo test --workspace` | Rust core, parsers, policy, ranking, projections, points | none |
| Properties | `proptest` within cargo tests | equivalent-unit round trips, qualifier/variant separation, ordering invariance, replay | none |
| Integration | cargo tests, temp SQLite files and local fixture server | transactions, concurrency, reservations, retrieval and provider responses | local fixtures only |
| Tooling | Node test runner | PR evidence/red-check/report scripts | none |
| E2E | Playwright (`pnpm e2e`) | real Axum + React, controlled fake-provider mode | fixtures only |
| Demo | Playwright + ffmpeg | recorded feature or rendered report, visibly labeled fixture mode | fixtures unless separately approved |
| Live | ignored Rust `*_live.rs` tests, explicit live command | real retrieval and Ember schema/usage checks | gated; real costs traced |

`pnpm test` orchestrates the Rust and Node runners. Ordinary CI has no model key and never enables live mode. Fixtures under `fixtures/` use permitted excerpts or documents labeled SYNTHETIC; replayed provider responses do not enter the real submission trace. The e2e fake-provider feature and diagnostic endpoints are absent/disabled in the production release.

Inject the clock and record evaluation times, source snapshot references, event watermark and policy versions. Historical replay must work with the provider disabled and after the wall clock advances. Integration checks should invoke public core operations and assert durable outcomes, not private helpers or incidental call order.

## 3. GIF and report generation

- Record the actual story flow at a readable phone viewport (390×844), plus desktop or non-default states when affected. Convert with ffmpeg's palette workflow, targeting at most 8 MB and about 25 seconds. Favor readable evidence over a tiny unreadable montage.
- A backend-only story records a rendered report built from executed cargo/Node/Playwright results. The recording can show representative tests plus suite totals; the PR table lists **all** written tests and every suite outcome. Do not claim a 25-second clip visibly enumerates hundreds of tests.
- The report adapter uses the existing runners' machine-readable output where supported, otherwise a captured stable summary with test identifiers. Story 1.1 verifies its pinned toolchain/report format before choosing an adapter; no nightly Rust requirement just for JSON reporting.
- `pnpm pr:evidence` emits an exact branch/commit-based GitHub raw GIF URL. Keep a SHA-stamped full report as a CI artifact so evidence remains attributable after merge.
- A submission/video story still embeds a short inspected GIF excerpt, alongside the full video link and acceptance report. Documentation/refactor exceptions do not waive the GIF requirement for completed implementation stories.

## 4. Hackathon acceptance map

These are planned public-contract tests, not tests run during planning. Rust filenames are relative to the owning crate's tests directory; browser specs live under `tests/e2e/`.

| Contract from source §7 | Stories | Planned tests |
| --- | --- | --- |
| Real retrieval and excerpt validation | 2.1, 2.3 | `retriever_live.rs`, `excerpt.rs` |
| Fabricated excerpt rejected | 2.3 | `excerpt.rs` |
| Compound facts rejected | 2.2 | `fact_schema.rs` |
| Units normalized, variants/qualifiers separate | 2.2, 2.5 | `normalize.rs`, `evidence_state.rs` |
| Clarification changes ranking deterministically | 3.1–3.2 | `clarify.rs`, `ranking.rs` |
| Duplicate fact earns zero points | 2.4, 5.1 | `extract.rs`, `points.rs` |
| Retried request duplicates neither events nor rewards | 1.2, 5.1 | `event_store.rs`, `points.rs` |
| One correction, two dependent-guide outcomes | 4.4 | `propagation.rs`, `one-correction-two-outcomes.e2e.ts` |
| Unsupported challenge leaves assertion untouched; credible unresolved conflict is Disputed | 4.3 | `publish_policy.rs`, `challenge.e2e.ts` |
| Prior versions and full replay reproduce outputs | 3.3, 5.1, 7.3 | `render.rs`, `replay.rs` |
| Timeout/malformed output handled without false publications | 1.3, 2.4, 4.2 | `ember_client.rs`, `extract.rs`, `evaluate.rs` |
| Source injection cannot override policy | 2.4, 4.2 | `injection.rs` |
| Budget guard refuses out-of-envelope calls | 1.3 | `spend_guard.rs` |
| Every visible control performs its intended operation | 6.3 | `no-dead-controls.e2e.ts` |

## 5. V1 alignment regressions required in the hackathon

| Risk the earlier plan missed | Stories | Planned checks |
| --- | --- | --- |
| Simultaneous corrections and partial projection commits | 1.2, 4.4 | expected-revision conflict, transaction rollback, same-command payload conflict |
| Double-spend via concurrent calls/retries/unknown usage | 1.3 | atomic reservations, retained uncertain charges, independent retry reservation, prior-spend reconciliation |
| Treating duplicate domains as independent evidence | 2.1, 2.5 | paraphrased syndication with shared origin cluster does not corroborate |
| Global product price and stale-price leakage | 2.2, 2.5, 3.2 | retailer/time/currency/condition scoping, expired offer excluded independently of specs |
| Paying Ember to parse already structured facts | 2.4 | structured input fully covered → zero calls; partial coverage sends gaps only |
| Missing unknowns or commercial ranking bias | 3.2 | missing hard attribute excludes; missing soft values cannot improve scores; payments never enter rank input |
| Missing newly eligible products in correction fanout | 3.3, 4.4 | category/predicate invalidation catches a product never cited before |
| Historical output depends on today's clock or model | 1.2, 3.3, 7.3 | same render/projection hashes at fixed evaluation time with network disabled |
| Award multiplication or irreversible mistakes | 5.1 | one award per underlying correction; revoke compensation survives replay |
| Private data or copyrighted snapshots published | 1.3, 2.1, 7.4 | sanitized export reconciliation, rights-aware retention, no raw document/trace in Git |
| Unsafe public writes or falsely trusted cookie identity | 4.1, 6.3 | read-only public preview; protected mutations/research/trace, origin checks and rate limits |
| Inaccessible controls or motion | 6.5 | keyboard workflow, labels, visible focus, reduced-motion plus axe |
| Database loss | 7.3 | SQLite online backup/restore, hash parity and continued appends |

Story 7.3 combines sections 4–5 into `pnpm test:acceptance` and `docs/acceptance-report.md`. Its offline report lists all required offline cases and flags missing cases. Live evidence is a separate required gate with last-run SHA/time/cost; it is not silently skipped to manufacture a green acceptance report. Optional Ask/leaderboard cuts must explicitly update the approved scope, route inventory and test manifest.

## 6. Live-call budget and source checks

| Bucket | Ceiling | Stories |
| --- | --- | --- |
| Spike/provider validation | $0.50 | 1.4, optional approved live checks in 2.4/4.2/6.2 |
| Guide seeding | $7 ceiling, not a spending target | 7.1 |
| Rehearsal/recording | $1 | 7.5 |
| Unallocated reserve | remainder of $10 after actual prior spend/reservations | not planned against |

Every live run needs human approval for that specific run and declares its bucket, even if its implementation story has `hitl = false`. Guide-building calls also count toward the overall $7 guide envelope, irrespective of bucket. The $10 cap includes earlier experiments and failed/retried calls, not just this database's successful calls. Reconcile against the provider dashboard before the first live call and before submission. Worst-case reservations, not optimistic $0.002 estimates, determine whether a call is allowed. Confirm actual organizer rules before spending; story 1.4 records the initial rules/budget check and story 7.4 rechecks publication requirements.

Live source checks may fail because sites changed or blocked retrieval; report that and narrow coverage rather than update fixtures to hide failure. Live provider checks confirm the endpoint/schema, reasoning setting, usage fields and account availability; none has been executed as part of this planning review.
