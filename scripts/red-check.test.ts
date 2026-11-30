import test from 'node:test';
import type { TestContext } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { assertionFailure, compileDiagnostics, integrationTarget, matchesDiagnostic, packageReplay } from './red-check.ts';

const script = resolve('scripts/red-check.ts');
const runner = resolve('scripts/run-node.ts');
const passing = "assert.equal(3 + 4, 7)";
const assertion = "assert.equal(3 + 4, 8)";

async function check(t: TestContext, body: string, options: { kind?: string; exception?: object; headFails?: boolean; extraFailure?: boolean; rust?: boolean; wrongApi?: boolean; rustAssertion?: boolean; rustCustomAssertion?: boolean; marker?: string } = {}) {
  await import('./red-check.ts');
  const root = mkdtempSync(`${tmpdir()}/answergraph-tdd-`);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const git = (...args: string[]) => execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  git('init', '-b', 'main');
  git('config', 'user.name', 'Test Fixture');
  git('config', 'user.email', 'fixture@example.invalid');
  mkdirSync(`${root}/scripts`);
  mkdirSync(`${root}/.tdd`);
  writeFileSync(`${root}/package.json`, '{"type":"module"}');
  writeFileSync(`${root}/.gitignore`, '.reports/\ntarget/\n');
  copyFileSync(runner, `${root}/scripts/run-node.ts`);
  const rustTest = options.rustCustomAssertion
    ? '#[test] fn declared_behavior() { assert!(missing_public_api() == 7, "the contract was violated"); }'
    : '#[test] fn declared_behavior() { assert_eq!(missing_public_api(), 7); }';
  if (options.rust) {
    for (const name of ['reports.ts', 'run-suite.ts']) copyFileSync(resolve('scripts', name), `${root}/scripts/${name}`);
    mkdirSync(`${root}/crates/core/src`, { recursive: true });
    writeFileSync(`${root}/Cargo.toml`, '[workspace]\nmembers = ["crates/core"]\nresolver = "3"\n');
    writeFileSync(`${root}/crates/core/Cargo.toml`, '[package]\nname = "red-fixture"\nversion = "0.1.0"\nedition = "2024"\n');
    writeFileSync(`${root}/crates/core/src/lib.rs`, '');
    execFileSync('cargo', ['generate-lockfile', '--offline'], { cwd: root });
  }
  const commit = (message: string) => { git('add', '.'); git('commit', '-m', message); return git('rev-parse', 'HEAD'); };
  const base = commit('bootstrap runner');
  const source = (code: string) => `import test from 'node:test'; import assert from 'node:assert/strict'; test('declared behavior', async () => { ${code}; });\n`;
  writeFileSync(`${root}/scripts/scenario.test.ts`, source(options.rust ? passing : body) + (options.extraFailure ? "test('unrelated failure', () => { throw new SyntaxError('unrelated build failure'); });\n" : ''));
  if (options.rust) writeFileSync(`${root}/crates/core/src/lib.rs`, rustTest + (options.rustAssertion ? '\nfn missing_public_api() -> u32 { 8 }\n' : ''));
  const red = commit(`test(9.1): declared behavior ${options.marker ?? '[red]'}`);
  // The manifest travels with the red commit: its checkout runs the command it declares.
  const command = options.rust ? ['node', 'scripts/run-suite.ts', 'cargo'] : ['node', 'scripts/run-node.ts', 'scripts/scenario.test.ts'];
  writeFileSync(`${root}/.tdd/9.1.json`, JSON.stringify({ base, red, command, cases: [options.rust
    ? { suite: 'cargo', file: 'crates/core/src/lib.rs', name: 'declared_behavior', failure: { kind: options.rustAssertion ? 'assertion' : 'missing-api', code: 'E0425', api: options.wrongApi ? 'different_public_api' : 'missing_public_api' } }
    : { suite: 'node', file: 'scripts/scenario.test.ts', name: 'declared behavior', failure: { kind: options.kind ?? 'assertion', api: 'scripts/missing.ts' } }], exception: options.exception }));
  writeFileSync(`${root}/scripts/scenario.test.ts`, source(options.headFails ? assertion : passing));
  if (options.rust) writeFileSync(`${root}/crates/core/src/lib.rs`, `${rustTest}\nfn missing_public_api() -> u32 { 7 }\n`);
  const sha = commit('feat(9.1): working behavior');
  // A fixture runner is a new test session, not a recursive node:test child.
  const { NODE_TEST_CONTEXT: _context, ...env } = process.env;
  spawnSync(process.execPath, ['scripts/run-node.ts'], { cwd: root, env });
  for (const suite of ['cargo', 'e2e']) writeFileSync(`${root}/.reports/current/${suite}.json`, JSON.stringify({ suite, sha, dirty: false, command: 'fixture captured report', exitCode: 0, durationMs: 1, tests: [] }));
  if (options.rust) spawnSync(process.execPath, ['scripts/run-suite.ts', 'cargo'], { cwd: root, env: { ...env, CARGO_NET_OFFLINE: 'true' } });
  const result = spawnSync(process.execPath, [script, '9.1'], { cwd: root, encoding: 'utf8', env });
  const proofPath = `${root}/.reports/9.1/red.json`;
  const proof = existsSync(proofPath) ? JSON.parse(readFileSync(proofPath, 'utf8')) : undefined;
  return { status: result.status, output: result.stdout + result.stderr, proof };
}

