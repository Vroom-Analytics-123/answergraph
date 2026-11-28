# AnswerGraph — Muse Ember Hackathon: Complete Build Plan (re-scoped Nov 27)

**For:** a coding agent (and its human, Anish Kumar) building the hackathon entry.
**Deadline:** Wednesday, Dec 2, 2026, 9:00 PM ET (6:00 PM PT). Fixed for all participants regardless of approval date.
**Submission:** public GitHub repo + 3-minute demo video + prompt/token trace proving Ember usage and spend + a screenshot of the Muse Ember usage dashboard (dev.meta.ai/help/usage-and-limits/api-usage) showing total tokens and spend for the hackathon period Nov 23 – Dec 2, proving total spend stayed under $10.

---

## Kickoff prompt (paste this first)

> You are building AnswerGraph for the Muse Ember Hackathon. Read this entire plan before writing code. Hard rules: (1) all AI functionality runs on Muse Ember only, via the Meta Model API — no other models anywhere in the project; (2) total Ember spend, including experiments and tests, must stay under $10 — log every call from the first one; (3) deadline is Wed Dec 2, 2026, 6:00 PM PT. Build the slice in §3, in the day order in §5. The product must feel finished: every visible control works, no dead buttons, no fake data presented as real. When you finish a day's work, report what you built, what you tested, and the running Ember spend from the trace.

---

## 1. What you're building

**AnswerGraph** is a buying-guide platform where guides stay true because the people using them keep them true — and get rewarded for it.

Static "best X of 2026" lists go stale the day they're published, and they're written for nobody in particular. AnswerGraph guides are different:

- **Build your own guide as you shop.** Name the product or category and your constraints ("hiking camera under $1,000, mostly video"). Muse Ember reads real sources, extracts atomic facts — each tagged with its source — and builds a guide personalized to your needs. Not "the best" in general: the best *for you*, with the evidence shown.
- **Update it as you use it.** Shopping with the guide, you spot a wrong claim or find better evidence. Submit it. Ember verifies whether the evidence warrants a change. If it does, the guide updates with a new version, a new review date, and full provenance — the old version is archived, never silently replaced.
- **Get rewarded for keeping guides true.** Points are karma-like and attach to verified contributions: a fact you add that verifies, an edit Ember accepts. No guide upvotes — the facts inside a guide are what's verified, so that's what earns. Points are visible on your profile and on a leaderboard; the roadmap is redemption for discounts at favorite vendors and periodic prize giveaways.
- **Buy when you're ready.** Every pick carries a buy link to the vendor. The business model is affiliate commission on purchases made through guides.

The AI adds what didn't exist before: a **verification loop** (every edit is checked against evidence before it lands) and **customization** (the guide is shaped by your constraints and refined by your journey). Underneath, a deterministic core — append-only event log + deterministic renderer — makes every fact, edit, and point replayable. Ember's judgments are recorded as decision events; they are never promoted to evidence by themselves.

**Unit-cost headline:** the guide-building budget is $7 of the $10 cap — as many real guides as $7 builds, each one costed from the trace. That only works because Ember is Meta's smallest, cheapest model.

**Demo moment (30 seconds that tells the whole story):** build a guide live → challenge a claim → Ember verifies → version bumps, points tick up, old version archived with provenance.

## 2. Hard rules (hackathon)

- **Ember only.** The submitted project's AI functionality must run on Muse Ember (Meta's smallest/cheapest Muse model, via the Meta Model API). Submissions using other AI models are ineligible for prizes. Deterministic code is not a model — it's fine and required.
- **$10 hard cap.** Each participant gets $10 in Meta Model API credits. Total spend covering *all* experimentation, testing, and the submitted project may not exceed $10. You may not add funds or use additional accounts. A credit card may be required for a reimbursable holding charge.
- **Trace required.** The submission includes a prompt/token trace as proof of Ember usage and amount spent. Log every Ember call (prompt, tokens, cost) from the very first one. No unlogged test calls.
- **Judging criteria:** Technicality, Creativity, Demo, Potential. Two prizes of $2,500: *Best Frontier Build* (most impressive/technically ambitious/unexpected) and *Scale the Real World* (a real problem at a unit cost that only works because of Ember). One project may win both.
- **Credits status:** application approved Nov 25, 2026. $10 credit claim + card submitted Nov 27, 01:14 PT. Credits CONFIRMED LANDED Nov 27 (Anish checked his dev.meta.ai Billing page and confirmed receipt). Real Ember calls can start; the submitted trace must contain only real calls, and the $10 cap includes experiments and tests.

