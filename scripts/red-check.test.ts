import test from 'node:test';
import type { TestContext } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';

const script = resolve('scripts/red-check.ts');
const runner = resolve('scripts/run-node.ts');
const passing = "assert.equal(3 + 4, 7)";
const assertion = "assert.equal(3 + 4, 8)";

async function check(t: TestContext, body: string, options: { kind?: string; exception?: object; headFails?: boolean; extraFailure?: boolean; rust?: boolean; wrongApi?: boolean; rustAssertion?: boolean } = {}) {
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
  const rustTest = '#[test] fn declared_behavior() { assert_eq!(missing_public_api(), 7); }';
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
  const red = commit('test(9.1): declared behavior [red]');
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
  return { status: result.status, output: result.stdout + result.stderr };
}

test('rejects a [red] commit whose declared tests already pass', async (t) => {
  const result = await check(t, passing);
  assert.notEqual(result.status, 0);
  assert.match(result.output, /already pass|did not fail/i);
});

test('accepts a declared assertion failure and green head', async (t) => {
  const result = await check(t, assertion);
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /verified red/i);
  const rust = await check(t, passing, { rust: true, rustAssertion: true });
  assert.equal(rust.status, 0, rust.output);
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