async function checkIntegration(t: TestContext, options: { secondFails: boolean }) {
  await import('./red-check.ts');
  const root = mkdtempSync(`${tmpdir()}/answergraph-targets-`);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const git = (...args: string[]) => execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  git('init', '-b', 'main');
  git('config', 'user.name', 'Test Fixture');
  git('config', 'user.email', 'fixture@example.invalid');
  mkdirSync(`${root}/scripts`);
  mkdirSync(`${root}/.tdd`);
  writeFileSync(`${root}/package.json`, '{"type":"module"}');
  writeFileSync(`${root}/.gitignore`, '.reports/\ntarget/\n');
  for (const name of ['reports.ts', 'run-suite.ts']) copyFileSync(resolve('scripts', name), `${root}/scripts/${name}`);

  mkdirSync(`${root}/crates/core/src`, { recursive: true });
  mkdirSync(`${root}/crates/core/tests`, { recursive: true });
  writeFileSync(`${root}/Cargo.toml`, '[workspace]\nmembers = ["crates/core"]\nresolver = "3"\n');
  writeFileSync(`${root}/crates/core/Cargo.toml`, '[package]\nname = "red-fixture-core"\nversion = "0.1.0"\nedition = "2024"\n');
  writeFileSync(`${root}/crates/core/src/lib.rs`, '');

  mkdirSync(`${root}/crates/other/src`, { recursive: true });
  mkdirSync(`${root}/crates/other/tests`, { recursive: true });
  writeFileSync(`${root}/crates/other/Cargo.toml`, '[package]\nname = "red-fixture-other"\nversion = "0.1.0"\nedition = "2024"\n\n[workspace]\n');
  writeFileSync(`${root}/crates/other/src/lib.rs`, '');

  execFileSync('cargo', ['generate-lockfile', '--offline'], { cwd: root });
  execFileSync('cargo', ['generate-lockfile', '--offline', '--manifest-path', 'crates/other/Cargo.toml'], { cwd: root });

  const commit = (message: string) => { git('add', '.'); git('commit', '-m', message); return git('rev-parse', 'HEAD'); };
  const base = commit('bootstrap integration targets');
  writeFileSync(`${root}/crates/core/tests/first.rs`, '#[test] fn first_target_fails_on_missing_api() { assert_eq!(missing_first(), 7); }\n');
  const secondName = options.secondFails ? 'second_target_fails_on_missing_api' : 'second_target_compiles_and_passes';
  writeFileSync(`${root}/crates/other/tests/second.rs`, options.secondFails
    ? '#[test] fn second_target_fails_on_missing_api() { assert_eq!(missing_second(), 7); }\n'
    : '#[test] fn second_target_compiles_and_passes() { assert_eq!(2 + 2, 4); }\n');
  const red = commit('test(9.1): integration targets [red]');
  const command = ['node', 'scripts/run-suite.ts', 'cargo'];
  const cases = [
    { suite: 'cargo', file: 'crates/core/tests/first.rs', name: 'first_target_fails_on_missing_api', failure: { kind: 'missing-api', code: 'E0425', api: 'missing_first' } },
    { suite: 'cargo', file: 'crates/other/tests/second.rs', name: secondName, failure: { kind: 'missing-api', code: 'E0425', api: 'missing_second' } },
  ];
  writeFileSync(`${root}/.tdd/9.1.json`, JSON.stringify({ base, red, command, cases }));

  // At head the second package joins the workspace, so the green report contains both targets.
  writeFileSync(`${root}/Cargo.toml`, '[workspace]\nmembers = ["crates/core", "crates/other"]\nresolver = "3"\n');
  writeFileSync(`${root}/crates/other/Cargo.toml`, '[package]\nname = "red-fixture-other"\nversion = "0.1.0"\nedition = "2024"\n');
  rmSync(`${root}/crates/other/Cargo.lock`, { force: true });
  writeFileSync(`${root}/crates/core/tests/first.rs`, '#[test] fn first_target_fails_on_missing_api() { assert_eq!(missing_first(), 7); }\nfn missing_first() -> u32 { 7 }\n');
  if (options.secondFails) writeFileSync(`${root}/crates/other/tests/second.rs`, '#[test] fn second_target_fails_on_missing_api() { assert_eq!(missing_second(), 7); }\nfn missing_second() -> u32 { 7 }\n');
  execFileSync('cargo', ['generate-lockfile', '--offline'], { cwd: root });
  const sha = commit('feat(9.1): working integration targets');

  const { NODE_TEST_CONTEXT: _context, ...env } = process.env;
  spawnSync(process.execPath, ['scripts/run-suite.ts', 'cargo'], { cwd: root, env });
  for (const suite of ['node', 'e2e']) writeFileSync(`${root}/.reports/current/${suite}.json`, JSON.stringify({ suite, sha, dirty: false, command: 'fixture captured report', exitCode: 0, durationMs: 1, tests: [] }));
  const result = spawnSync(process.execPath, [script, '9.1'], { cwd: root, encoding: 'utf8', env });
  const proofPath = `${root}/.reports/9.1/red.json`;
  const proof = existsSync(proofPath) ? JSON.parse(readFileSync(proofPath, 'utf8')) : undefined;
  return { status: result.status, output: result.stdout + result.stderr, proof };
}

