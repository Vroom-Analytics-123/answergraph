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

test('cargo name filters follow the documented manifest command shape', async () => {
  const { cargoFilters } = await import('./reports.ts');
  assert.deepEqual(cargoFilters(['node', 'scripts/run-suite.ts', 'cargo', 'event_store::', 'replay::']), ['event_store::', 'replay::']);
  assert.deepEqual(cargoFilters(['node', 'scripts/run-suite.ts', 'cargo']), [], 'a bare cargo run is not filtered');
  assert.deepEqual(cargoFilters(['node', 'scripts/run-suite.ts', 'cargo', '--', '--test-threads=1']), [], 'flags are not name filters');
  assert.deepEqual(cargoFilters(['node', 'scripts/run-suite.ts', 'test']), []);
  assert.deepEqual(cargoFilters(['node', 'scripts/run-node.ts', 'scripts/x.test.ts']), []);
});

test('the declared runner command decides the report path it writes', async () => {
  const { runnerInvocation } = await import('./reports.ts');
  // The documented Cargo recipe (no `--`) and the node recipe from the red-check fixture.
  assert.deepEqual(runnerInvocation(['node', 'scripts/run-suite.ts', 'cargo', 'event_store::']), { suite: 'cargo', report: 'cargo-filtered.json', mode: 'names' });
  assert.deepEqual(runnerInvocation(['node', 'scripts/run-node.ts', 'scripts/scenario.test.ts']), { suite: 'node', report: 'node-filtered.json', mode: 'files' });
  assert.throws(() => runnerInvocation(['node', 'scripts/run-suite.ts', 'node', 'scripts/scenario.test.ts']), /no node mode/);
  // `test` writes cargo and node reports and `e2e` writes playwright's: a single-suite red proof names cargo.
  assert.throws(() => runnerInvocation(['node', 'scripts/run-suite.ts', 'test']), /single suite/);
  assert.throws(() => runnerInvocation(['node', 'scripts/run-suite.ts', 'e2e']), /single suite/);
  // `test` writes cargo and node reports and `e2e` writes playwright's: a single-suite red proof names cargo.
  assert.throws(() => runnerInvocation(['node', 'scripts/run-suite.ts', 'test']), /single suite/);
  assert.throws(() => runnerInvocation(['node', 'scripts/run-suite.ts', 'e2e']), /single suite/);
  // Full runs write the unfiltered name.
  assert.deepEqual(runnerInvocation(['node', 'scripts/run-node.ts']), { suite: 'node', report: 'node.json', mode: 'full' });
  assert.deepEqual(runnerInvocation(['node', 'scripts/run-suite.ts', 'cargo']), { suite: 'cargo', report: 'cargo.json', mode: 'full' });
  assert.throws(() => runnerInvocation(['cargo', 'test']), /node/);
});

test('story selection defaults to the branch, never a hardcoded story', async () => {
  const { storyFor } = await import('./reports.ts');
  assert.equal(storyFor({ source: 'branch', branch: 'story/1.2', event: 'pull_request' }), '1.2');
  assert.equal(storyFor({ source: 'branch', branch: 'story/2.2', event: 'push' }), '2.2');
  assert.equal(storyFor({ source: 'branch', branch: 'main', event: 'push' }), null, 'main is a merge target: no single story');
  assert.equal(storyFor({ source: 'branch', branch: 'fix/typo', event: 'pull_request' }), null);
  assert.equal(storyFor({ source: 'input', value: '3.1' }), '3.1');
  assert.throws(() => storyFor({ source: 'input', value: 'scaffold' }), /story/i);
});