## 3. The slice (smallest finished product that demos the loop)

Build exactly these pieces, in this order. Every visible control must work — no dead buttons, no fake data presented as real.

### 3.1 Extraction worker (Ember)

Reads source documents (see §3.8 for how they are acquired) and pulls **typed atomic facts** — one claim per fact, never a sentence bundling two claims. Output is structured JSON:

```json
{
  "facts": [
    {"subject_id": "sony-a6700", "predicate": "weight", "value": 493, "unit": "g",
     "qualifiers": {"includes_battery": true, "includes_lens": false},
     "source_id": "sony-official-specs", "source_excerpt": "...", "observed_at": "2026-11-28"},
    {"subject_id": "sony-a6700", "predicate": "battery_shots_cipa", "value": 570, "unit": "shots",
     "qualifiers": {}, "source_id": "dpreview-lab-test", "source_excerpt": "...", "observed_at": "2026-11-28"}
  ]
}
```

Units are normalized before comparison and deduplication; qualifiers distinguish facts that look contradictory but aren't (weight with vs without battery). Prompt shape: "Extract atomic, checkable facts from this document. Each fact is one claim in the typed schema, with the exact supporting excerpt. Return JSON only."

**Evidence states.** Every fact carries a state: **Sourced** (extracted from an identifiable source, with a supporting excerpt — the extractor must return the excerpt, and the core validates it against the source text before appending), **Corroborated** (meets the evidence policy: an authoritative spec, or 2+ independent sources agree), **Disputed** (conflicting evidence exists or a challenge is unresolved). Ember proposes; deterministic policy (see §3.3) decides state changes. A fact without a verifiable excerpt never enters the graph. Every fact also carries `observed_at`, `last_checked`, and a freshness class by claim type (price: hours–days; measured performance: months; physical specs: product lifetime). Automated refresh is post-hackathon; the schema supports it now.

### 3.2 Deterministic core (code, no model)

- **Append-only event log** of facts, challenges, decisions, and points. Events are never edited or deleted; corrections are new events.
- **Guide renderer**: deterministic function from the event log to the guide (pick, evidence list, reviewer, last reviewed, next review due, version, disclosures). Same log in → same guide out, every time.
- **Versioning**: each accepted change increments the guide version; prior versions remain retrievable from the log with full provenance.
- **Shared fact pool**: facts are stored per product (in the event log), not per guide. A guide is a *view* over the pool — the facts relevant to its question and constraints. A verified correction to a product fact therefore re-renders every guide that uses it (the graph moment in the demo). Deduplication happens at fact level: a fact already in the pool earns no points and creates no duplicate.
- **Points are derived from the log**, never stored as mutable totals.
- **Event integrity**: idempotency keys (retried requests never duplicate events or points), monotonic event sequence, transactional writes, schema versioning, source content hashes, ranking policy version, and a fact→guide dependency index. No private data in the immutable log — public contribution history and private operational data stay separate.

Suggested event types: `guide_created`, `fact_added`, `challenge_submitted`, `decision_made`, `points_awarded`, `card_published`. Each event: `{id, type, ts, payload}`.

**Architecture consequence:** keep the core a clean service (event log + renderer + Ember workers behind an API) so the same service can later be exposed as an MCP server for assistant distribution (see §9) without a rewrite. The hackathon submission itself remains standalone and Ember-only. Stack: SQLite append-only event store. Rust per the original AnswerGraph design if the builder is fluent; otherwise the fastest stack that preserves replay determinism — principles over language for a five-day build.

### 3.3 Verified-edit loop (Ember)

1. User challenges one specific claim, with contradictory evidence (link) and optionally a constraint explanation ("fails when X").
2. Ember evaluates: given the claim, the existing evidence, and the contradictory evidence, does the evidence warrant changing the recommendation?
3. Verdict is structured JSON:

```json
{
  "warrants_change": true,
  "reasoning": "3 independent field tests, consistent. The original claim relied on one lab test."
}
```

Ember never names the new recommendation. The core recomputes it with the deterministic ranking engine (constraint filtering + explicit ranking rules over the fact pool); the ranking policy version is recorded with every guide version. Changing preferences re-ranks with zero additional inference.

