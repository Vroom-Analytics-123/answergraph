import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { currentReports, git, readJson } from './reports.ts';
import type { Diagnostic, SuiteReport, TestCase } from './reports.ts';

const matchesDiagnostic = (declared: any, diagnostic: Diagnostic) => declared.suite === 'cargo' && declared.failure.kind === 'missing-api' && ['E0425', 'E0432', 'E0433', 'E0599'].includes(declared.failure.code) && diagnostic.file === declared.file && diagnostic.code === declared.failure.code && diagnostic.message.includes(`\`${declared.failure.api}\``);

export function checkRed(story: string) {
  if (!/^\d+\.\d+$/.test(story)) throw new Error('Usage: pnpm red:check <story>');
  const manifest = readJson(`.tdd/${story}.json`);
  const head = git('rev-parse', 'HEAD');
  const reports = currentReports();
  mkdirSync(`.reports/${story}`, { recursive: true });
  if (manifest.exception) {
    const { kind, reason } = manifest.exception;
    if (!['documentation', 'refactor', 'infrastructure', 'live-validation'].includes(kind) || !reason?.trim()) throw new Error('A no-new-behavior exception needs a concrete reason and recognized kind.');
    const summary = `${kind} exception: ${reason}; all head suites green at ${head}.`;
    writeFileSync(`.reports/${story}/red.json`, JSON.stringify({ head, exception: manifest.exception, summary }, null, 2));
    console.log(summary);
    return;
  }
  if (!manifest.red) throw new Error('no [red] commit');
  if (!Array.isArray(manifest.cases) || !manifest.cases.length) throw new Error('Declare the red case identifiers and expected failures.');
  execFileSync('git', ['merge-base', '--is-ancestor', manifest.base, manifest.red]);
  execFileSync('git', ['merge-base', '--is-ancestor', manifest.red, head]);
  if (!git('show', '-s', '--format=%s', manifest.red).includes('[red]')) throw new Error('The declared red revision is not a [red] commit.');
  const command: string[] = manifest.command;
  if (!Array.isArray(command) || !command.length || command.some(part => typeof part !== 'string')) throw new Error('Declare a runner command as an argument array.');
  const temporary = realpathSync(mkdtempSync(join(tmpdir(), 'answergraph-red-')));
  const checkout = join(temporary, 'checkout');
  let added = false;
  try {
    execFileSync('git', ['worktree', 'add', '--detach', checkout, manifest.red], { stdio: 'pipe' });
    added = true;
    const result = spawnSync(command[0] === 'node' ? process.execPath : command[0], command.slice(1), { cwd: checkout, encoding: 'utf8', maxBuffer: 32 * 1024 * 1024, timeout: 120_000, env: { ...process.env, EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0' } });
    const output = (result.stdout ?? '') + (result.stderr ?? '');
    writeFileSync(`.reports/${story}/red.txt`, output);
    if (result.error || result.status === null) throw new Error(`Red runner infrastructure failure: ${result.error?.message ?? result.signal}`);
    if (result.status === 0) throw new Error('Declared red tests already pass; they did not fail.');
    const redReports: SuiteReport[] = [...new Set<string>(manifest.cases.map((test: any) => test.suite))].map(suite => {
      // A filtered run names its report <suite>-filtered.json; a full run names it <suite>.json.
      // Cargo drops a bare trailing `cargo` filter, so only name filters count.
      const cargoFiltered = command.includes('--') && command.slice(command.indexOf('--') + 1).some((part: string) => !part.startsWith('--'));
      const filtered = command.length > 2 && (suite === 'node' || cargoFiltered) ? '-filtered' : '';
      const path = join(checkout, '.reports/current', `${suite}${filtered}.json`);
      if (!existsSync(path)) throw new Error(`Red runner produced no ${suite} report: infrastructure or unrelated build failure.`);
      const report = readJson(path);
      if (report.sha !== manifest.red || report.dirty) throw new Error('Red report is not attributable to the clean red SHA.');
      return report;
    });
    for (const report of redReports) for (const test of report.tests) {
      if (test.status === 'failed' && !manifest.cases.some((declared: any) => declared.suite === report.suite && declared.file === test.file && declared.name === test.name)) throw new Error(`Undeclared or unrelated failure at red: ${test.name}`);
    }
    for (const report of redReports) for (const diagnostic of report.diagnostics ?? []) {
      if (!manifest.cases.some((declared: any) => matchesDiagnostic(declared, diagnostic))) throw new Error(`Unrelated or undeclared compiler failure: ${diagnostic.message}`);
    }
    for (const declared of manifest.cases) {
      const matches = (test: TestCase) => test.file === declared.file && test.name === declared.name;
      const greenCase = reports.find(report => report.suite === declared.suite)?.tests.filter(matches);
      if (greenCase?.length !== 1 || greenCase[0].status !== 'passed') throw new Error(`Declared case is not passed at head: ${declared.name}`);
      const redReport = redReports.find(report => report.suite === declared.suite);
      if (redReport?.exitCode !== 0 && redReport?.diagnostics?.some(diagnostic => matchesDiagnostic(declared, diagnostic))) continue;
      const redCase = redReport?.tests.filter(matches);
      if (redCase?.length !== 1 || redCase[0].status !== 'failed') throw new Error(`Declared case did not fail at red: ${declared.name}`);
      const error = redCase[0].error ?? '';
      const expected = declared.failure;
      const assertion = expected.kind === 'assertion' && /ERR_ASSERTION|AssertionError|assertion[^]*failed/.test(error);
      const missing = expected.kind === 'missing-api' && typeof expected.api === 'string' && /ERR_MODULE_NOT_FOUND/.test(error) && error.includes(`Cannot find module '${join(checkout, expected.api)}'`);
      if (!assertion && !missing) throw new Error(`Not the declared failure (infrastructure or unrelated error): ${declared.name}\n${error}`);
    }
    const summary = `Verified red ${manifest.red}: ${manifest.cases.length} declared cases failed for their stated reason and passed at head ${head}. Runner exit ${result.status}. Full output: .reports/${story}/red.txt`;
    writeFileSync(`.reports/${story}/red.json`, JSON.stringify({ red: manifest.red, head, summary, command, cases: manifest.cases, reports: redReports }, null, 2));
    console.log(summary);
  } finally {
    if (added) execFileSync('git', ['worktree', 'remove', '--force', checkout], { stdio: 'pipe' });
    rmSync(temporary, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { checkRed(process.argv[2] ?? ''); }
  catch (error) { console.error(error instanceof Error ? error.message : error); process.exitCode = 1; }
}
