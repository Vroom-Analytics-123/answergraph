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

async function check(t: TestContext, body: string, options: { kind?: string; exception?: object; headFails?: boolean } = {}) {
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
  writeFileSync(`${root}/.gitignore`, '.reports/\n');
  copyFileSync(runner, `${root}/scripts/run-node.ts`);
  const commit = (message: string) => { git('add', '.'); git('commit', '-m', message); return git('rev-parse', 'HEAD'); };
  const base = commit('bootstrap runner');
  const source = (code: string) => `import test from 'node:test'; import assert from 'node:assert/strict'; test('declared behavior', async () => { ${code}; });\n`;
  writeFileSync(`${root}/scripts/scenario.test.ts`, source(body));
  const red = commit('test(9.1): declared behavior [red]');
  writeFileSync(`${root}/scripts/scenario.test.ts`, source(options.headFails ? assertion : passing));
  writeFileSync(`${root}/.tdd/9.1.json`, JSON.stringify({ base, red, command: ['node', 'scripts/run-node.ts', 'scripts/scenario.test.ts'], cases: [
    { suite: 'node', file: 'scripts/scenario.test.ts', name: 'declared behavior', failure: { kind: options.kind ?? 'assertion', api: 'scripts/missing.ts' } },
  ], exception: options.exception }));
  const sha = commit('feat(9.1): working behavior');
  spawnSync(process.execPath, ['scripts/run-node.ts'], { cwd: root });
  for (const suite of ['cargo', 'e2e']) writeFileSync(`${root}/.reports/current/${suite}.json`, JSON.stringify({ suite, sha, dirty: false, command: 'fixture captured report', exitCode: 0, durationMs: 1, tests: [] }));
  const result = spawnSync(process.execPath, [script, '9.1'], { cwd: root, encoding: 'utf8' });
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
});

test('accepts only the specifically declared missing public API', async (t) => {
  const result = await check(t, "await import('./missing.ts')", { kind: 'missing-api' });
  assert.equal(result.status, 0, result.output);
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
