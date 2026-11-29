## Story

<!-- e.g. Story 2.4: Ember extraction worker into the shared fact pool -->
Story: `<epic>.<entry>` (`_bmad-output/initiative-answergraph-ember/tickets/epic-<slug>/tickets/tickets.toml`)
Covers: <!-- epic R ids, e.g. R5 -->

## Demo

<!-- Paste the inspected GIF line printed by `pnpm pr:evidence <story>`; use an exact commit URL. Tooling is introduced in story 1.1. -->
![demo](https://github.com/vroom-analytics-123/answergraph/blob/<branch>/docs/demos/<story>.gif?raw=true)

## Tests written in this PR

<!-- List every new/modified test case, including additions to existing files. A skip is not a pass. -->

| File | Test | Result | Tested SHA / run link |
| --- | --- | --- | --- |

## Full suite

<!-- Exact tested SHA, commands, exit statuses, totals, failures, skips, duration and CI/artifact links for Rust / Node / Playwright. Report live validation separately with SHA/time/cost. -->

## Red proof or no-new-behavior exception

- Red commit and declared case identifiers: <!-- link to the `[red]` commit -->
- Failing run (excerpt from `.reports/<story>/red.txt`):

```text
```

- Green SHA / successful run: <!-- same declared cases pass at head -->
- Exception, if applicable: <!-- infrastructure-only bootstrap, documentation, live-validation-only or behavior-preserving refactor; explain why no new behavior needs a red case. Behavioral tooling changes still require TDD. -->

## Ember spend delta

<!-- Usually "0 real calls, $0.00". For approved live runs: approval/bucket, every attempt/retry, new settled spend + outstanding reservations + prior spend, totals vs $10 / $7, dashboard reconciliation. No credentials/private trace. -->

## Checklist

- [ ] Behavior changes have verified red/green evidence, or the specific no-new-behavior exception is justified
- [ ] All required offline checks pass locally and in CI at the reported SHA (`red-check` included once available); missing/failing checks are disclosed
- [ ] All new/modified test cases and actual outcomes are listed; required live gates are not silently skipped
- [ ] Demo GIF committed under `docs/demos/`, inspected and embedded above (backend stories may show executed reports)
- [ ] No dead controls and no fake data presented as real
- [ ] No real Ember calls except as separately approved and declared above

## Skipped / not checked / risks