async function checkPackageReplay(t: TestContext) {
  await import('./red-check.ts');
  const root = mkdtempSync(`${tmpdir()}/answergraph-package-`);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const git = (...args: string[]) => execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  git('init', '-b', 'main');
  git('config', 'user.name', 'Test Fixture');
  git('config', 'user.email', 'fixture@example.invalid');
  mkdirSync(`${root}/scripts`);
  mkdirSync(`${root}/.tdd`);
  mkdirSync(`${root}/crates/core/src`, { recursive: true });
  mkdirSync(`${root}/crates/core/tests`, { recursive: true });
  writeFileSync(`${root}/package.json`, '{"type":"module"}');
  writeFileSync(`${root}/.gitignore`, '.reports/\ntarget/\n');
  for (const name of ['reports.ts', 'run-suite.ts']) copyFileSync(resolve('scripts', name), `${root}/scripts/${name}`);
  writeFileSync(`${root}/Cargo.toml`, '[workspace]\nmembers = ["crates/core"]\nresolver = "3"\n');
  writeFileSync(`${root}/crates/core/Cargo.toml`, '[package]\nname = "red-fixture"\nversion = "0.1.0"\nedition = "2024"\n');
  writeFileSync(`${root}/crates/core/src/lib.rs`, '');
  execFileSync('cargo', ['generate-lockfile', '--offline'], { cwd: root });

  const commit = (message: string) => { git('add', '.'); git('commit', '-m', message); return git('rev-parse', 'HEAD'); };
  const base = commit('bootstrap package replay');
  const alpha = '#[test] fn alpha_fails_on_missing_api() { assert_eq!(missing_alpha(), 7); }\n';
  const zulu = '#[test] fn zulu_fails_on_missing_api() { assert_eq!(missing_zulu(), 7); }\n';
  writeFileSync(`${root}/crates/core/tests/alpha.rs`, alpha);
  writeFileSync(`${root}/crates/core/tests/zulu.rs`, zulu);
  const red = commit('test(9.1): package targets [red]');
  const cases = [
    { suite: 'cargo', file: 'crates/core/tests/alpha.rs', name: 'alpha_fails_on_missing_api', failure: { kind: 'missing-api', code: 'E0425', api: 'missing_alpha' } },
    { suite: 'cargo', file: 'crates/core/tests/zulu.rs', name: 'zulu_fails_on_missing_api', failure: { kind: 'missing-api', code: 'E0425', api: 'missing_zulu' } },
  ];
  writeFileSync(`${root}/.tdd/9.1.json`, JSON.stringify({ base, red, command: ['cargo', 'test', '-p', 'red-fixture'], cases }));
  writeFileSync(`${root}/crates/core/tests/alpha.rs`, `${alpha}fn missing_alpha() -> u32 { 7 }\n`);
  writeFileSync(`${root}/crates/core/tests/zulu.rs`, `${zulu}fn missing_zulu() -> u32 { 7 }\n`);
  const sha = commit('feat(9.1): working package targets');

  const { NODE_TEST_CONTEXT: _context, ...env } = process.env;
  spawnSync(process.execPath, ['scripts/run-suite.ts', 'cargo'], { cwd: root, env: { ...env, CARGO_NET_OFFLINE: 'true' } });
  for (const suite of ['node', 'e2e']) writeFileSync(`${root}/.reports/current/${suite}.json`, JSON.stringify({ suite, sha, dirty: false, command: 'fixture captured report', exitCode: 0, durationMs: 1, tests: [] }));
  // One job makes the package build stop after the first failing target, as it does on a slow runner.
  const result = spawnSync(process.execPath, [script, '9.1'], { cwd: root, encoding: 'utf8', env: { ...env, CARGO_BUILD_JOBS: '1', CARGO_NET_OFFLINE: 'true' } });
  const proofPath = `${root}/.reports/9.1/red.json`;
  const proof = existsSync(proofPath) ? JSON.parse(readFileSync(proofPath, 'utf8')) : undefined;
  return { status: result.status, output: result.stdout + result.stderr, proof };
}

