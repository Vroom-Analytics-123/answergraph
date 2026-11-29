# AnswerGraph

Story 1.1: a minimal Rust/Axum + React/Vite scaffold with offline test, TDD-evidence, CI and demo tooling. There are no guides, provider clients, paid calls or database writes yet.

## Local setup

Use Node 24 or newer, the pinned pnpm version (10.34.9), Rust 1.97.1 via rustup, and ffmpeg on PATH. Install pnpm with Corepack if needed (`corepack enable pnpm`), then:

```sh
pnpm install --frozen-lockfile
pnpm exec playwright install chromium
pnpm check
pnpm test
pnpm e2e
```

`pnpm test` runs the Rust workspace and Node tooling contracts, even if the Rust run fails. Stable cargo output is checked against its summary totals; no nightly Rust JSON output is required. `proptest` is available in the core crate. Zero Rust domain tests at scaffold stage is reported as zero, not extra passing checks. Playwright runs the built React app served by real Axum at desktop and 390×844 phone sizes.

`pnpm dev` builds Vite assets, watches frontend changes and runs Axum on loopback at `$PORT` (default 3000). Reload after frontend edits; restart after Rust edits. Amp supervises both processes through `.artifacts/services.yaml`; use `amp orb services ensure` for the review portal. Persistent application data belongs under the ignored `data/` directory on local disk, not an ephemeral serverless filesystem.

## Story evidence

The runner must work before recording a behavioral red revision. Commit a tests-first `test(<story>): … [red]` revision, then implement and commit the candidate. `tdd/<story>.json` records the base, red SHA, replay command and exact case identifiers with expected assertion or specifically named missing public module failures. Story 1.1 declares the missing public Node tooling entrypoints; a missing package, compiler, dependency download, unrelated build failure or extra undeclared failure is not red proof.

```sh
pnpm check
pnpm test
pnpm e2e
pnpm red:check 1.1
pnpm demo 1.1
# Inspect docs/demos/1.1.gif, then commit it.
# Rerun test, e2e and red:check at the new candidate SHA.
pnpm pr:evidence 1.1
```

Evidence commands reject stale reports and dirty candidates. Reports under `.reports/current/` include commands, SHA, outcomes, skipped cases and duration. Red replay uses a disposable detached worktree and retains `.reports/<story>/red.txt` and `red.json`. The red checker recognizes Node and Rust assertion failures. For Rust compile-red, stable compiler JSON diagnostics must match the declared source file, missing API symbol and one specific code (`E0425`, `E0432`, `E0433` or `E0599`); any other compiler failure is rejected. No-new-behavior exceptions use `exception: { "kind": "documentation|refactor|infrastructure|live-validation", "reason": "specific justification" }`; every head suite must still be green. The reason is reviewable, not a machine proof that a refactor preserves behavior.

`pnpm demo 1.1` records the real home page, executed Rust/Node/Playwright report panels and summary at 390×844, then uses ffmpeg palette conversion to write a 25-second `docs/demos/1.1.gif` under 8 MB. Screenshots, raw video and recording provenance remain under `.reports/1.1/`. `--check` writes the regenerated GIF there instead of modifying the committed demo. Generation cannot certify human inspection.

`pnpm pr:evidence 1.1` lists every executed case in each new or modified test file (a deliberate superset of changed cases), full-suite counts and outcomes, red proof, zero story-1.1 spend, and a commit-pinned GIF embed. Use its output with `.github/pull_request_template.md`; attach actual CI links and the GIF inspection note. GitHub links resolve only after the commits are pushed.

CI checks the exact PR head, never enables paid calls, reruns red proof, validates the committed GIF size, exercises demo regeneration and uploads SHA-named reports. `STORY` in the workflow identifies the current story; update it with the next story PR. CI itself has not run until a push/PR is authorized.

## Source registry (story 2.1)

The only acquisition path is the bounded registry in `crates/sources/src/registry.rs`; there is no discovery or web search. Its entries are proposals for the human sanity check that story 2.1 still needs: every entry is `Review::Proposed` with `Rights::Unknown`, so the retriever refuses it (`PendingReview`) and no live acquisition runs. Coverage gaps (for example, a missing independent test or dated retailer offer) are listed per camera instead of invented. Synthetic fixtures are labeled `SYNTHETIC` in their filename and content; no source content is redistributed.

The retriever caches full text privately under the configured cache directory only for `snapshot_ok`. `excerpt_only` text stays in memory, unknown rights are refused, and `data/` is gitignored.

## Story-scoped checks (after 1.2 tooling)

The CI workflow and local commands take the story from the branch (`story/<ref>`), so parallel story PRs never share a constant; on `main` set `STORY` explicitly. `node scripts/story.ts <branch>` prints the selection.

`node scripts/run-suite.ts cargo <name-filter>...` runs selected Rust tests and writes `.reports/current/cargo-filtered.json`, so a red revision is judged only on the cases it declares. `pnpm red:check <story>` replays the declared command at the `[red]` commit; it runs unchanged inside a fresh checkout.

`pnpm demo <story> [--check] [--capture] [--path <route>] [--panel <panel>] [--env NAME=VALUE]...` records at 390×844: a story route added with `--capture` first (with `--env` passed to the local fake-mode server only), then one panel per executed suite report listing every case, then a summary that is only rendered when `pnpm test`/`pnpm e2e` reports at this clean HEAD are green. `--panel` records just one report panel; `--check` writes `.reports/<story>/demo.gif` instead of the committed path.

`pnpm pr:evidence <story>` prints the PR body from the current clean HEAD only: reports, red proof, diff and GIF must all belong to it.

Run `pnpm e2e` (ports 4173/4174) only after coordinating: the demo recorder reuses 4174 and leaves no process behind.
