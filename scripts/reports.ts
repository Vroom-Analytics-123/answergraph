import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { isAbsolute, relative, resolve } from 'node:path';

export type TestCase = { file: string; name: string; status: string; variant?: string; error?: string };
export type Diagnostic = { file: string; code: string | null; message: string };
export type SuiteReport = { suite: string; sha: string; dirty: boolean; command: string; exitCode: number; durationMs: number; tests: TestCase[]; diagnostics?: Diagnostic[] };
export const git = (...args: string[]) => execFileSync('git', args, { encoding: 'utf8' }).trim();
export const readJson = (file: string) => JSON.parse(readFileSync(file, 'utf8'));
export const counts = (tests: TestCase[]) => ['passed', 'failed', 'skipped', 'todo'].map(status => `${tests.filter(test => test.status === status).length} ${status}`).join(', ');

export function currentReports(green = true, suites = ['cargo', 'node', 'e2e']): SuiteReport[] {
  const sha = git('rev-parse', 'HEAD');
  if (git('status', '--porcelain')) throw new Error('Commit the candidate before collecting exact-SHA evidence.');
  return suites.map(suite => {
    const report = readJson(`.reports/current/${suite}.json`) as SuiteReport;
    if (report.suite !== suite || report.sha !== sha || report.dirty || !Array.isArray(report.tests)) throw new Error(`Stale or dirty ${suite} report; rerun the head suite at ${sha}.`);
    if (green && (report.exitCode !== 0 || report.tests.some(test => test.status === 'failed') || report.diagnostics?.length)) throw new Error(`A green head suite is required: ${suite} failed.`);
    return report;
  });
}

export function parseCargo(output: string, sources: { file: string; source: string }[]): TestCase[] {
  const summaries = [...output.matchAll(/test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;/g)];
  if (!summaries.length) throw new Error('Unrecognized stable cargo summary format.');
  const tests = [...output.matchAll(/^test (.+) \.\.\. (ok|FAILED|ignored)(?:[^\n]*)$/gm)].map(([, name, result]) => {
    const symbol = name.split('::').at(-1)!;
    const candidates = sources.filter(({ file, source }) => name.startsWith(`${file} - `) || new RegExp(`\\bfn\\s+${symbol.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\b`).test(source));
    if (candidates.length !== 1) throw new Error(`Cannot identify a unique source file for Rust test ${name}.`);
    const error = result === 'FAILED' ? output.split(`---- ${name} stdout ----`)[1]?.split(/\n---- .* stdout ----|\nfailures:\n/)[0] : undefined;
    return { file: candidates[0].file, name, status: result === 'ok' ? 'passed' : result === 'ignored' ? 'skipped' : 'failed', error };
  });
  const expected = summaries.reduce((sum, match) => sum + Number(match[1]) + Number(match[2]) + Number(match[3]), 0);
  if (tests.length !== expected) throw new Error(`Missing Rust test identifiers: count ${tests.length}, summary ${expected}.`);
  return tests;
}

export function parsePlaywright(report: any): TestCase[] {
  const tests: TestCase[] = [];
  function visit(suites: any[], inheritedFile = '', parents: string[] = []) {
    for (const suite of suites) {
      let file = suite.file ?? inheritedFile;
      if (report.config?.rootDir && !isAbsolute(file)) file = resolve(report.config.rootDir, file);
      if (isAbsolute(file)) file = relative(process.cwd(), file);
      const names = suite.file ? parents : [...parents, suite.title].filter(Boolean);
      for (const spec of suite.specs ?? []) for (const test of spec.tests) {
        const last = test.results.at(-1);
        const status = test.status === 'skipped' ? 'skipped' : test.status === 'expected' && last?.status === 'passed' ? 'passed' : 'failed';
        tests.push({ file, name: [...names, spec.title].join(' > '), variant: test.projectName, status, error: last?.error?.message });
      }
      visit(suite.suites ?? [], file, names);
    }
  }
  visit(report.suites ?? []);
  return tests;
}

/** The story a CI run checks: `story/<ref>` on every branch; `main` is a merge target with no single story. */
export function storyFor(input: { source: 'branch'; branch: string; event: string } | { source: 'input'; value: string }): string | null {
  if (input.source === 'input') {
    if (!/^\d+\.\d+$/.test(input.value)) throw new Error(`STORY must be a story ref like 1.2, got ${input.value}`);
    return input.value;
  }
  return /^story\/(\d+\.\d+)$/.exec(input.branch)?.[1] ?? null;
}
