import test from 'node:test';
import assert from 'node:assert/strict';

test('renders every executed test case for a backend-story report', async () => {
  const { parseStoryArgs, renderPanel } = await import('./demo.ts');
  assert.deepEqual(parseStoryArgs(['1.2']), { story: '1.2', check: false, capture: false, panel: null, path: '/', env: [] });
  assert.deepEqual(parseStoryArgs(['1.2', '--panel', 'rust-workspace']), { story: '1.2', check: false, capture: false, panel: 'rust-workspace', path: '/', env: [] });
  assert.deepEqual(parseStoryArgs(['1.2', '--check', '--capture', '--path', '/trace', '--env', 'OPERATOR_FAKE_TOKEN=fixture']), { story: '1.2', check: true, capture: true, panel: null, path: '/trace', env: ['OPERATOR_FAKE_TOKEN=fixture'] });
  assert.throws(() => parseStoryArgs(['event_store']), /story/i);
  assert.throws(() => parseStoryArgs(['1.2', '--panel']), /panel/i);
  const tests = Array.from({ length: 7 }, (_, index) => ({ file: 'crates/core/tests/event_store.rs', name: `event_store: case ${index}`, status: index === 6 ? 'failed' : 'passed', variant: `crates/core/tests/event_store.rs::case_${index}` }));
  const panel = renderPanel('1.2', { suite: 'cargo', sha: 'abcdef0123456789', command: 'cargo test', dirty: false, exitCode: 1, durationMs: 1, tests }, 'Event store contract');
  assert.equal(panel.slug, 'event-store-contract');
  assert.equal(panel.html.match(/<li>/g)?.length, 7);
  assert.match(panel.html, /case 6/);
  assert.match(panel.html, /failed/);
  assert.match(panel.html, /abcdef012345/);
  assert.doesNotMatch(panel.html, /abcdef0123456789/);
});

test('labels the report as offline evidence with zero provider spend', async () => {
  const { renderPanel } = await import('./demo.ts');
  const panel = renderPanel('1.2', { suite: 'cargo', sha: 'abc', command: 'a & b', dirty: false, exitCode: 0, durationMs: 1, tests: [] }, 'Event store');
  assert.match(panel.html, /a &amp; b/);
  assert.match(panel.html, /0 real calls · \$0\.00/);
  assert.doesNotMatch(panel.html, /<script/i);
});
