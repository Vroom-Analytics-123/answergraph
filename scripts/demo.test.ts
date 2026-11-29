import test from 'node:test';
import assert from 'node:assert/strict';

test('renders every executed test case for a backend-story report', async () => {
  const { parseStoryArgs, renderReportPanel } = await import('./demo.ts');
  assert.deepEqual(parseStoryArgs(['1.2']), { story: '1.2', check: false, panel: null });
  assert.deepEqual(parseStoryArgs(['1.2', '--check', '--panel', 'case-6']), { story: '1.2', check: true, panel: 'case-6' });
  assert.throws(() => parseStoryArgs(['event_store']), /story/i);
  assert.deepEqual(parseStoryArgs(['1.2', '--capture', '--panel', 'case-6']), { story: '1.2', capture: true, panel: 'case-6' });
  const tests = Array.from({ length: 7 }, (_, index) => ({ file: 'crates/core/tests/event_store.rs', name: `event_store: case ${index}`, status: index === 6 ? 'failed' : 'passed', variant: `crates/core/tests/event_store.rs::case_${index}` }));
  const panel = renderReportPanel({ suite: 'cargo', title: 'Event store contract', sha: 'abcdef0123456789', command: 'cargo test', report: { exitCode: 1, tests } });
  assert.equal(panel.slug, 'event-store-contract');
  assert.equal(panel.html.match(/<li>/g)?.length, 7);
  assert.match(panel.html, /case 6/);
  assert.match(panel.html, /failed/);
  assert.match(panel.html, /abcdef012345/);
  assert.doesNotMatch(panel.html, /abcdef0123456789/);
});

test('labels the report as offline evidence with zero provider spend', async () => {
  const { renderReportPanel } = await import('./demo.ts');
  const panel = renderReportPanel({ suite: 'cargo', title: 'Event store', sha: 'abc', command: 'a & b', report: { exitCode: 0, tests: [] } });
  assert.match(panel.html, /a &amp; b/);
  assert.match(panel.html, /0 real calls · \$0\.00/);
  assert.doesNotMatch(panel.html, /<script/i);
});
