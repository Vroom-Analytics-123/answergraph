# AnswerGraph: agent guidance

AnswerGraph is our Muse Ember Hackathon entry. The deadline is Wed Dec 2, 2026, 6:00 PM PT; submit by early afternoon PT. Scope freezes at the end of Mon Nov 30.

## Hard rules

- **Ember only.** The only model is `muse-ember-1.0`, called only through `src/lib/ember/`. No other model, SDK, or fallback.
- **$10 total cap, including tests.** Never call the real API unless the story is marked `hitl` and you set `EMBER_MODE=live ALLOW_LIVE_EMBER=1 EMBER_BUCKET=<bucket>`. Fake transport is the default everywhere, including CI.
- **The trace holds only real calls.** Every real call goes through the client, which traces it before its result is used.
- **No dead controls and no fake data presented as real.** If something can't work yet, don't render it.

## Planning: BMAD v7

The plan lives in `_bmad-output/initiative-answergraph-ember/`:

- `initiative-answergraph-ember.md` holds the requirements (`R1`–`R30`), constraints, and open decisions.
- `architecture-answergraph/` holds the shared contracts (`AD-1`–`AD-8`). Follow them; change them only by updating that file in the same PR.
- `test-strategy-answergraph/` holds the TDD, GIF, and PR-evidence contract.
- `tickets/tickets.toml` lists the epics in build order. Each `tickets/epic-*/tickets/tickets.toml` lists the stories, with `tests` (write these first) and `demo` (the PR GIF).

Build one story per session and per PR, named by its ref (for example "story 2.4"). Respect `after` and `unknown`: an entry with `unknown` is blocked until a person answers it. With BMAD installed (`npx skills add bmad-code-org/BMAD-METHOD/skills/core-tools --skill '*'` and `.../skills/method --skill '*'`), use `bmad-build 2.4`, and use `bmad-agent-po` to replan.

## Implementation: TDD, then Ponytail

Every story follows red → green → refactor → demo → PR (details in the test strategy):

1. Write the story's `tests` first. Run them, see them fail on an assertion, and commit only tests as `test(<story>): ... [red]`. Save the failing output to `.reports/<story>/red.txt`.
2. Write the smallest code that passes (the ladder below). Commit `feat(<story>): ...`.
3. Refactor with the suite green, review the diff (`/ponytail-review` if installed), and commit `refactor(<story>): ...`.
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
pnpm dev                 # app on $PORT
pnpm test                # vitest (unit + integration)
pnpm e2e                 # playwright, EMBER_MODE=fake
pnpm demo <story>        # docs/demos/<story>.gif
pnpm pr:evidence <story> # PR body: tests table, red proof, spend delta, GIF
```