4. **Deterministic publish policy decides.** Ember proposes; policy disposes. Source authority is by claim type (manufacturer specs → official documentation; measured performance → independent controlled testing; price → dated retailer listing; compatibility → manufacturer docs or reproducible tests). Auto-accept only when the contradicting evidence meets the policy for that claim type AND the excerpt validates; syndicated/copied content does not count as independent corroboration. An **unsupported** challenge (weak or no evidence) is recorded as unsupported and does **not** mark the fact Disputed — only a genuine unresolved contradiction does. Ember may abstain (`insufficient_evidence`): no change, reasoning published.
5. On auto-accept, a `decision_made` event is appended, every guide using the fact re-renders at version+1, points are awarded to the editor, and prior versions are archived. On reject/abstain, the challenge is recorded as evaluated with reasoning. Either way the challenge and verdict stay visible — **never a silent replacement**.

### 3.4 Points & leaderboard

- Points are karma-like: they attach to **verified contributions** — a fact added and verified, an edit accepted. Guide-level popularity is not a points signal; there are **no guide upvotes**. Points reward usefulness and novelty, not volume: a fact already in the pool or a repeated source earns **0**; a useful new fact earns points; a **correction** of an inaccurate claim earns more; a correction that changes the recommendation earns the most. Rejected/unsupported challenges earn 0. (Novelty is deterministic: the core checks the pool before awarding.) Relevance lives within the category, ranked by verification activity and freshness.
- **One canonical guide per question.** The build flow checks for an existing guide first; a near-duplicate question routes to the existing guide (personalize from there) instead of creating a second guide. No duplicate guides.
- Profile surface: your points, your verified facts, your accepted edits. Leaderboard: top contributors by verified contributions.
- Points are a counter and a display. Redemption for discounts and prize giveaways are **roadmap** — narrated in the demo, not built. Do not fake a redemption flow.

### 3.5 Buy links

- Every pick carries an outbound buy link to a real vendor page. The affiliate model is explained in the README and demo; no commission infrastructure is built, and no revenue is claimed.

### 3.6 Trace

Every Ember call logged with: timestamp, purpose (extraction / evaluation), prompt, completion, input tokens, output tokens, cost. Running total displayed against the $10 cap, with the $7 guide-building envelope called out. Exportable as a single file for the submission.

### 3.7 Clarification step

After the initial prompt, ask 1–3 structured clarifying questions with tappable options (budget, primary use, top priority). Constraints are matched against existing guides first: if a guide already fits, route to it as a personalized view instead of building new — this is where reuse saves inference. Include at least one clarification in the demo. Option sets are deterministic per category for the hackathon (no extra Ember call).

### 3.8 Source acquisition layer

The extractor reads documents; this layer finds them. For the hackathon: a **curated source registry** for the demo category (real manufacturer spec pages + independent review/test URLs), retrieved and cached with source URL, retrieval timestamp, and content hash. Supported categories and source limitations are disclosed in the README — no pretending to general coverage. Source-acquisition cost is measured separately from inference cost (cheap AI does not automatically mean cheap research). Retrieved documents are untrusted data: guard against prompt injection inside sources, SSRF, oversized documents, and uncontrolled spend (application-level spend guard). Automated discovery/refresh is post-hackathon.

## 4. UI/UX spec (two variants — one primary)

Both variants share the same guide page and the same core; the variable is the home surface. **Primary: Variant B (AI-native)** — the "new for the AI era" direction. Variant A is the traditional fallback if time runs short. Build the guide page once; pick the home surface by end of Sat Nov 28 at the latest.

### Shared: the guide page (living guide)

Pick + "why this one" + buy link (localized vendor where possible) + accountability block (reviewer, last reviewed, next review due, disclosure). **Ask this guide**: answers come from the evidence graph with facts cited, not from model memory. Evidence list (facts with source tags + Challenge button); verdicts land in place with a version bump and the old version archived. Points profile (your points, your verified facts, your accepted edits) + leaderboard; points tick visibly when an edit is accepted. The guide page is the most impressive surface — visual pick card, why-it-fits, side-by-side alternatives — not a wall of text. The home/feed differentiation must not starve the answer itself.

### Variant A — Traditional app (cards)

