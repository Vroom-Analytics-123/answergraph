# Test strategy: TDD, demo GIFs, and PR evidence

Every story ships as one PR that proves it was test-driven and shows it working. This document is the contract that story 1.1 builds the tooling for and every later story follows.

## 1. The TDD loop per story

1. **Red.** Write the tests listed in the story's `tests` key in `tickets.toml`, plus any the plan adds. Run them and confirm they fail for the right reason (an assertion, not an import error). Commit only the test files as `test(<story>): <what> [red]`.
2. **Green.** Write the smallest code that passes, following the Ponytail ladder in `AGENTS.md`. Commit `feat(<story>): ...`.
3. **Refactor.** Clean up with all tests green. Run `/ponytail-review` (or the review checklist in `AGENTS.md`) on the diff. Commit `refactor(<story>): ...` if anything changed.
4. **Demo.** Run `pnpm demo <story>` to produce `docs/demos/<story>.gif` and commit it.
5. **PR.** Run `pnpm pr:evidence <story>` to print the PR body sections (test table plus GIF embed), then open the PR with the template.

CI's `red-check` job finds the `[red]` commit in the PR, runs the test files it added against that commit, and **requires them to fail**. It then runs the full suite on the head commit and requires it to pass. A PR without a red commit fails CI.

## 2. Test layers

| Layer | Tool | Scope | Ember |
| --- | --- | --- | --- |
| Unit | Vitest | `src/lib/core/*`, normalizer, policy, ranking, points, excerpt validator | none |
| Integration | Vitest | event store on a temp SQLite file, Ember client with fake transport, retriever against a local fixture HTTP server | fake |
| E2E | Playwright | user flows on the running app with `EMBER_MODE=fake` and a seeded db | fake |
| Demo | Playwright `*.demo.spec.ts` | the story's visible outcome, recorded | fake (live only in hitl stories) |
| Live | Vitest `*.live.test.ts` | one real Ember call or one real retrieval, skipped unless `ALLOW_LIVE_EMBER=1` / `ALLOW_LIVE_FETCH=1` | **real, costs money, writes to trace** |

Rules:

- Tests never call the real API by default. CI never sets `ALLOW_LIVE_EMBER`.
- Fake Ember responses live in `tests/fixtures/ember/<purpose>/<case>.json`. Cases include `ok`, `malformed_json`, `schema_violation`, `timeout`, `injection_attempt`, `multi_claim`, `fabricated_excerpt`, and `insufficient_evidence`.
- Live tests state their worst-case cost in the test name, such as `live: extracts facts from sony spec page (≤$0.01)`. Running one is a hitl step recorded in the PR.
- Inject time as a fixed clock, set random ids from a seed, and pin ranking and policy versions. Determinism is the product, so tests assert byte-equal renders on replay.

## 3. Demo GIF pipeline

- `pnpm demo <story>` runs `tests/demo/<story>.demo.spec.ts` with Playwright `video: 'on'` at a 390×844 viewport. Then `scripts/demo-gif.sh` converts the webm with ffmpeg's two-pass palette (12 fps, 480px wide, target under 8 MB, at most 25 s) into `docs/demos/<story>.gif`.
- **UI stories** record the feature itself: real clicks, real visible results.
- **Core stories with no UI yet** record the **test report**: the demo spec runs `vitest --reporter=html --outputFile=.reports/<story>/index.html -t "<story>"` and then scrolls through the HTML report, showing every test of the story passing. The test names are the demo, so name tests as behaviors ("rejects a fabricated excerpt").
- Every GIF ends on the full-suite summary frame (total passed, 0 failed), so the GIF shows both the feature and all tests green.
- The PR body embeds the GIF through its path on the PR branch, such as `![demo](https://github.com/vroom-analytics-123/answergraph/blob/<branch>/docs/demos/1.3.gif?raw=true)`. `pnpm pr:evidence` prints the exact line.

## 4. PR evidence (`pnpm pr:evidence <story>`)

The script reads the Vitest and Playwright JSON reporters and prints:

- **Tests written in this PR**: a table of file, test name, and result for every test added since the merge base (from `git diff --name-only` plus reporter data).
- **Full suite**: the totals for unit, integration, and e2e, with duration.
- **Red proof**: a link to the `[red]` commit plus the failing-run excerpt saved at `.reports/<story>/red.txt`.
- **Ember spend delta**: the rows added to `data/trace.db` on this branch (usually "0 calls, $0.00").
- **Demo**: the GIF embed.

## 5. Acceptance-test map (source §7)

| Source §7 acceptance test | Story | Test file |
| --- | --- | --- |
| Real source retrieval plus excerpt validation | 2.1, 2.3 | `retriever.live.test.ts`, `excerpt.test.ts` |
| Fabricated excerpt rejected | 2.3 | `excerpt.test.ts` |
| Multi-claim fact separated or rejected | 2.2 | `fact-schema.test.ts` |
| Unit normalization | 2.2 | `normalize.test.ts` |
| Qualifier-distinguished variants | 2.2, 2.5 | `normalize.test.ts`, `evidence-state.test.ts` |
| Clarification changes ranking deterministically | 3.2 | `ranking.test.ts` |
| Duplicate fact earns 0 points | 2.4, 5.1 | `extract.test.ts`, `points.test.ts` |
| Retried request creates no duplicate events or points | 1.2, 5.1 | `event-store.test.ts`, `points.test.ts` |
| A valid correction updates two dependent guides with different outcomes | 4.4 | `propagation.test.ts`, `one-correction-two-outcomes.e2e.ts` |
| An unsupported challenge does not corrupt an established fact | 4.3 | `publish-policy.test.ts` |
| A genuine contradiction shows as Disputed | 4.3 | `publish-policy.test.ts`, `challenge.e2e.ts` |
| Historical versions are reproducible | 3.3 | `render.test.ts` |
| Event replay gives identical facts, rankings, versions, and points | 3.3, 5.1, 7.3 | `replay.test.ts` |
| Ember timeout and malformed output are handled safely | 1.3, 2.4, 4.2 | `ember-client.test.ts` |
| Prompt injection in a source cannot override policy | 2.4, 4.2 | `injection.test.ts` |
| The spend guard blocks calls beyond the envelope | 1.3 | `spend-guard.test.ts` |
| Every visible control works | 6.3 | `no-dead-controls.e2e.ts` |

Story 7.3 runs this whole table as one tagged suite (`pnpm test:acceptance`) and writes `docs/acceptance-report.md` for the submission.

## 6. Ember budget for testing

| Bucket | Cap | Used by |
| --- | --- | --- |
| Spike plus live tests | $0.50 | 1.4, 2.4 live, 4.2 live, 6.2 live |
| Seed guides (R30) | $7.00 ceiling (expected well under $1) | 7.1 |
| Demo rehearsal plus recording | $1.00 | 7.4 |
| Reserve | the rest of $10 | never planned against |

The spend guard enforces these buckets in code. Every live run declares its bucket (`EMBER_BUCKET=spike|seed|demo`), and the guard checks the bucket cap, the $7 guide envelope (extraction for guide building), and the $10 total.