test('rejects an unsupported integration-test path shape', () => {
  assert.deepEqual(integrationTarget('crates/core/tests/fact_schema.rs'), { manifestPath: 'crates/core/Cargo.toml', testName: 'fact_schema' });
  assert.throws(() => integrationTarget('crates/core/src/lib.rs'), /crates\/<crate>\/tests\/<name>\.rs/);
});

test('accepts a declared missing-API target omitted from the initial workspace report', async (t) => {
  const result = await checkIntegration(t, { secondFails: true });
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /verified red/i);
  assert.match(result.output, /Supplementary target runs: crates\/other\/tests\/second\.rs \(exit 101\)/);
  const [run] = result.proof.supplementary;
  assert.equal(run.file, 'crates/other/tests/second.rs');
  assert.equal(run.exitCode, 101);
  assert.equal(run.dirty, false);
  assert.match(run.command, /--manifest-path crates\/other\/Cargo\.toml --test second --no-run --locked/);
  assert.ok(run.diagnostics.some((diagnostic: { message: string }) => diagnostic.message.includes('missing_second')));
});

test('verifies a declared package target the aborted build never reached', async (t) => {
  const result = await checkPackageReplay(t);
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /verified red/i);
  assert.match(result.output, /Supplementary target runs: crates\/core\/tests\/(alpha|zulu)\.rs \(exit 101\)/);
  assert.equal(result.proof.replay.supplementary.length, 1, 'the target the shared build skipped is compiled alone');
  assert.equal(result.proof.replay.supplementary[0].dirty, false);
});

