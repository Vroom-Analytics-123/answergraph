import { existsSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { counts, currentReports, git, readJson } from './reports.ts';
import type { SuiteReport } from './reports.ts';

const repository = 'https://github.com/vroom-analytics-123/answergraph';
const cell = (value: string) => value.replaceAll('|', '\\|').replaceAll('\n', ' ');

export function renderEvidence(input: { story: string; sha: string; changedFiles: string[]; reports: SuiteReport[]; red?: { sha: string; output: string }; exception?: { kind: string; reason: string } }): string {
  const { story, sha, changedFiles, reports, red, exception } = input;
  const cases = reports.flatMap(report => report.tests.filter(test => changedFiles.includes(test.file)).map(test => `| ${cell(test.file)} | ${cell(test.name)}${test.variant ? ` [${cell(test.variant)}]` : ''} | ${test.status} | ${sha} |`));
  return `## Story\n\nStory ${story}\n\n## Demo\n\n![Story ${story} demo](${repository}/blob/${sha}/docs/demos/${story}.gif?raw=true)\n\n## Tests written or affected\n\nAll executed cases in new or modified test files are included (including unchanged cases in those files).\n\n| File | Test | Result | Tested SHA |\n| --- | --- | --- | --- |\n${cases.join('\n')}\n\n## Full suite\n\n${reports.map(report => `- ${report.suite}: \`${report.command}\` — exit ${report.exitCode}; ${counts(report.tests)}; ${(report.durationMs / 1000).toFixed(2)}s; SHA ${report.sha}`).join('\n')}\n\n## Red proof or exception\n\n${red ? `Red commit: ${repository}/commit/${red.sha}\n\n\`\`\`text\n${red.output.trim()}\n\`\`\`` : 'no [red] commit'}${exception ? `\n\n${exception.kind} exception: ${exception.reason}` : ''}\n\nGreen candidate: ${repository}/commit/${sha}\n\n## Ember spend delta\n\n0 real calls, $0.00. No provider implementation exists in story 1.1.\n\n## Skipped / not checked / risks\n\n- Skipped and TODO cases above are not passes. Cargo currently has zero domain tests; later stories add them.\n- CI status and human GIF inspection are not inferred from local results; attach the run/artifact links and inspection note before opening a PR.\n- These are scaffold/tooling checks, not validation of later product features.\n`;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const story = process.argv[2];
    if (!/^\d+\.\d+$/.test(story ?? '')) throw new Error('Usage: pnpm pr:evidence <story>');
    if (!existsSync(`.tdd/${story}.json`)) throw new Error('no [red] commit or no-new-behavior exception declaration');
    const manifest = readJson(`.tdd/${story}.json`);
    const reports = currentReports(false);
    const changedFiles = git('diff', '--name-only', '--diff-filter=ACMR', manifest.base, 'HEAD').split('\n');
    for (const file of changedFiles.filter(file => /(?:\.test\.ts|\.e2e\.ts)$/.test(file) || (file.endsWith('.rs') && /#\[(?:test|tokio::test)\]|proptest!/.test(readFileSync(file, 'utf8'))))) {
      if (!reports.some(report => report.tests.some(test => test.file === file))) throw new Error(`No executed test identifiers reported for changed test file ${file}.`);
    }
    if (!existsSync(`docs/demos/${story}.gif`)) throw new Error('Generate and inspect the story GIF first.');
    const proof = existsSync(`.reports/${story}/red.json`) ? readJson(`.reports/${story}/red.json`) : undefined;
    const sha = git('rev-parse', 'HEAD');
    if (!proof || proof.head !== sha) throw new Error('Run red-check at the candidate SHA first.');
    const failure = proof.reports?.flatMap((report: SuiteReport) => report.tests).find((test: any) => test.status === 'failed')?.error
      ?? JSON.stringify(proof.reports?.flatMap((report: SuiteReport) => report.diagnostics ?? [])[0] ?? '');
    const excerpt = `${proof.summary}\n\nFailing run excerpt:\n${failure?.split('\n').slice(0, 12).join('\n')}`;
    console.log(renderEvidence({ story, sha, changedFiles, reports, red: proof.red ? { sha: proof.red, output: excerpt } : undefined, exception: manifest.exception }));
    if (reports.some(report => report.exitCode)) process.exitCode = 1;
  } catch (error) { console.error(error instanceof Error ? error.message : error); process.exitCode = 1; }
}
