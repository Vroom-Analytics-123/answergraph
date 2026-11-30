# Hackathon submission package

The submission is a draft. The camera evidence-and-reuse prototype is demonstrated; public hosting, a logged-in Claude walkthrough, the trace artifact, final video and organizer acceptance remain release gates. This checklist does not mark unfinished implementation stories complete.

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
- [x] [Reproducible setup](../README.md#local-setup), [contribution guidance](../CONTRIBUTING.md), [security policy](../SECURITY.md) and [code license](../LICENSE).
- [x] Source attribution and limitations described in the app and [MCP walkthrough](hackathon-demo.md#mcp-client-walkthrough). Code is MIT; Wikipedia-derived material retains CC BY-SA 4.0 obligations.
- [x] Organizer rules fetched and recorded above (2026-11-30). A local draft bundle under `.artifacts/submission/` packages only the allowlisted docs and this GIF, with a checksum manifest and a link check; it is not a submitted entry.
- [x] Demo branch merged to `main` as `2a21641` (PR #10), so the public default branch contains the pitch, demo doc and GIF. This is not a TDD acceptance report.
- [ ] Complete dependency/license review. Private inventories exist at `.artifacts/in/checks/submission-cargo-metadata.json` (211 Rust packages) and `.artifacts/in/checks/submission-node-licenses.json` (26 Node packages); neither is a full audit. No license texts, NOTICE bundle, transitive-obligation review or Linux/CI-target inventory; the Node inventory reflects a macOS arm64 install.
- [ ] Final acceptance report at the submitted commit. CI and browser checks do not establish complete story-wide TDD evidence, backup/restore, correction propagation or reputation behavior.

## Required before release or submission

- [ ] Confirm participant acceptance and the submission form's exact fields. Deadline, $10 cap, Ember-only runtime and required artifacts are verified above; permitted trace redactions and any per-field limits are not.
- [ ] Validate the Linux/amd64 image and local Worker-to-container path. Then obtain Cloudflare credentials and explicit deployment approval, deploy and verify public HTTPS reads plus denied writes/private traces.
- [ ] Connect a signed-in Claude Free account to the public MCP endpoint and record saved-guide search, evidence inspection and preference comparison. Do not claim this happened from protocol tests alone.
- [ ] Record and inspect a final video no longer than three minutes. Use the [90-second narrative](hackathon-demo.md#the-90-second-narrative); introduce the problem and future expert vision without presenting them as implemented. No speed, accuracy or total-token-savings benchmark is claimed.
- [ ] Reconcile every real attempt, prior spend and uncertain reservation with the provider account. Preserve uncertain reservations until resolved; do not equate a rounded dashboard $0.00 with zero spend.
- [ ] Prepare the required prompt/token trace as a private sanitized export using the existing ledger exporter; reconcile totals and review redactions. Acceptable redaction is unconfirmed, so obtain organizer confirmation and content-release approval before publishing. Never include operational SQLite databases, raw caches or credentials.
- [ ] Capture the provider dashboard for the required date range and total budget. Review/redact personal account details without hiding relevant dates or usage.
- [ ] Put the final public app URL, repository URL and uploaded video URL into the submission. Verify each signed out. The Amp review portal is not a public MCP endpoint.
- [ ] Obtain the user's final submission approval and retain the submission confirmation. Nothing in this checklist submits the entry.

## Measured economics, not an efficiency benchmark

The recorded successful extraction cost $0.001709; the recorded source assessment cost $0.000390. Saved reads and deterministic re-ranking make no further AnswerGraph model calls. Those successful calls alone are not the full run cost: [PR #10](https://github.com/Vroom-Analytics-123/answergraph/pull/10), merged as `2a21641`, separately reports failed attempts and retained reservations. Reconcile that evidence again before submission.

Source acquisition, hosting, client-agent token use and end-to-end decision quality have not been benchmarked. Do not report them as free or infer a percentage saving from two model calls.

## Story continuation

Resume story 2.4 in its separate worktree on the merged demo baseline, preserving its tests-first history and unresolved regression tests. PR #10, merged as `2a21641`, implements parts of later research/MCP work, not every acceptance criterion of those stories. Source registry review, authoritative correction publication, propagation, expert reputation and rewards remain unfinished; do not close those stories as completed. Merging the demo is not a TDD acceptance report and does not make this submission complete.