test('rejects a declared target that compiles even when another target is red', async (t) => {
  const result = await checkIntegration(t, { secondFails: false });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /did not fail at red|not red|compiles/i);
});

test('rejects a [red] commit whose declared tests already pass', async (t) => {
  const result = await check(t, passing);
  assert.notEqual(result.status, 0);
  assert.match(result.output, /already pass|did not fail/i);
});

test('accepts an assertion-failing [contract] revision and still rejects a passing one', async (t) => {
  // A contract restatement on an already-tested story: same replay, same assertion proof.
  const failing = await check(t, assertion, { marker: '[contract]' });
  assert.equal(failing.status, 0, failing.output);
  assert.match(failing.output, /verified red/i);

  const green = await check(t, passing, { marker: '[contract]' });
  assert.notEqual(green.status, 0);
  assert.match(green.output, /already pass|did not fail/i);
});

test('accepts a declared assertion failure and green head', async (t) => {
  const result = await check(t, assertion);
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /verified red/i);
  const rust = await check(t, passing, { rust: true, rustAssertion: true });
  assert.equal(rust.status, 0, rust.output);
});

test('recognizes a Rust assertion with a custom message from its clean source location', async (t) => {
  const result = await check(t, passing, { rust: true, rustAssertion: true, rustCustomAssertion: true });
  assert.equal(result.status, 0, result.output);
});

test('accepts only the specifically declared missing public API', async (t) => {
  const result = await check(t, "await import('./missing.ts')", { kind: 'missing-api' });
  assert.equal(result.status, 0, result.output);
  const rust = await check(t, passing, { rust: true });
  assert.equal(rust.status, 0, rust.output);
  const wrong = await check(t, passing, { rust: true, wrongApi: true });
  assert.notEqual(wrong.status, 0);
  assert.match(wrong.output, /declared|unrelated/i);
});

for (const [label, body] of [
  ['toolchain', "throw Object.assign(new Error('rustc not found'), { code: 'ENOENT' })"],
  ['network', "throw Object.assign(new Error('registry unavailable'), { code: 'ENOTFOUND' })"],
  ['unrelated build', "throw new SyntaxError('unrelated build failure')"],
  ['different missing API', "await import('./unrelated.ts')"],
]) test(`rejects ${label} failures as red proof`, async (t) => {
  const result = await check(t, body, { kind: label === 'different missing API' ? 'missing-api' : 'assertion' });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /not the declared|infrastructure|unrelated/i);
  if (label === 'unrelated build') {
    const mixed = await check(t, assertion, { extraFailure: true });
    assert.notEqual(mixed.status, 0, 'A valid assertion must not hide an unrelated failure.');
    assert.match(mixed.output, /unrelated|undeclared/i);
  }
});

test('exception requires a concrete reason', async (t) => {
  const result = await check(t, passing, { exception: { kind: 'refactor', reason: '' } });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /reason/i);
});

test('documentation or refactor exception still requires a green head suite', async (t) => {
  const result = await check(t, passing, { exception: { kind: 'refactor', reason: 'Rename only; public behavior unchanged.' }, headFails: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /green head|head suite/i);
});

test('accepts an explained no-new-behavior exception with green head', async (t) => {
  const result = await check(t, passing, { exception: { kind: 'refactor', reason: 'Rename only; public behavior unchanged.' } });
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /exception/i);
});

/**
 * A one-package workspace whose red commit has one assertion-red case. Options reproduce each
 * situation the replay must accept or refuse, and every assertion runs through `checkRed` itself.
 */
