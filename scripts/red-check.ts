import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { currentReports, git, readJson, runnerInvocation } from './reports.ts';
import type { Diagnostic, SuiteReport, TestCase } from './reports.ts';

/**
 * A diagnostic proves a declared missing API only when it is the declared error, in the declared
 * file, and names the declared path: either as an unresolved import or as rustc's "cannot find
 * `name` in `path`" for the same missing module. Nothing else matches.
 */
export function matchesDiagnostic(declared: any, diagnostic: Diagnostic): boolean {
  if (declared.suite !== 'cargo' || declared.failure.kind !== 'missing-api') return false;
  if (diagnostic.file !== declared.file) return false;
  // One target can reference multiple missing modules, each with an explicitly declared error.
  return [declared.failure, ...(declared.failure.diagnostics ?? [])].some(({ code, api }) => {
    if (!['E0425', 'E0432', 'E0433', 'E0599'].includes(code) || diagnostic.code !== code || typeof api !== 'string') return false;
    const parent = api.split('::').slice(0, -1).join('::');
    const name = api.split('::').at(-1);
    return diagnostic.message.includes(`\`${api}\``) || Boolean(parent && name && diagnostic.message.includes(`\`${name}\` in \`${parent}\``));
  });
}

export function integrationTarget(file: string): { manifestPath: string; testName: string } {
  const match = /^crates\/([^/]+)\/tests\/([^/]+)\.rs$/.exec(file);
  if (!match) throw new Error(`Cannot derive a cargo test target from ${file}; expected crates/<crate>/tests/<name>.rs`);
  return { manifestPath: `crates/${match[1]}/Cargo.toml`, testName: match[2] };
}

type SupplementaryRun = { file: string; command: string; sha: string; dirty: boolean; exitCode: number; diagnostics: Diagnostic[] };

