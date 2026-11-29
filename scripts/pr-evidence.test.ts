import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestCase } from './reports.ts';

test('renders every executed case in new and modified test files without treating skips as passes', async () => {
  const { renderEvidence } = await import('./pr-evidence.ts');
  const report = (suite: string, tests: TestCase[], exitCode = 0) => ({ suite, sha: 'abc123', dirty: false, command: `run ${suite}`, exitCode, durationMs: 1200, tests });
  const text = renderEvidence({
    story: '1.1', sha: 'abc123', changedFiles: ['crates/core/tests/events.rs', 'scripts/existing.test.ts', 'tests/e2e/home.e2e.ts'],
    reports: [
      report('cargo', [{ file: 'crates/core/tests/events.rs', name: 'rolls_back', status: 'passed' }]),
      report('node', [
        { file: 'scripts/existing.test.ts', name: 'modified case', status: 'failed' },
        { file: 'scripts/existing.test.ts', name: 'unchanged case in modified file', status: 'passed' },
        { file: 'scripts/untouched.test.ts', name: 'not changed', status: 'passed' },
      ], 1),
      report('e2e', [{ file: 'tests/e2e/home.e2e.ts', name: 'future live check', status: 'skipped' }]),
    ],
    red: { sha: 'red123', output: 'declared assertion failed' },
  });
  for (const name of ['rolls_back', 'modified case', 'unchanged case in modified file', 'future live check']) assert.ok(text.includes(name), name);
  assert.ok(!text.includes('not changed'));
  assert.match(text, /future live check[^\n]+skipped/);
  assert.match(text, /node[^\n]+exit 1[^\n]+2 passed[^\n]+1 failed/);
  assert.match(text, /e2e[^\n]+0 passed[^\n]+1 skipped/);
  assert.match(text, /blob\/abc123\/docs\/demos\/1\.1\.gif\?raw=true/);
  assert.match(text, /red123/);
  assert.match(text, /0 real calls, \$0\.00/);
});

test('reports no [red] commit instead of inventing red evidence', async () => {
  const { renderEvidence } = await import('./pr-evidence.ts');
  const text = renderEvidence({ story: '1.1', sha: 'abc123', changedFiles: [], reports: [] });
  assert.match(text, /no \[red\] commit/);
  assert.match(text, /not checked/i);
});

test('declares the tested commit for the candidate SHA and the base for changed files', async () => {
  const { evidenceInputs, testedSha } = await import('./pr-evidence.ts');
  assert.equal(testedSha({ at: 'head', checkedOut: 'aaa' }), 'aaa');
  assert.equal(testedSha({ at: 'base', checkedOut: 'aaa' }), 'bbb');
  assert.equal(testedSha({ at: 'aaa', checkedOut: 'bbb' }), 'aaa');
  const inputs = evidenceInputs({ base: 'bbb', tested: { at: 'head', checkedOut: 'aaa' }, story: '1.2' });
  assert.deepEqual(inputs, { story: '1.2', sha: 'aaa', base: 'bbb' });
});

test('fails red accessor reports unless every selected test passed', async () => {
  const { assertBatchPassed } = await import('./pr-evidence.ts');
  const report = (tests: TestCase[], exitCode = 0) => ({ suite: 'cargo', sha: 'abc', dirty: false, command: 'cargo test', exitCode, durationMs: 1, tests });
  assert.throws(() => assertBatchPassed([report([{ file: 'a.rs', name: 'accessor_shows', status: 'failed' }], 1)]), /accessor_shows/);
  assert.throws(() => assertBatchPassed([report([{ file: 'a.rs', name: 'accessor_shows', status: 'skipped' }])]), /skipped/);
  assert.throws(() => assertBatchPassed([report([])]), /no executed/i);
  assert.doesNotThrow(() => assertBatchPassed([report([{ file: 'a.rs', name: 'accessor_shows', status: 'passed' }])]));
});
