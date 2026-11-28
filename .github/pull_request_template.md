## Story

<!-- e.g. Story 2.4: Ember extraction worker into the shared fact pool -->
Story: `<epic>.<entry>` (`_bmad-output/initiative-answergraph-ember/tickets/epic-<slug>/tickets/tickets.toml`)
Covers: <!-- epic R ids, e.g. R5 -->

## Demo

<!-- Paste the line printed by `pnpm pr:evidence <story>` -->
![demo](https://github.com/vroom-analytics-123/answergraph/blob/<branch>/docs/demos/<story>.gif?raw=true)

## Tests written in this PR

<!-- Table printed by `pnpm pr:evidence <story>`: file · test · result -->

| File | Test | Result |
| --- | --- | --- |

## Full suite

<!-- unit / integration / e2e totals and duration -->

## Red proof

- Red commit: <!-- link to the `[red]` commit -->
- Failing run (excerpt from `.reports/<story>/red.txt`):

```text
```

## Ember spend delta

<!-- usually "0 real calls, $0.00". For hitl live stories: rows added to data/trace.db and new running total vs $10 / $7 -->

## Checklist

- [ ] The story's `tests` from tickets.toml were written first and committed as `[red]`
- [ ] All tests pass locally and in CI (`red-check` included)
- [ ] Demo GIF committed under `docs/demos/` and embedded above
- [ ] No dead controls and no fake data presented as real
- [ ] No real Ember calls except as declared above

## Skipped / not checked / risks

