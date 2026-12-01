# AnswerGraph: agent guidance

AnswerGraph is our Muse Ember Hackathon entry. The deadline is Wed Dec 2, 2026, 6:00 PM PT; submit by early afternoon PT. Scope freezes at the end of Mon Nov 30.

## Hard rules

- **Ember only at application runtime.** The only product model is `muse-ember-1.0`, behind the `DecisionProvider` boundary in `crates/providers/`. No fallback model. This does not select the coding agent's model.
- **$10 total cap by default, including tests; the hosted Fly app is explicitly configured to $25.** Real API calls require human approval for the specific live run and `EMBER_MODE=live ALLOW_LIVE_EMBER=1 EMBER_BUCKET=<bucket>`, even within a `hitl = false` implementation story. Follow test-strategy §6 for reservations and prior-spend reconciliation. Fake transport is the default everywhere, including CI. The hosted Fly deployment opts in to a `$25` published cap with `ANSWERGRAPH_HOSTED_BUDGET_USD=25.00`; every other caller keeps `$10`.
- **The trace holds only real calls.** Every real call goes through the client, which traces it before its result is used.
- **No dead controls and no fake data presented as real.** If something can't work yet, don't render it.

## Planning: BMAD v7

The plan lives in `_bmad-output/initiative-answergraph-ember/`:

- `initiative-answergraph-ember.md` holds the requirements (`R1`–`R32`), constraints, and open decisions.
- `alignment-v1/alignment-v1.md` records the V1 strategy review, deviations, and release gates. The revised Rust-core stack is a proposed baseline; no product implementation exists yet.
- `architecture-answergraph/` holds the shared contracts (`AD-1`–`AD-10`). Follow them; change them only by updating that file in the same PR.
- `test-strategy-answergraph/` holds the TDD, GIF, and PR-evidence contract.
- `tickets/tickets.toml` lists the epics in build order. Each `tickets/epic-*/tickets/tickets.toml` lists the stories, with `tests` (write these first) and `demo` (the PR GIF).

Build one story per session and per PR, named by its ref (for example "story 2.4"). Respect `after` and `unknown`: an entry with `unknown` is blocked until a person answers it. With BMAD installed (`npx skills add bmad-code-org/BMAD-METHOD/skills/core-tools --skill '*'` and `.../skills/method --skill '*'`), use `bmad-build 2.4`, and use `bmad-agent-po` to replan.

## Implementation: TDD, then Ponytail

Every story follows red → green → refactor → demo → PR (details in the test strategy):

1. Follow the red/green protocol in the test strategy. Missing behavior may fail an assertion or a narrowly identified missing public API; infrastructure failures do not count as red proof. Documentation and behavior-preserving refactors declare their exception instead of inventing a failure.
2. Write the smallest code that passes (the ladder below). Commit `feat(<story>): ...`.
3. Review the diff (`/ponytail-review` if installed). If refactoring is needed, keep the suite green and commit `refactor(<story>): ...`; do not create a cleanup-only change when none is needed.
4. `pnpm demo <story>` writes `docs/demos/<story>.gif`. Commit it.
5. `pnpm pr:evidence <story>` prints the PR body sections. Open the PR with `.github/pull_request_template.md` filled in.

### Ponytail rules (from DietrichGebert/ponytail, MIT)

Solve the whole problem with the least new code. Before writing, read the task and the code it touches and list every place the change must reach. Then take the first option that fully works:

1. Does it need to exist? Skip features nobody asked for, and name them in one line.
2. Is it already in this codebase? Use it the way the surrounding code does.
3. Does the standard library or platform do it? Use that.
4. Does an installed dependency do it? Use that. Never add a dependency for a few lines.
5. Can it be one clear line? Write one line.
6. Otherwise, write the minimum code that works.

- No abstraction, wrapper, option, or "for later" code nobody asked for. Keep the AD-1 layout.
- Comment only the why, in one line. Mark a known limit as `// shortcut: <limit>, <when to upgrade>`.
- Never cut: validation at trust boundaries (retrieved documents, Ember output, user input), error handling that prevents data loss, security (SSRF, injection), or accessibility.
- End each PR description with what was skipped or not checked, and any risk.

## Commands (after story 1.1)

```
pnpm dev                 # supervised Axum + Vite preview on $PORT
pnpm test                # cargo test --workspace + Node tooling tests
pnpm e2e                 # playwright, EMBER_MODE=fake
pnpm demo <story>        # docs/demos/<story>.gif
pnpm pr:evidence <story> # PR body: tests table, red proof, spend delta, GIF
pnpm guides:batch        # one approved live run: many guides, each planned, sourced, saved and checked by Ember
```

`pnpm guides:batch --dry-run` prints the request sequence without sending it. The real run refuses unless
`EMBER_MODE=live ALLOW_LIVE_EMBER=1 EMBER_BUCKET=… EMBER_API_KEY=… EMBER_TOTAL_CEILING=… OPERATOR_TOKEN=…`
are set, refuses a server that answers in fake mode, and stops the moment spend reaches the ceiling.