async function checkPackage(t: TestContext, options: {
  redPasses?: boolean;
  declaredGreen?: boolean;
  declaredMissing?: boolean;
  compileRed?: boolean;
  additionalMissing?: boolean;
  unrelatedError?: boolean;
  matchingPlusUnrelated?: boolean;
  undeclaredFailingTest?: boolean;
  genericPanic?: boolean;
  headNotPassed?: boolean;
  withoutE2e?: boolean;
  declareE2e?: boolean;
} = {}) {
  await import('./red-check.ts');
  const root = mkdtempSync(`${tmpdir()}/answergraph-tdd-package-`);
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const git = (...args: string[]) => execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  git('init', '-b', 'main');
  git('config', 'user.name', 'Test Fixture');
  git('config', 'user.email', 'fixture@example.invalid');
  mkdirSync(`${root}/scripts`);
  mkdirSync(`${root}/.tdd`);
  mkdirSync(`${root}/crates/fixture/src`, { recursive: true });
  mkdirSync(`${root}/crates/fixture/tests`, { recursive: true });
  writeFileSync(`${root}/package.json`, '{"type":"module"}');
  writeFileSync(`${root}/.gitignore`, '.reports/\ntarget/\n');
  writeFileSync(`${root}/Cargo.toml`, '[workspace]\nmembers = ["crates/fixture"]\nresolver = "3"\n');
  writeFileSync(`${root}/crates/fixture/Cargo.toml`, '[package]\nname = "red-package"\nversion = "0.1.0"\nedition = "2024"\n');
  writeFileSync(`${root}/crates/fixture/src/lib.rs`, '');
  execFileSync('cargo', ['generate-lockfile', '--offline'], { cwd: root });
  const commit = (message: string) => { git('add', '.'); git('commit', '-m', message); return git('rev-parse', 'HEAD'); };
  const base = commit('bootstrap package');
  const green = '#[test] fn declared_assertion() { assert_eq!(3 + 4, 7); }\n';
  const red = options.redPasses
    ? green
    : options.genericPanic
      ? '#[test] fn declared_assertion() { panic!("boom"); }\n'
      : '#[test] fn declared_assertion() { assert_eq!(3 + 4, 8); }\n';
  const undeclared = options.undeclaredFailingTest ? '#[test] fn undeclared_case() { assert_eq!(1, 2); }\n' : '';
  const compileRed = options.matchingPlusUnrelated
    ? 'use crate_missing_api;\nfn broken() -> u32 { "not a number" }\n#[test] fn declared_assertion() {}\n'
    : options.additionalMissing
      ? 'use crate_missing_api;\nuse second_missing_api;\n#[test] fn declared_assertion() {}\n'
    : 'use crate_missing_api;\n#[test] fn declared_assertion() {}\n';
  writeFileSync(`${root}/crates/fixture/tests/behavior.rs`, options.compileRed ? compileRed : red + undeclared);
  const redSha = commit('test(9.2): package behavior [red]');
  const declared: any[] = [{
    suite: 'cargo', file: 'crates/fixture/tests/behavior.rs',
    name: options.declaredGreen ? 'undeclared_case' : 'declared_assertion',
    failure: options.declaredMissing || options.compileRed
      ? { kind: 'missing-api', code: 'E0432', api: options.unrelatedError ? 'unrelated_thing' : 'crate_missing_api' }
      : { kind: 'assertion' },
  }];
  if (options.additionalMissing) declared[0].failure.diagnostics = [{ code: 'E0432', api: 'second_missing_api' }];
  if (options.declareE2e) declared.push({ suite: 'e2e', file: 'tests/e2e/page.e2e.ts', name: 'page', failure: { kind: 'assertion' } });
  writeFileSync(`${root}/.tdd/9.2.json`, JSON.stringify({ base, red: redSha, command: ['cargo', 'test', '-p', 'red-package'], cases: declared }));
  writeFileSync(`${root}/crates/fixture/src/lib.rs`, 'pub fn crate_missing_api() {}\n');
  writeFileSync(`${root}/crates/fixture/tests/behavior.rs`, green + (options.undeclaredFailingTest ? '#[test] fn undeclared_case() { assert_eq!(1, 2); }\n' : ''));
  const sha = commit('feat(9.2): working behavior');
  mkdirSync(`${root}/.reports/current`, { recursive: true });
  // A green head whose declared case is simply not in the report: the suite passes, so the replay
  // itself must refuse the case it cannot find passing.
  const tests = options.headNotPassed ? [] : [{ file: 'crates/fixture/tests/behavior.rs', name: 'declared_assertion', status: 'passed' }];
  for (const suite of ['cargo', 'node', 'e2e']) writeFileSync(`${root}/.reports/current/${suite}.json`, JSON.stringify({
    suite, sha, dirty: false, command: 'fixture captured report', exitCode: 0, durationMs: 1, tests,
  }));
  if (options.withoutE2e) rmSync(`${root}/.reports/current/e2e.json`, { force: true });
  const { NODE_TEST_CONTEXT: _context, ...env } = process.env;
  const result = spawnSync(process.execPath, [script, '9.2'], { cwd: root, encoding: 'utf8', env });
  const proofPath = `${root}/.reports/9.2/red.json`;
  const replayPath = `${root}/.reports/9.2/replay.jsonl`;
  return {
    status: result.status,
    output: result.stdout + result.stderr,
    proof: existsSync(proofPath) ? JSON.parse(readFileSync(proofPath, 'utf8')) : undefined,
    replay: existsSync(replayPath) ? readFileSync(replayPath, 'utf8') : undefined,
    dirty: Boolean(execFileSync('git', ['status', '--porcelain'], { cwd: root, encoding: 'utf8' }).trim()),
  };
}

