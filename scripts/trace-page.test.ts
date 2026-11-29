import assert from 'node:assert/strict';
import { test } from 'node:test';
import { against, attemptCell, costCell, dollars, outstanding, outcomeCell, statusLine } from '../web/src/trace.ts';
import type { TraceCall, TraceView } from '../web/src/trace.ts';

const view = (overrides: Partial<TraceView> = {}): TraceView => ({
  mode: 'fake',
  totals: { spent: '0.009100', reserved: '0.000000', prior: '0.000000', total_spend: '0.009100', total_cap: '10.00', guide_spend: '0.009100', guide_cap: '7.00' },
  calls: [],
  test_counter: { requests: 0 },
  ...overrides,
});

const call = (overrides: Partial<TraceCall> = {}): TraceCall => ({
  call_id: 'call-1', trace_id: 'trc-1', purpose: 'extraction', bucket: 'guide', started_at: 1_767_000_000,
  finished_at: 1_767_000_001, outcome: 'ok', attempt: 1, retry: false, uncertain: false,
  usage: { input: 1_000, cached: 400, output: 50 }, cost: '0.000087', ...overrides,
});

test('dollars keeps the server’s exact cents instead of re-rounding the six-place string', () => {
  assert.equal(dollars('0.009100'), '$0.00');
  assert.equal(dollars('9.999999'), '$9.99');
  assert.equal(dollars('1234.5'), '$1,234.50');
  assert.equal(dollars('0.000087'), '$0.00');
});

test('spend is shown against both published caps, with whole-dollar caps', () => {
  assert.equal(against('0.000000', '10.00'), '$0.00 of $10');
  assert.equal(against('0.000000', '7.00'), '$0.00 of $7');
  assert.equal(against('12.345678', '10.00'), '$12.34 of $10', 'an overrun is shown, never clamped');
});

test('the status line states the mode and the request count from the server', () => {
  assert.equal(statusLine(view()), 'Test mode · 0 synthetic requests · no real Ember calls, no spend');
  assert.equal(statusLine(view({ test_counter: { requests: 1 } })), 'Test mode · 1 synthetic request · no real Ember calls, no spend');
  assert.equal(statusLine(view({ mode: 'live', test_counter: undefined, calls: [call(), call({ trace_id: 'trc-2' })] })), 'Live mode · 2 traced attempts');
});

test('reserved and reconciled money are reported separately and never folded into spend', () => {
  assert.equal(outstanding(view()), null);
  const totals = { ...view().totals, reserved: '0.000535', prior: '0.85' };
  assert.equal(outstanding(view({ totals })), '$0.00 reserved for uncertain attempts · $0.85 reconciled from provider billing');
});

test('a cost cell never presents an unpriced attempt as free', () => {
  assert.equal(costCell(call()), '$0.00');
  assert.equal(costCell(call({ cost: null, uncertain: true, outcome: 'timeout' })), 'uncertain');
  assert.equal(costCell(call({ cost: null, outcome: 'refused', uncertain: false })), 'refused, $0.00');
  assert.equal(costCell(call({ cost: null, outcome: 'claimed', attempt: 0, uncertain: false })), 'not priced');
});

test('attempt and outcome cells name retries and keep the failure visible', () => {
  assert.equal(attemptCell(call()), '1');
  assert.equal(attemptCell(call({ attempt: 2, retry: true })), '2 · retry');
  assert.equal(attemptCell(call({ attempt: 0 })), 'not sent');
  assert.equal(outcomeCell(call()), 'ok');
  assert.equal(outcomeCell(call({ outcome: 'budget_exhausted' })), 'budget_exhausted');
});