// A workspace compile can stop before every integration-test target is reported.
// Compile only the missing target, in the clean red checkout, and keep its diagnostics.
function supplementaryTarget(checkout: string, file: string, red: string): SupplementaryRun {
  const { manifestPath, testName } = integrationTarget(file);
  const packageDir = manifestPath.slice(0, -'/Cargo.toml'.length);
  const command = ['test', '--manifest-path', manifestPath, '--test', testName, '--no-run', '--locked', '--message-format=json'];
  const result = spawnSync('cargo', command, { cwd: checkout, encoding: 'utf8', maxBuffer: 32 * 1024 * 1024, timeout: 120_000, env: { ...process.env, EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0' } });
  if (result.error || result.status === null) throw new Error(`Supplementary target run failed: ${result.error?.message ?? result.signal}`);
  const sha = execFileSync("git", ["rev-parse", "HEAD"], { cwd: checkout, encoding: "utf8" }).trim();
  // The manifest may name the red by an abbreviated SHA; compare the commits, not the spellings.
  const expected = execFileSync("git", ["rev-parse", `${red}^{commit}`], { cwd: checkout, encoding: "utf8" }).trim();
  const dirty = Boolean(execFileSync('git', ['status', '--porcelain'], { cwd: checkout, encoding: 'utf8' }).trim());
  if (sha !== expected || dirty) throw new Error('Supplementary target run is not attributable to the clean red SHA.');
  const diagnostics = parseDiagnostics(result.stdout ?? '', checkout, packageDir);
  if (result.status !== 0 && !diagnostics.length) throw new Error(`Supplementary target ${file} failed without a declared missing-API diagnostic.`);
  return { file, command: `cargo ${command.join(' ')}`, sha, dirty, exitCode: result.status, diagnostics };
}

function parseDiagnostics(stdout: string, checkout: string, packageDir: string): Diagnostic[] {
  return stdout.split('\n').flatMap(line => {
    try {
      const item = JSON.parse(line);
      if (item.reason !== 'compiler-message' || item.message.level !== 'error') return [];
      const spans = item.message.spans.filter((span: any) => span.is_primary);
      return (spans.length ? spans : [{ file_name: '' }]).map((span: any) => ({
        file: normalizeFile(span.file_name, checkout, packageDir),
        code: item.message.code?.code ?? null,
        message: item.message.message,
      }));
    } catch { return []; }
  });
}

function normalizeFile(file: string, checkout: string, packageDir: string): string {
  if (!file) return file;
  const path = isAbsolute(file) ? relative(checkout, file) : file;
  return path.startsWith('crates/') ? path : `${packageDir}/${path}`;
}

/**
 * A case failed by its own assertion. Only the standard test harness's assertion failures count:
 * `assert!`, `assert_eq!`, `assert_ne!` and a panic carrying an assertion message. A generic
 * `panic!("boom")` is a broken test, not the behavior it was meant to specify.
 */
export function assertionFailure(kind: string, body: string, source?: { file: string; text: string }): boolean {
  if (kind !== 'assertion') return false;
  if (/unrelated|ENOENT|ENOTFOUND/.test(body)) return false;
  // Rust's assert! with a custom message omits the assertion prefix; verify the reported macro
  // in the clean red source instead of trusting arbitrary panic text.
  const location = /panicked at ([^\n]+):(\d+):(\d+):/.exec(body);
  if (location && source) {
    if (location[1] !== source.file) return false;
    const line = source.text.split('\n')[Number(location[2]) - 1] ?? '';
    return /^(?:(?:std|core)::)?assert(?:_eq|_ne)?!\s*[([{]/.test(line.slice(Number(location[3]) - 1));
  }
  return /assertion (`[^`]*` )?failed/.test(body) || /assert_eq|assert_ne|assertion[^\n]*failed/.test(body);
}

/**
 * A declared `cargo` command that names one package (`cargo test -p <package> ...`) is replayed
 * directly: its exit status and the declared cases' own results are checked, and no report file is
 * required, because a package's tests may share one target that the report runner cannot split.
 */
export function packageReplay(command: string[]): { package: string; args: string[] } | null {
  if (command[0] !== 'cargo' || command[1] !== 'test' || command[2] !== '-p' || !command[3]) return null;
  if (!/^[a-z0-9-]+$/.test(command[3])) throw new Error(`Not a package name: ${command[3]}`);
  // Everything after the package is a cargo flag or a name filter; the manifest carries the
  // cases, so a bare argument here is almost always a mistyped command and is refused.
  const args = command.slice(4);
  const stray = args.filter((arg, index) => !arg.startsWith('-') && args[index - 1] !== '--' && !args.slice(0, index).includes('--'));
  if (stray.length) throw new Error(`Package replay arguments must be cargo flags, not ${stray.join(', ')}.`);
  return { package: command[3], args };
}

/** Compiler errors from cargo's JSON message stream, each attributed to its primary source file. */
export function compileDiagnostics(json: string): Diagnostic[] {
  return json.split('\n').flatMap(line => {
    try {
      const item = JSON.parse(line);
      if (item.reason !== 'compiler-message' || item.message.level !== 'error') return [];
      const spans = item.message.spans.filter((span: any) => span.is_primary);
      return (spans.length ? spans : [{ file_name: '' }]).map((span: any) => ({ file: span.file_name, code: item.message.code?.code ?? null, message: item.message.message }));
    } catch { return []; }
  });
}

/**
 * Replays one package at the red revision and proves every declared case. The head check comes
 * first for every case; then, and only for the case whose own file and API produced a declared
 * compile error, a case that did not build is accepted. Every other failing test, every other
 * compile error and every case that cannot be found is rejected: one matching error never
 * excuses anything else.
 */
function replayPackage(story: string, checkout: string, red: string, replay: { package: string; args: string[] }, cases: any[], headTests: TestCase[]): { summary: string; run: unknown } {
  const command = ['test', '-p', replay.package, '--offline', '--locked', '--message-format=json', '--', '--test-threads=1', ...replay.args];
  const result = spawnSync('cargo', command, { cwd: checkout, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, timeout: 300_000, env: { ...process.env, EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0' } });
  if (result.error || result.status === null) throw new Error(`Package replay infrastructure failure: ${result.error?.message ?? result.signal}`);
  const stdout = result.stdout ?? '';
  const output = stdout + (result.stderr ?? '');
  // The complete stream, JSON diagnostics included, and the attributable command, are retained.
  writeFileSync(`.reports/${story}/replay.jsonl`, stdout);
  writeFileSync(`.reports/${story}/replay.txt`, output.split('\n').filter(line => !line.startsWith('{')).join('\n'));
  const sha = execFileSync("git", ["rev-parse", "HEAD"], { cwd: checkout, encoding: "utf8" }).trim();
  // The manifest may name the red by an abbreviated SHA; compare the commits, not the spellings.
  const expected = execFileSync("git", ["rev-parse", `${red}^{commit}`], { cwd: checkout, encoding: "utf8" }).trim();
  const dirty = Boolean(execFileSync('git', ['status', '--porcelain'], { cwd: checkout, encoding: 'utf8' }).trim());
  if (sha !== expected || dirty) {
    const changes = dirty ? execFileSync('git', ['status', '--porcelain'], { cwd: checkout, encoding: 'utf8' }).trim() : '';
    throw new Error(`Package replay is not attributable to the clean red SHA ${red}: HEAD ${sha}${changes ? `, changed: ${changes.split('\n').join('; ')}` : ''}, expected ${expected}.`);
  }
  if (result.status === 0) throw new Error(`Package ${replay.package} already passes at red ${red}.`);
  const status = new Map([...output.matchAll(/^test (.+) \.\.\. (ok|FAILED|ignored)/gm)].map(match => [match[1], match[2]]));
  const diagnostics = compileDiagnostics(stdout);
  const body = (name: string) => output.split(`---- ${name} stdout ----`)[1]?.split(/\n---- .* stdout ----|\nfailures:\n/)[0] ?? '';
  const declaredNames = new Set(cases.map((declared: any) => declared.name));
  const failures: string[] = [];
  // A package build stops at the first target that fails to compile, so a declared target may
  // never be reached. Compile that target alone, as the workspace report path does.
  const supplementary = new Map<string, SupplementaryRun>();
  const targetDiagnostics = (file: string): Diagnostic[] => {
    const own = diagnostics.filter(diagnostic => diagnostic.file === file);
    if (own.length || !/^crates\/[^/]+\/tests\/[^/]+\.rs$/.test(file)) return own;
    let run = supplementary.get(file);
    if (!run) {
      run = supplementaryTarget(checkout, file, red);
      for (const diagnostic of run.diagnostics) {
        if (!cases.some((candidate: any) => matchesDiagnostic(candidate, diagnostic))) throw new Error(`Undeclared compiler error in ${file}: ${diagnostic.message}`);
      }
      supplementary.set(file, run);
    }
    return run.diagnostics;
  };
  for (const declared of cases) {
    // 1. Head: the case must exist exactly once and pass there, whatever happens at red.
    const atHead = headTests.filter(test => test.file === declared.file && test.name === declared.name);
    if (atHead.length !== 1 || atHead[0].status !== 'passed') throw new Error(`Declared case is not passed at head: ${declared.name}`);
    // 2. Red: a case that did not build is red only by its own declared missing API in its file.
    // Every diagnostic in that file must be declared; one matching error excuses nothing.
    if (!status.has(declared.name)) {
      const own = targetDiagnostics(declared.file);
      const matched = own.some(diagnostic => matchesDiagnostic(declared, diagnostic));
      if (matched && own.every(diagnostic => cases.some((candidate: any) => matchesDiagnostic(candidate, diagnostic)))) continue;
      throw new Error(`Declared case did not fail at red by its declared missing API alone: ${declared.name}`);
    }
    if (status.get(declared.name) !== 'FAILED') throw new Error(`Declared case did not fail at red: ${declared.name}`);
    if (!assertionFailure(declared.failure.kind, body(declared.name), { file: declared.file, text: readFileSync(join(checkout, declared.file), 'utf8') })) throw new Error(`Declared case did not fail by its assertion: ${declared.name}\n${body(declared.name)}`);
  }
  // 3. Nothing else may fail: an undeclared failing test or an unrelated compile error is not red
  // proof, even when a declared case failed for exactly the right reason.
  for (const [name, result] of status) {
    if (result === 'FAILED' && !declaredNames.has(name)) failures.push(`undeclared failing test ${name}`);
  }
  for (const diagnostic of diagnostics) {
    if (!cases.some((declared: any) => matchesDiagnostic(declared, diagnostic))) failures.push(`undeclared compiler error ${diagnostic.code} in ${diagnostic.file}: ${diagnostic.message}`);
  }
  if (failures.length) throw new Error(`Undeclared failures at red: ${failures.join('; ')}`);
  const supplement = supplementary.size ? ` Supplementary target runs: ${[...supplementary.values()].map(run => `${run.file} (exit ${run.exitCode})`).join('; ')}.` : '';
  return {
    summary: `Package ${replay.package} at red ${red}: exit ${result.status}, ${status.size} cases run; ${cases.length} declared cases failed for their stated reason and pass at the verified head.${supplement}`,
    run: { package: replay.package, command: `cargo ${command.join(' ')}`, exitCode: result.status, sha, dirty, diagnostics, tests: [...status].map(([name, result]) => ({ name, result })), supplementary: [...supplementary.values()] },
  };
}

export function checkRed(story: string) {
  if (!/^\d+\.\d+$/.test(story)) throw new Error('Usage: pnpm red:check <story>');
  const manifest = readJson(`.tdd/${story}.json`);
  const head = git('rev-parse', 'HEAD');
  // Only the suites the manifest declares need a green head report; a story with no browser case
  // does not depend on an e2e run to prove its red.
  const suites = [...new Set<string>((manifest.cases ?? []).map((test: any) => test.suite))];
  const reports = currentReports(true, suites.length ? suites : undefined);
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
  // A tests-first commit is marked [red]. A commit that restates or replays the contract of an
  // earlier, already-tested story may be marked [contract]; it is replayed and judged case by
  // case with the same assertion, attribution and unrelated-failure checks.
  const subject = git('show', '-s', '--format=%s', manifest.red);
  if (!subject.includes('[red]') && !subject.includes('[contract]')) {
    throw new Error('The declared red revision is not a [red] or [contract] commit.');
  }
  const command: string[] = manifest.command;
  if (!Array.isArray(command) || !command.length || command.some(part => typeof part !== 'string')) throw new Error('Declare a runner command as an argument array.');
  const replay = packageReplay(command);
  if (replay && !manifest.cases.every((test: any) => test.suite === 'cargo')) throw new Error('A package replay declares only cargo cases.');
  const temporary = realpathSync(mkdtempSync(join(tmpdir(), 'answergraph-red-')));
  const checkout = join(temporary, 'checkout');
  let added = false;
  try {
    execFileSync('git', ['worktree', 'add', '--detach', checkout, manifest.red], { stdio: 'pipe' });
    added = true;
    if (replay) {
      const headTests = reports.flatMap(report => report.tests);
      const { summary: replayed, run } = replayPackage(story, checkout, manifest.red, replay, manifest.cases, headTests);
      const summary = `Verified red ${manifest.red} by direct package replay at head ${head}: ${replayed} Full stream: .reports/${story}/replay.jsonl`;
      writeFileSync(`.reports/${story}/red.json`, JSON.stringify({ red: manifest.red, head, summary, command, cases: manifest.cases, replay: run }, null, 2));
      console.log(summary);
      return;
    }
    const result = spawnSync(command[0] === 'node' ? process.execPath : command[0], command.slice(1), { cwd: checkout, encoding: 'utf8', maxBuffer: 32 * 1024 * 1024, timeout: 120_000, env: { ...process.env, EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0' } });
    const output = (result.stdout ?? '') + (result.stderr ?? '');
    writeFileSync(`.reports/${story}/red.txt`, output);
    if (result.error || result.status === null) throw new Error(`Red runner infrastructure failure: ${result.error?.message ?? result.signal}`);
    if (result.status === 0) throw new Error('Declared red tests already pass; they did not fail.');
    const redReports: SuiteReport[] = [...new Set<string>(manifest.cases.map((test: any) => test.suite))].map(suite => {
      // The report path follows the declared command's own argument semantics, never its length.
      const { report: name } = runnerInvocation(command);
      if (name !== `${suite}.json` && name !== `${suite}-filtered.json`) throw new Error(`Declared command writes ${name}, not a ${suite} report.`);
      const path = join(checkout, '.reports/current', name);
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
    const supplementary: SupplementaryRun[] = [];
    const diagnosticsFor = (declared: any, redReport: SuiteReport): Diagnostic[] => {
      const initial = redReport.diagnostics ?? [];
      if (declared.suite !== 'cargo' || declared.failure.kind !== 'missing-api' || initial.some(diagnostic => matchesDiagnostic(declared, diagnostic))) return initial;
      let run = supplementary.find(candidate => candidate.file === declared.file);
      if (!run) {
        run = supplementaryTarget(checkout, declared.file, manifest.red);
        supplementary.push(run);
        for (const diagnostic of run.diagnostics) {
          if (!manifest.cases.some((candidate: any) => matchesDiagnostic(candidate, diagnostic))) throw new Error(`Unrelated or undeclared compiler failure in ${declared.file}: ${diagnostic.message}`);
        }
      }
      return run.diagnostics;
    };
    for (const declared of manifest.cases) {
      const matches = (test: TestCase) => test.file === declared.file && test.name === declared.name;
      const greenCase = reports.find(report => report.suite === declared.suite)?.tests.filter(matches);
      if (greenCase?.length !== 1 || greenCase[0].status !== 'passed') throw new Error(`Declared case is not passed at head: ${declared.name}`);
      const redReport = redReports.find(report => report.suite === declared.suite);
      const redDiagnostics = redReport && redReport.exitCode !== 0 ? diagnosticsFor(declared, redReport) : [];
      if (redDiagnostics.some(diagnostic => matchesDiagnostic(declared, diagnostic))) continue;
      const redCase = redReport?.tests.filter(matches);
      if (redCase?.length !== 1 || redCase[0].status !== 'failed') throw new Error(`Declared case did not fail at red: ${declared.name}`);
      const error = redCase[0].error ?? '';
      const expected = declared.failure;
      const assertion = declared.suite === 'cargo'
        ? assertionFailure(expected.kind, error, { file: declared.file, text: readFileSync(join(checkout, declared.file), 'utf8') })
        : expected.kind === 'assertion' && /ERR_ASSERTION|AssertionError|assertion[^]*failed/.test(error);
      const missing = expected.kind === 'missing-api' && typeof expected.api === 'string' && /ERR_MODULE_NOT_FOUND/.test(error) && error.includes(`Cannot find module '${join(checkout, expected.api)}'`);
      if (!assertion && !missing) throw new Error(`Not the declared failure (infrastructure or unrelated error): ${declared.name}\n${error}`);
    }
    const supplement = supplementary.length ? ` Supplementary target runs: ${supplementary.map(run => `${run.file} (exit ${run.exitCode})`).join('; ')}.` : '';
    const summary = `Verified red ${manifest.red}: ${manifest.cases.length} declared cases failed for their stated reason and passed at head ${head}.${supplement} Runner exit ${result.status}. Full output: .reports/${story}/red.txt`;
    writeFileSync(`.reports/${story}/red.json`, JSON.stringify({ red: manifest.red, head, summary, command, cases: manifest.cases, reports: redReports, supplementary }, null, 2));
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