test('recognizes a direct package replay and rejects anything else', () => {
  assert.deepEqual(packageReplay(['cargo', 'test', '-p', 'answergraph-providers', '--lib']), { package: 'answergraph-providers', args: ['--lib'] });
  assert.equal(packageReplay(['node', 'scripts/run-suite.ts', 'cargo']), null);
  assert.throws(() => packageReplay(['cargo', 'test', '-p', '../evil']), /package name/);
  assert.throws(() => packageReplay(['cargo', 'test', '-p', 'red-package', 'bd9135c']), /flags/);
  assert.deepEqual(packageReplay(['cargo', 'test', '-p', 'red-package', '--', 'declared_assertion']), { package: 'red-package', args: ['--', 'declared_assertion'] });
});

test('accepts a narrow missing-API package red and records a clean attributable replay', async (t) => {
  const result = await checkPackage(t, { compileRed: true });
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /direct package replay/i);
  assert.equal(result.proof.replay.sha, result.proof.red);
  assert.equal(result.proof.replay.dirty, false);
  assert.match(result.proof.replay.command, /-p red-package --offline --locked/);
  assert.ok(result.replay?.includes('"reason":"compiler-message"'), 'the complete JSON stream is retained');
  assert.ok(result.proof.replay.diagnostics.some((diagnostic: { code: string }) => diagnostic.code === 'E0432'));
});

test('accepts a package replay whose declared case fails by its assertion', async (t) => {
  const result = await checkPackage(t);
  assert.equal(result.status, 0, result.output);
  assert.equal(result.proof.replay.tests[0].result, 'FAILED');
});

test('accepts multiple explicitly declared missing APIs in the same target', async (t) => {
  const result = await checkPackage(t, { compileRed: true, additionalMissing: true });
  assert.equal(result.status, 0, result.output);
  assert.equal(result.proof.replay.diagnostics.length, 2);
});

