# Hackathon submission package

The submission is a draft. The camera evidence-and-reuse prototype is demonstrated, and a separate exploration flow is demonstrated with synthetic fixtures; public hosting, a logged-in Claude walkthrough, the trace artifact, final video and organizer acceptance remain release gates. This checklist does not mark unfinished implementation stories complete.

## Verified organizer requirements

Fetched 2026-11-30 from the [event waiver and official rules](https://cerebralvalley.ai/e/muse-ember-hackathon/waiver) and the [event page](https://cerebralvalley.ai/e/muse-ember-hackathon). The organizers may change dates and terms, so re-check before submitting.

| Rule | Shortened rule text | Status in this draft |
| --- | --- | --- |
| Deadline | Submissions due **Dec 2, 2026, 9:00 PM ET** (6:00 PM PT) | Open; the build window ends at the same time |
| Budget | **$10 hard cap** on all Meta Model API spend; no added funds or extra API accounts | $0.034495 committed (settled plus retained reservations) against a self-imposed $0.05 approval; reconcile with the provider account |
| Runtime | The project's AI functionality must run on **Muse Ember** through the Meta Model API; other AI models may not be used | Ember-only at runtime; the coding assistant's model is not part of the product |
| Artifacts | Public GitHub repository link, **3-minute** demo video and a **prompt/token trace** proving Ember usage and amount spent | Repository is public; video not recorded; trace not approved for publication |
| Entry | **Solo**, one project per participant; applications close Nov 30, 12:00 PM ET | The participant must confirm acceptance; this checklist cannot verify it |
| Judging | Technicality, Creativity, Demo, Potential | — |

Submit at the [Cerebral Valley portal](https://cerebralvalley.ai/e/muse-ember-hackathon/hackathon/submit). The waiver permits third-party technical assistance while the submission components remain the participant's own work.

The trace is a required artifact, but acceptable redaction is unknown. Do not publish a sanitized trace until an organizer confirms the format and the content release is approved.

## Prepared materials

- [x] [Pitch and submission copy](hackathon-demo.md#hackathon-submission-copy-draft-not-submitted), with shipped capabilities separated from expert reputation and rewards vision.
- [x] [Functional GIF](demos/shopper-live.gif) and [recording provenance](demos/README.md): an existing live-sourced guide, saved-evidence re-ranking and a real correction assessment. This is not a fresh guide extraction on camera.
- [x] [Exploration demo](demos/explore-ui.gif) and [contract](discovery-api.md): the real `/explore` page in fake mode — plan, unverified leads, saved replay, partial and total failure. Recorded fixtures, not live Ember output. [Discovery search](demos/discovery-search.gif) replays two real free searches made without a key; [local offers](demos/discovery-local.gif) records the consented local-search API in fake mode. [Evidence map](demos/evidence-map.gif) draws saved-guide provenance.
- [x] Local retailer search ships in the browser, REST and MCP: API in `4f4abaa` (PR #20), form and results in `fff72db` (PR #22), with explicit consent and a coarse city/postcode. AnswerGraph does not store the place or the leads. [Local search demo](demos/explore-local.gif) is synthetic.
- [x] [Third-party notices](../web/public/third-party-notices.txt) ship with the browser build and container image (PR #24, `3860601`; SHA-256 `de0040bade8bf4c516d415234c483f965e543612a9b1d4dd363c38cfc768e29e`). They list 138 Rust crates and 3 frontend packages and state that they are not a legal opinion or compliance certification.
- [x] Story 2.4's extraction worker merged (`crates/extract`, PR #16). Its runtime tests pass, but the narrow regression replay does not establish the original whole-story tests-first/red provenance, and the worker is not wired into `build_guide`.
- [x] Cloudflare Linux/amd64 image and local Worker-to-container path exercised on 2026-11-30: 20 checks for saved-guide reads and denied writes/trace access, without credentials. Not deployed.
- [x] [Reproducible setup](../README.md#local-setup), [contribution guidance](../CONTRIBUTING.md), [security policy](../SECURITY.md) and [code license](../LICENSE).
- [x] Source attribution and limitations described in the app and [MCP walkthrough](hackathon-demo.md#mcp-client-walkthrough). Code is MIT; Wikipedia-derived material retains CC BY-SA 4.0 obligations.
- [x] Organizer rules fetched and recorded above (2026-11-30). A local draft bundle under `.artifacts/submission/` packages only the allowlisted docs, notices and GIFs, with a checksum manifest and a link check; rebuild it after the final merges. It is not a submitted entry.
- [x] Demo branch merged to `main` as `2a21641` (PR #10), so the public default branch contains the pitch, demo doc and GIF. This is not a TDD acceptance report.
- [ ] Complete dependency/license review. The shipped notices list distribution components but are not a compliance certification. Private inventories exist at `.artifacts/in/checks/submission-cargo-metadata.json` (211 Rust packages) and `.artifacts/in/checks/submission-node-licenses.json` (26 Node packages); neither is a full audit. No transitive-obligation review, and the Node inventory reflects a macOS arm64 install rather than the release graph.
- [ ] Final acceptance report at the submitted commit. CI and browser checks do not establish complete story-wide TDD evidence, backup/restore, correction propagation or reputation behavior.

## Required before release or submission

- [ ] Confirm participant acceptance and the submission form's exact fields. Deadline, $10 cap, Ember-only runtime and required artifacts are verified above; permitted trace redactions and any per-field limits are not.
- [x] Validate the Linux/amd64 image and local Worker-to-container path — 20 checks passed without credentials (see `deploy/cloudflare/README.md`).
- [ ] Obtain Cloudflare credentials and explicit deployment approval, deploy and verify public HTTPS reads, denied writes/private traces, and that exploration is refused on the public snapshot.
- [ ] Connect a signed-in Claude Free account to the public MCP endpoint and record saved-guide search, evidence inspection and preference comparison. Do not claim this happened from protocol tests alone.
- [ ] Decide whether to approve and record one live exploration run. None is approved today: the `/explore` demo uses recorded fixtures and the discovery module demo replays two free searches. A live plan needs the same Ember budget approval as a guide build.
- [ ] Review notices and license coverage. The notices file ships, but it is not legal clearance and does not resolve Debian base-image source obligations; the dependency audit remains open.
- [ ] Record and inspect a final video no longer than three minutes. Use the [90-second narrative](hackathon-demo.md#the-90-second-narrative); introduce the problem and future expert vision without presenting them as implemented. No speed, accuracy or total-token-savings benchmark is claimed.
- [ ] Reconcile every real attempt, prior spend and uncertain reservation with the provider account. Preserve uncertain reservations until resolved; do not equate a rounded dashboard $0.00 with zero spend.
- [ ] Prepare the required prompt/token trace as a private sanitized export using the existing ledger exporter; reconcile totals and review redactions. Acceptable redaction is unconfirmed, so obtain organizer confirmation and content-release approval before publishing. Never include operational SQLite databases, raw caches or credentials.
- [ ] Capture the provider dashboard for the required date range and total budget. Review/redact personal account details without hiding relevant dates or usage.
- [ ] Put the final public app URL, repository URL and uploaded video URL into the submission. Verify each signed out. The Amp review portal is not a public MCP endpoint.
- [ ] Obtain the user's final submission approval and retain the submission confirmation. Nothing in this checklist submits the entry.

## Measured economics, not an efficiency benchmark

The recorded successful extraction cost $0.001709; the recorded source assessment cost $0.000390. Saved reads and deterministic re-ranking make no further AnswerGraph model calls. Those successful calls alone are not the full run cost: [PR #10](https://github.com/Vroom-Analytics-123/answergraph/pull/10), merged as `2a21641`, separately reports failed attempts and retained reservations. Reconcile that evidence again before submission.

Source acquisition, hosting, client-agent token use and end-to-end decision quality have not been benchmarked. Do not report them as free or infer a percentage saving from two model calls.

Exploration adds no Ember spend in the recorded demos: fake mode replaces the model with a fixture, and the synthetic search transport never reaches Exa. The module-level discovery demo made two real free searches; that endpoint takes no key and charges nothing per call, but it is rate-limited. No live exploration run has been approved.

## Story continuation

Story 2.4's extraction worker merged as PR #16. Its runtime tests pass, but the original whole-story tests-first/red provenance is not established, and the worker is not wired into `build_guide` or accepted as complete. PR #20 and #22 shipped the consented local retailer search in REST/MCP and the browser. The exploration UI and discovery work are unnumbered slices, not completed stories. Source registry review, authoritative correction publication, propagation, expert reputation and rewards remain unfinished; do not close those stories as completed. Merging the demo is not a TDD acceptance report and does not make this submission complete.
