import { existsSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { counts, currentReports, git, readJson } from './reports.ts';
import type { SuiteReport } from './reports.ts';

const repository = 'https://github.com/vroom-analytics-123/answergraph';
const cell = (value: string) => value.replaceAll('|', '\\|').replaceAll('\n', ' ');

/** Accessor batches may only be reported as green when every selected test ran and passed. */
export function assertBatchPassed(reports: SuiteReport[]): void {
  const tests = reports.flatMap(report => report.tests);
  if (!tests.length) throw new Error('Accessor batch reported no executed tests.');
  const bad = tests.filter(test => test.status !== 'passed');
  if (bad.length) throw new Error(`Accessor batch is not green: ${bad.map(test => `${test.name} (${test.status})`).join(', ')}`);
}

// A story keeps its own wording; the template names what was actually run instead of scaffold boilerplate.
export const STORY_NOTES: Record<string, { spend: string; skipped: string }> = {
  '3.1': {
    spend: '0 real calls, $0.00. Story 3.1 is the deterministic clarification engine: the core has no provider dependency and the route never calls Ember.',
    skipped: [
      '- Priority is recognized only from unambiguous phrases (low light, image quality, video quality, portability/portable/lightweight); loose wording such as "small" or "light" does not set it and the question is still asked.',
      '- Budgets accept only "$" or a usd/dollars suffix, with "k" as the only scale; other currencies and written-out magnitudes are not parsed. Representable but absurd magnitudes are kept as stated rather than capped.',
      '- Zero-Ember-call evidence here is structural (the core links no provider) plus repeated-resolution equality; a runtime call counter arrives with the 3.5 browser flow.',
      '- No UI, browser flow or live provider call in this story; `coverage_note` is a static English sentence that 3.5 may reword.',
      '- CI status and human GIF inspection are not inferred from local results; attach the run/artifact links and the inspection note before opening the PR.',
    ].join('\n'),
  },
  '1.2': {
    spend: '0 real calls, $0.00. Story 1.2 is the event store only; it has no provider client and never calls Ember.',
    skipped: [
      '- Fixtures cover the registered v1 event types this story produces (snapshot_retrieved, claim_observed, evidence_linked, claim_assertion_reverted, guide_created, points_awarded, points_revoked). The remaining AD-2 types are registered by the story that produces them.',
      '- SQLite runs in WAL mode with a single writer connection per store; multi-process writers are tested at 8 threads on one file, not against network storage.',
      '- CI status and human GIF inspection are not inferred from local results; attach the run/artifact links and the inspection note before opening the PR.',
    ].join('\n'),
  },
  '2.1': {
    spend: '0 real calls, $0.00. Story 2.1 has no provider client and never calls Ember; no live source acquisition was performed because the human sanity-check gate is open.',
    skipped: [
      '- The human sanity-check gate for the curated URLs, rights and correction scenario is still open. Every Registry::proposed entry is Review::Proposed with Rights::Unknown, so the retriever returns PendingReview and no live acquisition happens; the correction scenario is proposed metadata only (a dated offer update, not a spec contradiction).',
      '- The proposed registry URLs are unverified proposals, not live-checked sources. Coverage gaps are explicit per camera; no coverage is invented.',
      '- The gated live retriever test is ignored and was not run. It requires approved URLs, rights and network access.',
      '- Full text is cached privately only for snapshot_ok. excerpt_only text stays in memory and writes no full document to disk; unknown rights are refused before any network call. No source content is redistributed.',
      '- HTML text extraction is a small tag/entity stripper, not a full DOM parser. The robots parser supports * and $ but not crawl-delay or sitemaps.',
      '- DNS is validated once per hop and the production transport pins the validated address; the offline tests use a local fixture server and a scripted resolver.',
      '- Review follow-ups are covered: the transport disables environment/system proxies (`.no_proxy`) with an isolated subprocess regression, robots.txt honors specific-group precedence, consecutive user agents and query strings, and a later retrieval of unchanged content appends a new snapshot_retrieved revision instead of reusing the first idempotency key.',
      '- Robots comments are ignored without ending the current group, so the common `User-agent: *` / comment / `Disallow:` shape still restricts the path. The fixture server detaches per-connection handlers and bounds socket reads/writes; the proxy child has a 30s bound, so a stuck fixture fails the regression instead of hanging the suite.',
      '- CI status and human GIF inspection are not inferred from local results; attach the run/artifact links and the inspection note before opening the PR.',
    ].join('\n'),
  },
  '3.2': {
    spend: '0 real calls, $0.00. Story 3.2 is the deterministic ranking engine: the core has no provider dependency and rank never calls Ember.',
    skipped: [
      '- ranking@1 scores one predicate per criterion (IBIS stops for low light, sensor megapixels for image quality, 4K fps for video quality). That is a fixed proxy, not a measured low-light, dynamic-range or image-quality result, and the module says so.',
      '- Ranking reads AD-3 selected assertions: the value comes from the assertion\'s claim id, or from the explicit `last_accepted` claim when it is disputed. Observation time never selects a claim, so the evidence policy owns that decision; a policy that omits `last_accepted` leaves the scope unknown.',
      '- Comparison scopes are per predicate. ranking@1 defaults to the documented body weight (battery included, lens excluded) and to the unqualified scope for other predicates; a guide whose sources declare a measurement standard must pin it with `RankingRequest::with_scope`. Different standards and with/without-battery or lens weights are never merged.',
      '- The weight hard limit is a caller-supplied input; the clarification engine does not ask for it yet, so a later guide story must pass it explicitly. Unknown hard attributes exclude.',
      '- ranking@1 has no API route, renderer or UI in this story: the candidate set, scopes, weights, cutoff, coverage and best-among-evaluated explanation are returned by the core for the renderer and guide page.',
      '- The zero-Ember-call evidence is structural (the core links no provider) plus repeated-ranking equality; a runtime call counter arrives with the browser flow.',
      '- The committed GIF was recorded at a9c89a8 before the final origin/main integration; it shows cargo 88, node 23 and e2e 2 (113 passed), which are the same totals at the PR head, and the head evidence is in the PR table and CI artifact rather than re-recorded into the GIF.',
      '- CI status and human GIF inspection are not inferred from local results; attach the run/artifact links and the inspection note before opening the PR.',
    ].join('\n'),
  },
  '2.2': {
    spend: '0 real calls, $0.00. Story 2.2 is the deterministic fact schema, camera vocabulary and normalizer; it has no provider client and never calls Ember.',
    skipped: [
      '- The fact schema is structural: Fact::validate enforces the per-predicate value type, unit and qualifier scope after parsing, so 2.4 must validate every proposal.',
      '- Timestamp parsing accepts UTC date/date-time only, and variant ids are ASCII-only; both are documented shortcuts.',
      '- Offer::new validates records, but a deserialized or field-constructed Offer must call validate() before use; the 2.4 payload decoder owns that path.',
      '- CIPA battery life is Measured/Months(6); story 2.5 decides whether manufacturer CIPA figures need a Spec authority rule.',
      '- CI status and human GIF inspection are not inferred from local results; attach the run/artifact links and the inspection note before opening the PR.',
    ].join('\n'),
  },
  '2.3': {
    spend: '0 real calls, $0.00. Story 2.3 is the deterministic excerpt validator; it has no provider client and never calls Ember.',
    skipped: [
      '- Excerpt presence is not truth verification: validation proves the text occurs at a locator and carries the value. Claim-type authority, independence and the evidence state remain story 2.5\'s policy.',
      '- Subject identity is bounded and derived, not a model catalog: the variant id supplies the brand and its model designators (digit-bearing tokens, or the last token for ids such as `nikon-zf`), a closed camera-brand list catches another brand\'s page, and a different model of the same brand is rejected. `attribution` is `Confirmed` only when the excerpt names the subject\'s model, `BrandOnly` when it names only the brand, and `NotStated` when it names neither; provenance never reports a brand-only match as model confirmation.',
      '- The same rule rejects an excerpt that names the subject\'s brand plus any other model-like token, including accessory codes such as `NP-FZ100`. An extractor that proposes such a row must include the camera model in the excerpt.',
      '- Predicate context is row-scoped on the excerpt\'s own line breaks: a matched number whose row names another predicate\'s label (for example a 4K video frame rate for a continuous-shooting fact) is rejected as `WrongPredicateContext`, and an unlabelled row stays accepted. A table that puts two predicates on one row can still pass a value that belongs to the other label.',
      '- Qualifier checks remain bounded to battery, lens and measurement-standard phrases, and an excerpt that states no scope is accepted as far as provenance is concerned.',
      '- An excerpt that names two models or states both battery scopes is rejected because the value cannot be attributed to the fact, even when one of them matches.',
      '- Value matching understands the closed camera unit aliases and US-style grouped numbers. Other spellings such as "1 234 g" are not parsed and report a value miss.',
      '- Boolean evidence has a phrase table only for weather_sealed, the vocabulary\'s only boolean predicate; a future boolean predicate reports a value miss until its phrases are added.',
      '- No retriever, registry, extraction worker, evidence-state policy, UI or browser flow in this story. Story 2.4 consumes validate_excerpt and maps its errors to drop or quarantine reasons.',
      '- CI status and human GIF inspection are not inferred from local results; attach the run/artifact links and the inspection note before opening the PR.',
    ].join('\n'),
  },
};

export function renderEvidence(input: { story: string; sha: string; changedFiles: string[]; reports: SuiteReport[]; red?: { sha: string; output: string }; exception?: { kind: string; reason: string } }): string {
  const { story, sha, changedFiles, reports, red, exception } = input;
  const notes = STORY_NOTES[story] ?? { spend: 'Fill in the spend delta for this story.', skipped: '- List what was skipped or not checked.' };
  const cases = reports.flatMap(report => report.tests.filter(test => changedFiles.includes(test.file)).map(test => `| ${cell(test.file)} | ${cell(test.name)}${test.variant ? ` [${cell(test.variant)}]` : ''} | ${test.status} | ${sha} |`));
  return `## Story\n\nStory ${story}\n\n## Demo\n\n![Story ${story} demo](${repository}/blob/${sha}/docs/demos/${story}.gif?raw=true)\n\n## Tests written or affected\n\nAll executed cases in new or modified test files are included (including unchanged cases in those files).\n\n| File | Test | Result | Tested SHA |\n| --- | --- | --- | --- |\n${cases.join('\n')}\n\n## Full suite\n\n${reports.map(report => `- ${report.suite}: \`${report.command}\` — exit ${report.exitCode}; ${counts(report.tests)}; ${(report.durationMs / 1000).toFixed(2)}s; SHA ${report.sha}`).join('\n')}\n\n## Red proof or exception\n\n${red ? `Red commit: ${repository}/commit/${red.sha}\n\n\`\`\`text\n${red.output.trim()}\n\`\`\`` : 'no [red] commit'}${exception ? `\n\n${exception.kind} exception: ${exception.reason}` : ''}\n\nGreen candidate: ${repository}/commit/${sha}\n\n## Ember spend delta\n\n${notes.spend}\n\n## Skipped / not checked / risks\n\n- Skipped and TODO cases above are not passes.\n${notes.skipped}\n`;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const story = process.argv[2];
    if (!/^\d+\.\d+$/.test(story ?? '')) throw new Error('Usage: pnpm pr:evidence <story>');
    if (!existsSync(`.tdd/${story}.json`)) throw new Error('no [red] commit or no-new-behavior exception declaration');
    const manifest = readJson(`.tdd/${story}.json`);
    // Every input (reports, proof, diff, GIF) comes from this clean HEAD; stale reports are rejected.
    const reports = currentReports(false);
    const changedFiles = git('diff', '--name-only', '--diff-filter=ACMR', manifest.diff_base ?? manifest.base, 'HEAD').split('\n');
    for (const file of changedFiles.filter(file => /(?:\.test\.ts|\.e2e\.ts)$/.test(file) || (file.endsWith('.rs') && /#\[(?:test|tokio::test)\]|proptest!/.test(readFileSync(file, 'utf8'))))) {
      if (!reports.some(report => report.tests.some(test => test.file === file))) throw new Error(`No executed test identifiers reported for changed test file ${file}.`);
    }
    if (!existsSync(`docs/demos/${story}.gif`)) throw new Error('Generate and inspect the story GIF first.');
    const sha = git('rev-parse', 'HEAD');
    const proof = existsSync(`.reports/${story}/red.json`) ? readJson(`.reports/${story}/red.json`) : undefined;
    if (!proof || proof.head !== sha) throw new Error('Run red-check at the candidate SHA first.');
    const failure = proof.reports?.flatMap((report: SuiteReport) => report.tests).find((test: any) => test.status === 'failed')?.error
      ?? JSON.stringify(proof.reports?.flatMap((report: SuiteReport) => report.diagnostics ?? [])[0] ?? '');
    const excerpt = `${proof.summary}\n\nFailing run excerpt:\n${failure?.split('\n').slice(0, 12).join('\n')}`;
    console.log(renderEvidence({ story, sha, changedFiles, reports, red: proof.red ? { sha: proof.red, output: excerpt } : undefined, exception: manifest.exception }));
    if (reports.some(report => report.exitCode)) process.exitCode = 1;
  } catch (error) { console.error(error instanceof Error ? error.message : error); process.exitCode = 1; }
}