test('rejects a declared case that does not pass at head', async (t) => {
  const result = await checkPackage(t, { headNotPassed: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /not passed at head/i);
});

test('rejects a declared case that already passes at red', async (t) => {
  const result = await checkPackage(t, { redPasses: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /already passes/i);
});

test('rejects the wrong declared case and a non-assertion kind', async (t) => {
  const green = await checkPackage(t, { declaredGreen: true });
  assert.notEqual(green.status, 0);
  assert.match(green.output, /did not fail at red|not passed at head/i);
  const missing = await checkPackage(t, { declaredMissing: true });
  assert.notEqual(missing.status, 0);
  assert.match(missing.output, /assertion/i);
});

test('rejects a matching missing API when another compile error is undeclared', async (t) => {
  const result = await checkPackage(t, { compileRed: true, matchingPlusUnrelated: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /undeclared compiler error|declared missing API alone/i);
});

test('rejects a package replay whose target failed for an unrelated compile error', async (t) => {
  const result = await checkPackage(t, { compileRed: true, unrelatedError: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /did not fail at red|unrelated/i);
});

test('rejects an undeclared failing test beside a declared assertion failure', async (t) => {
  const result = await checkPackage(t, { undeclaredFailingTest: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /undeclared failing test undeclared_case/i);
});

test('rejects a generic panic as an assertion red', async (t) => {
  const result = await checkPackage(t, { genericPanic: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /assertion/i);
});

test('a cargo-only manifest verifies without any e2e head report', async (t) => {
  const result = await checkPackage(t, { compileRed: true, withoutE2e: true });
  assert.equal(result.status, 0, result.output);
});

test('a manifest that declares an e2e case still needs its e2e head report', async (t) => {
  const result = await checkPackage(t, { withoutE2e: true, declareE2e: true });
  assert.notEqual(result.status, 0);
  assert.match(result.output, /e2e report/i);
});

test('reads a compile-red case as its own missing API, never an unrelated compile error', () => {
  const json = [
    JSON.stringify({ reason: 'compiler-message', message: { level: 'error', code: { code: 'E0432' }, message: 'unresolved import `crate_missing_api`', spans: [{ is_primary: true, file_name: 'crates/fixture/tests/behavior.rs' }] } }),
  ].join('\n');
  assert.deepEqual(compileDiagnostics(json), [{ file: 'crates/fixture/tests/behavior.rs', code: 'E0432', message: 'unresolved import `crate_missing_api`' }]);
  assert.deepEqual(compileDiagnostics('not json\n'), []);
});

test('assertionFailure accepts harness assertions and rejects a generic panic', () => {
  assert.equal(assertionFailure('assertion', 'assertion `left == right` failed\n  left: 7'), true);
  assert.equal(assertionFailure('assertion', 'assertion failed: x > 0'), true);
  assert.equal(assertionFailure('assertion', 'panicked at src/lib.rs:1:\nboom'), false);
  assert.equal(assertionFailure('assertion', 'thread panicked at src/lib.rs:1:1:\nboom'), false);
  const body = "thread 'case' panicked at src/lib.rs:2:5:\nthe contract was violated";
  assert.equal(assertionFailure('assertion', body, { file: 'src/lib.rs', text: '\n    assert!(false, "the contract was violated");' }), true);
  assert.equal(assertionFailure('assertion', body, { file: 'src/lib.rs', text: '\n    panic!("assertion failed: the contract was violated");' }), false);
  assert.equal(assertionFailure('assertion', body, { file: 'other.rs', text: '\n    assert!(false);' }), false);
  assert.equal(assertionFailure('missing-api', 'assertion `left == right` failed'), false);
});

test('a missing module matches its import and its "cannot find" form, and nothing else', () => {
  const declared = { suite: 'cargo', file: 'a.rs', failure: { kind: 'missing-api', code: 'E0432', api: 'providers::spend_guard' } };
  const found = (code: string, file: string, message: string) => matchesDiagnostic(declared, { code, file, message });
  assert.equal(found('E0432', 'a.rs', 'unresolved import `providers::spend_guard`'), true);
  assert.equal(found('E0433', 'a.rs', 'cannot find `spend_guard` in `providers`'), false, 'the code must match');
  const find = { ...declared, failure: { ...declared.failure, code: 'E0433' } };
  assert.equal(matchesDiagnostic(find, { code: 'E0433', file: 'a.rs', message: 'cannot find `spend_guard` in `providers`' }), true);
  assert.equal(matchesDiagnostic(find, { code: 'E0433', file: 'b.rs', message: 'cannot find `spend_guard` in `providers`' }), false, 'the file must match');
  assert.equal(matchesDiagnostic(find, { code: 'E0433', file: 'a.rs', message: 'cannot find `other` in `providers`' }), false);
});