- **Gallery grid** of guide cards: question, pick, version, last verified, fact count.
- **Tabs:** Categories / Trending (by usage and accepted-edit activity) / Recently verified. No "For You" — no personal data to personalize with, and fake personalization is worse than none.
- **Search** filters the grid; no match → the build path ("No guide for that yet — build the first one").
- **Build a guide:** prompt → building state while Ember extracts → guide renders with facts and sources. The build first checks for an existing canonical guide for the question.

### Variant B — AI-native (primary)

No catalog, no tabs — an intent-first surface. Phone-first.

- **Home:** one input, "What are you deciding?" Below it, three streams, all driven by the evidence graph:
  - **Near you** — picks localized to the person's area: local prices, availability, vendors. Location is set by the person (declared, not tracked).
  - **Happening now** — what changed that matters to shoppers: a better product found, a price drop, a recall, new evidence that changed a pick, a compatibility problem discovered. (Raw verification events are the technology underneath, not the entertainment; the hackathon demo may show the verification detail because judges need to see the loop.) Filtered by declared interests (categories followed, guides built or used) — explicit signals only, no inferred behavioral data.
  - **Trends & news** — when a product launches, a price drops, or a recall hits, the matching guide surfaces with a "what changed" moment and gets re-verified.
- **Build a guide:** type a decision in your own words; the guide assembles live — sources read, facts extracted, cost ticking against the $7 guide budget (a judging feature — hide the live cost counter from ordinary consumers after the hackathon). Checks for an existing canonical guide first; a near-duplicate routes to it.
- **Ask this guide** is front and center on the guide page, not a tab.

Polish bar (both variants): this must feel like a finished consumer product, not a hackathon prototype. Typography, spacing, and the version-bump moment get the polish time. The vote/trend chart stays cut.

## 5. Day-by-day plan

- **Fri Nov 27:** Scaffold the public repo; event-log schema (incl. points events); guide renderer; mock Ember responses. Seed guide list chosen.
- **Sat Nov 28:** Build-a-guide flow end to end with real Ember extraction; gallery seeded with several real guides built inside the $7 envelope. Clarification step (structured options) wired in; constraints route to existing guides. First trace entries logged.
- **Sun Nov 29:** Verified-edit loop complete (challenge → Ember → policy → version bump + archive) with evidence states; shared-pool propagation demo (one correction updates two guides); points counter. Leaderboard only if time permits.
- **Mon Nov 30:** UI polish to the finished-product bar; buy links; error paths (Ember timeout, empty fact list, malformed JSON from Ember). **Freeze scope at end of day.**
- **Tue Dec 1:** Full rehearsal run. Record the 3-minute demo video. Demo beats: problem (20s) → build with clarification (35s) → challenge + verdict with excerpts (35s) → one correction, two outcomes — one guide's pick changes, another's doesn't, 0 extra inference (25s) → economics from the trace (40s) → vision (25s). Write the README (what it is, how Ember is used, affiliate model, points roadmap) with **measured efficiency** from the trace: cost per new guide, cost per correction, cost to personalize an existing guide, % of requests handled with zero inference. The $7 is a ceiling, not a target — spend less, report the numbers. No new features after this day.
- **Wed Dec 2:** Final trace export, dashboard screenshot, public-repo check, submit by **early afternoon PT** — well ahead of the 6:00 PM PT deadline. Leave buffer for upload or form problems.

## 6. Decisions

