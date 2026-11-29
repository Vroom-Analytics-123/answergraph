import test from 'node:test';
import assert from 'node:assert/strict';

test('stable Rust report preserves test names, failures and ignored cases', async () => {
  const { parseCargo } = await import('./reports.ts');
  const tests = parseCargo(`running 3 tests\ntest cases::rollback ... ok\ntest cases::asymmetric ... FAILED\ntest cases::live ... ignored, needs approval\ntest result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s\n`, [
    { file: 'crates/core/tests/events.rs', source: 'fn rollback() {} fn asymmetric() {} fn live() {}' },
  ]);
  assert.deepEqual(tests.map(({ file, name, status }) => [file, name, status]), [
    ['crates/core/tests/events.rs', 'cases::rollback', 'passed'],
    ['crates/core/tests/events.rs', 'cases::asymmetric', 'failed'],
    ['crates/core/tests/events.rs', 'cases::live', 'skipped'],
  ]);
  assert.throws(() => parseCargo('unrecognized output', []), /summary|format/i);
  assert.throws(() => parseCargo('test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;', []), /count|missing/i);
});

test('Playwright report distinguishes expected, skipped and unexpected outcomes', async () => {
  const { parsePlaywright } = await import('./reports.ts');
  const tests = parsePlaywright({ suites: [{ file: 'tests/e2e/home.e2e.ts', specs: [
    { title: 'home', tests: [{ status: 'expected', results: [{ status: 'passed' }] }] },
    { title: 'live', tests: [{ status: 'skipped', results: [{ status: 'skipped' }] }] },
    { title: 'broken', tests: [{ status: 'unexpected', results: [{ status: 'failed' }] }] },
  ] }] });
  assert.deepEqual(tests.map(({ name, status }) => [name, status]), [['home', 'passed'], ['live', 'skipped'], ['broken', 'failed']]);
});
