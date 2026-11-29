// The operator trace page's data: what the API returns, and how it is shown. Every figure here
// comes from the server's trace database; nothing is invented for display.

export type Usage = { input: number; cached: number; output: number };

export type TraceCall = {
  call_id: string;
  trace_id: string;
  purpose: string;
  bucket: string;
  started_at: number;
  finished_at: number | null;
  outcome: string;
  attempt: number;
  retry: boolean;
  uncertain: boolean;
  usage: Usage | null;
  cost: string | null;
};

export type TraceView = {
  mode: 'fake' | 'live';
  totals: {
    spent: string;
    reserved: string;
    prior: string;
    total_spend: string;
    total_cap: string;
    guide_spend: string;
    guide_cap: string;
  };
  calls: TraceCall[];
  test_counter?: { requests: number };
};

/** A dollar figure as `$9.99`, from the server's exact six-place string. */
export function dollars(amount: string): string {
  const [whole, fraction = ''] = amount.split('.');
  const cents = `${fraction}00`.slice(0, 2);
  const dollars = Number(whole);
  return `$${Number.isFinite(dollars) ? dollars.toLocaleString('en-US') : whole}.${cents}`;
}

/** `$0.000000 of $10` for the total, `$0.000000 of $7` for the guide envelope. */
export function against(amount: string, cap: string): string {
  return `${dollars(amount)} of ${dollars(cap).replace(/\.00$/, '')}`;
}

/** The page-level status line: only facts the server reported. */
export function statusLine(view: TraceView): string {
  if (view.mode === 'live') return `Live mode · ${view.calls.length} traced attempts`;
  const requests = view.test_counter?.requests ?? 0;
  const calls = requests === 1 ? 'request' : 'requests';
  return `Test mode · ${requests} synthetic ${calls} · no real Ember calls, no spend`;
}

/** Outstanding or uncertain money is always shown, never folded into a total. */
export function outstanding(view: TraceView): string | null {
  const reserved = Number(view.totals.reserved);
  const prior = Number(view.totals.prior);
  if (reserved === 0 && prior === 0) return null;
  const parts: string[] = [];
  if (reserved > 0) parts.push(`${dollars(view.totals.reserved)} reserved for uncertain attempts`);
  if (prior > 0) parts.push(`${dollars(view.totals.prior)} reconciled from provider billing`);
  return parts.join(' · ');
}

/** A row's cost cell: exact when priced, and explicit when it is not. */
export function costCell(call: TraceCall): string {
  if (call.cost !== null) return dollars(call.cost);
  if (call.uncertain) return 'uncertain';
  if (call.outcome === 'refused') return 'refused, $0.00';
  return 'not priced';
}

export function attemptCell(call: TraceCall): string {
  if (call.attempt === 0) return 'not sent';
  return call.retry ? `${call.attempt} · retry` : `${call.attempt}`;
}

/** The failed attempt's error is the row's outcome; `ok` needs no explanation. */
export function outcomeCell(call: TraceCall): string {
  return call.outcome === 'ok' ? 'ok' : call.outcome;
}