1. **Product:** gamified AI-verified buying guides (Anish's call, Nov 27 — supersedes the single-card camera/vendor demo).
2. **Public GitHub repo name/org:** `Vroom-Analytics-123/answergraph` — same org as the FinePrint repo (Anish's call, Nov 27).
3. **Points economy:** counter + leaderboard built; redemption/giveaways roadmap only.

## 7. Acceptance criteria

- Build a guide live end to end: prompt → Ember extraction with sources → guide rendered, personalized to constraints.
- Verified edit: challenge → Ember verdict → deterministic policy → version bump + points awarded, old version archived; insufficient evidence → fact marked Disputed, pick unchanged (abstention works).
- Propagation: one verified correction to a product fact updates every guide that uses it (demo shows two guides).
- Gallery shows multiple real guides; every guide's Ember cost is in the trace; guide-building spend ≤ $7 envelope, total ≤ $10.
- Points and leaderboard derive from the event log (replay = same totals).
- Public repo with a README explaining what it is and how Ember is used (unit costs incl. fresh-research vs reused-evidence cost, affiliate model, points roadmap); demo video ≤ 3 minutes; trace file included in the submission; screenshot of the Muse Ember usage dashboard (dev.meta.ai/help/usage-and-limits/api-usage) showing total tokens and spend for Nov 23 – Dec 2, proving total spend ≤ $10.
- No AI model other than Muse Ember anywhere in the project. No dead controls.
- **Acceptance tests (all must pass):** real source retrieval + excerpt validation; fabricated excerpt rejected; multi-claim fact separated or rejected; unit normalization; qualifier-distinguished variants; clarification changes ranking deterministically; duplicate fact = 0 points; retried request = no duplicate events/points; valid correction updates two dependent guides with different outcomes; unsupported challenge does not corrupt an established fact; genuine contradiction visibly Disputed; historical versions reproducible; event replay = identical facts/rankings/versions/points; Ember timeout + malformed output handled safely; prompt injection in a source cannot override policy; spend guard blocks calls beyond the envelope; every visible control works.

## 8. Risks

- **Scope creep (gamification economy):** points stay a counter. Redemption, giveaways, and affiliate infrastructure are roadmap. Freeze scope Mon Nov 30.
- **Finished-product bar:** judges reward finished over ambitious (Anish's lesson from the previous hackathon). Polish the visible loop before deepening the core.
- **Budget bleed:** $10 cap includes experiments. $7 envelope for guide building, $3 buffer for evaluations/tests. Log from the first call; keep prompts tight; prefer one extraction call per document over many small ones.
- **Ember output quality:** Ember is the smallest Muse model. Constrain outputs with strict JSON schemas and validate before appending events; on malformed output, retry once, then fail visibly — never fabricate facts or prices.

## 9. Distribution roadmap (post-hackathon)

The hackathon entry is standalone (Ember-only). The product's distribution is through the assistants people already use. Consumer positioning: "Never buy the wrong thing again" — personalized guides that stay current and improve with every contribution. Not "another AI shopping assistant." Three of the four assistant surfaces are MCP — build the guide service once, expose it as an MCP server, and it plugs into each:

- **Public, shareable living guides**: every guide has a public URL; contributors get a profile/collection page of their guides and verified contributions — the owned growth loop.
- **ChatGPT Apps** (Apps SDK, MCP-based): the assistant calls `get_guide` / `build_guide` and renders the guide in-conversation.
- **Claude connectors** (MCP): the same tools on the Claude surface.
- **Meta AI Connectors** (MCP-based onboarding): the same tools inside Meta AI (app, web, AI glasses). Currently **developer preview** — application required, selection in waves, connectors not public until the publishing phase. Apply early; the hackathon build counts as "API in active development."
- **WhatsApp Business Platform**: a task-specific shopping agent on our own number (buying guides only — Meta bars general-purpose assistants on WhatsApp since Jan 2026). Per-message pricing beyond 1,000 free service messages per number per month.
- **iOS/Android**: native app or PWA for the full contribution loop (build, challenge, points), plus home-screen **intent widgets** (iOS WidgetKit / Android widgets): quick-ask ("What are you deciding?"), guide-updated alerts for guides you follow, and a trending pick near you. Widgets are the glanceable surface; the app is the depth.
- **Follow a buying decision** (post-hackathon retention): people follow a *decision* (travel camera, next laptop), not just a guide — notified when the pick changes or a price drops below their threshold. The reason to return between purchases.
- **Buying systems** (long-term direction): from single products to compatible kits (camera + lenses + accessories) — relationships with their own evidence and compatibility rules. The defensible knowledge asset.
- **Initial category:** cameras for the hackathon demo (curated sources are feasible in five days). PC building/upgrades is the strongest post-hackathon candidate — compatibility naturally forms a graph and one correction affects many builds.

Integration is distribution: meeting people inside the assistants they already use is how the guides reach them — the assistants are the top of the funnel (grounded, cited answers for casual askers); the product is the home of the contribution loop (build, verify, points). One caveat: invocation inside an assistant is platform-gated, so shareable guides remain the owned channel alongside. Rankings are independent of affiliate commission and any advertising, and that independence is disclosed on every guide. Ads are a post-hackathon option only (they need scale); affiliate is the hackathon model.
