import { useCallback, useEffect, useState } from 'react';
import { against, attemptCell, costCell, outstanding, outcomeCell, statusLine } from './trace.ts';
import type { TraceView } from './trace.ts';

// The operator console. It shows only what the server returns: a signed-out visitor sees the
// sign-in form and an alert, never an empty table that looks like zero spend.

type Load = { kind: 'loading' } | { kind: 'denied' } | { kind: 'failed' } | { kind: 'ready'; view: TraceView };

export function TracePage() {
  const [load, setLoad] = useState<Load>({ kind: 'loading' });
  const [signingIn, setSigningIn] = useState(false);
  const [token, setToken] = useState('');
  const [status, setStatus] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    const response = await fetch('/api/trace', { headers: { accept: 'application/json' } });
    if (response.status === 401) return setLoad({ kind: 'denied' });
    if (!response.ok) return setLoad({ kind: 'failed' });
    setLoad({ kind: 'ready', view: (await response.json()) as TraceView });
  }, []);

  useEffect(() => {
    refresh().catch(() => setLoad({ kind: 'failed' }));
  }, [refresh]);

  async function signIn(event: React.FormEvent) {
    event.preventDefault();
    setSigningIn(true);
    setStatus(null);
    try {
      const response = await fetch('/api/operator/sign-in', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ token }),
      });
      setToken('');
      if (!response.ok) return setLoad({ kind: 'denied' });
      await refresh();
    } catch {
      setLoad({ kind: 'failed' });
    } finally {
      setSigningIn(false);
    }
  }

  async function exportJsonl() {
    setStatus(null);
    try {
      const response = await fetch('/api/trace/export.jsonl', { method: 'POST' });
      if (!response.ok) return setStatus('Export failed; sign in again.');
      const url = URL.createObjectURL(await response.blob());
      const link = document.createElement('a');
      link.href = url;
      link.download = 'answergraph-trace.jsonl';
      link.click();
      URL.revokeObjectURL(url);
      setStatus('Export ready: answergraph-trace.jsonl');
    } catch {
      setStatus('Export failed; check the connection.');
    }
  }

  return (
    <main className="trace">
      <header>
        <span className="mark" aria-hidden="true">a<span>g</span></span>
        <span>AnswerGraph · operator console</span>
      </header>
      <section aria-labelledby="trace-title">
        <p className="eyebrow"><span aria-hidden="true" /> Private trace</p>
        <h1 id="trace-title">Trace</h1>

        {load.kind === 'loading' && <p className="note" role="status">Loading the trace…</p>}
        {load.kind === 'failed' && <p className="alert" role="alert">The trace could not be loaded. Try again shortly.</p>}
        {(load.kind === 'denied' || load.kind === 'loading' || load.kind === 'failed') && (
          <SignInForm token={token} onToken={setToken} onSubmit={signIn} busy={signingIn} />
        )}

        {load.kind === 'ready' && (
          <>
            <p className={load.view.mode === 'fake' ? 'banner fake' : 'banner'} role="status">
              {statusLine(load.view)}
            </p>
            <div className="totals">
              <div>
                <h2>Ember spend</h2>
                <p>{against(load.view.totals.total_spend, load.view.totals.total_cap)}</p>
              </div>
              <div>
                <h2>Guide budget</h2>
                <p>{against(load.view.totals.guide_spend, load.view.totals.guide_cap)}</p>
              </div>
            </div>
            {outstanding(load.view) && <p className="note">{outstanding(load.view)}</p>}
            {load.view.calls.length === 0 ? (
              <p className="note">No attempts yet. Every provider request, refusal and retry appears here.</p>
            ) : (
              <>
              <p className="table-hint">Scroll the table horizontally to see every column.</p>
              <table>
                <thead>
                  <tr>
                    <th scope="col">Started</th>
                    <th scope="col">Purpose</th>
                    <th scope="col">Bucket</th>
                    <th scope="col">Attempt</th>
                    <th scope="col">Outcome</th>
                    <th scope="col">Cost</th>
                  </tr>
                </thead>
                <tbody>
                  {load.view.calls.map(call => (
                    <tr key={call.trace_id}>
                      <td>{new Date(call.started_at * 1000).toISOString().replace('T', ' ').slice(0, 19)}</td>
                      <td>{call.purpose}</td>
                      <td>{call.bucket}</td>
                      <td>{attemptCell(call)}</td>
                      <td>{outcomeCell(call)}</td>
                      <td>{costCell(call)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              </>
            )}
            <div className="actions">
              <button type="button" onClick={exportJsonl}>Export JSONL</button>
              <button type="button" className="secondary" onClick={() => refresh()}>Refresh</button>
            </div>
            {status && <p className="note" role="status">{status}</p>}
          </>
        )}
      </section>
      <footer>
        <span>Real requests are traced before use. Synthetic test attempts are labeled. Exports omit prompt text.</span>
        <a href="/">Home</a>
      </footer>
    </main>
  );
}

function SignInForm(props: { token: string; onToken: (token: string) => void; onSubmit: (event: React.FormEvent) => void; busy: boolean }) {
  return (
    <form onSubmit={props.onSubmit} className="sign-in">
      <p className="alert" role="alert">
        Operator sign-in required. This page shows spend and call records to the operator only.
      </p>
      <label htmlFor="operator-token">Operator token</label>
      <input
        id="operator-token"
        name="operator-token"
        type="password"
        autoComplete="current-password"
        value={props.token}
        onChange={event => props.onToken(event.target.value)}
      />
      <button type="submit" disabled={props.busy || !props.token}>
        {props.busy ? 'Signing in…' : 'Sign in'}
      </button>
    </form>
  );
}
