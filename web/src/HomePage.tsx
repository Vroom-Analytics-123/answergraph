import { useEffect, useState } from 'react';
import { GiftShelfView, type GiftShelf } from './ShopperPage.tsx';
import { ResearchResults } from './ResearchResults.tsx';
import { PlanMap } from './PlanMap.tsx';

export type Criterion = {
  id: string; label: string; kind: string; origin: 'query' | 'suggested'; why: string;
  value: { text: string | null; number: number | null; unit: string | null; currency: string | null; amount_cents: number | null };
};
export type Candidate = { title: string; kind: 'named_model' | 'category_example'; aliases: string[]; reason: string; verified: false };
export type Plan = {
  exploration_id: string; status: string; synthetic: boolean; query: string;
  plan: { category: { id: string; label: string }; products: Candidate[]; criteria: Criterion[]; search_queries: string[]; assumptions: string[]; unknowns: string[] };
  ember?: { model?: string; mode?: string; trace_id?: string; cost?: string | null };
};
export type Lead = {
  source_id: string; kind: 'category_metadata' | 'product_evidence'; title: string; url: string;
  excerpt: string; observed_at: string; unverified: true; synthetic: boolean;
};
export type Research = {
  status: 'complete' | 'partial' | 'empty'; synthetic: boolean; sources: Lead[];
  queries: { kind: string; query: string; outcome: string; returned: number }[];
};

const EXAMPLES = ['cordless vacuum for pet hair under $300', 'robot vacuum under $400 for pet hair'];

const MESSAGE: Record<string, string> = {
  synthetic_fixture_unavailable: 'There is no saved example for that search, so nothing was planned.',
  personal_data_not_storable: 'That query looks like an email address or phone number, and this store keeps no personal data.',
  operator_sign_in_required: 'Planning needs the research token.',
  invalid_arguments: 'That request could not be planned.',
  exploration_not_found: 'That plan was not found.',
};

type Stage = 'idle' | 'planning' | 'sources' | 'done';

/** The live entry: intent, the Ember plan, the Exa sources, then the map that joins them. */
export function HomePage() {
  const [query, setQuery] = useState('');
  const [plan, setPlan] = useState<Plan | null>(null);
  const [research, setResearch] = useState<Research | null>(null);
  const [stage, setStage] = useState<Stage>('idle');
  const [operator, setOperator] = useState(false);
  const [mode, setMode] = useState('');
  const [needAuth, setNeedAuth] = useState(false);
  const [token, setToken] = useState('');
  const [failure, setFailure] = useState('');
  const [gifts, setGifts] = useState<GiftShelf | null>(null);

  useEffect(() => {
    let active = true;
    void fetch('/api/research/status').then(response => (response.ok ? response.json() : null))
      .then((status: { authorized?: boolean; mode?: string } | null) => { if (active && status) { setOperator(Boolean(status.authorized)); setMode(status.mode ?? ''); } })
      .catch(() => {});
    // Curated manufacturer facts are a public read with no model call.
    void fetch('/api/gifts').then(response => (response.ok ? response.json() : null))
      .then((shelf: GiftShelf | null) => { if (active && shelf) setGifts(shelf); })
      .catch(() => {});
    return () => { active = false; };
  }, []);

  async function call(path: string, body?: unknown) {
    const response = await fetch(path, body === undefined ? undefined : { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const data = await response.json().catch(() => ({}));
    return { ok: response.ok, status: response.status, data };
  }

  const busy = stage === 'planning' || stage === 'sources';

  async function explore() {
    setFailure(''); setPlan(null); setResearch(null); setNeedAuth(false); setStage('planning');
    const planned = await call('/api/explore/plan', { query });
    if (!planned.ok) {
      setStage('idle');
      if (planned.status === 401) { setNeedAuth(true); return; }
      setFailure(MESSAGE[planned.data?.error] ?? 'That request could not be planned.');
      return;
    }
    setPlan(planned.data as Plan);
    setStage('sources');
    const leads = await call(`/api/explore/${encodeURIComponent(planned.data.exploration_id)}/research`, {});
    if (!leads.ok) {
      setStage('done');
      if (leads.status === 401) { setNeedAuth(true); return; }
      setFailure('The plan was saved, but no source was retrieved. Both searches failed.');
      return;
    }
    setResearch(leads.data as Research);
    setStage('done');
  }

  async function signIn() {
    const response = await fetch('/api/operator/sign-in', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ token }) });
    if (!response.ok) { setFailure('That token was refused.'); return; }
    setToken(''); setOperator(true); setNeedAuth(false);
    await explore();
  }

  const step = (index: number) => (stage === 'planning' && index === 1) || (stage === 'sources' && index === 2) || (stage === 'done' && index === 3)
    ? 'active'
    : (stage === 'sources' && index === 1) || (stage === 'done' && index < 3)
      ? 'done'
      : 'idle';

  return <main className="home">
    <header>
      <a className="wordmark" href="/" aria-label="AnswerGraph home">a<span>g</span><b>AnswerGraph</b></a>
      <span>Evidence before answers.</span>
      <a className="nav-link" href="/cameras">Camera guides</a>
    </header>

    <section className="home-hero">
      <div className="ai-hero">
        {/* The chip states the mode actually running, so the entry never promises a live call. */}
        <p className="ai-eyebrow">AnswerGraph
          {mode && <span className="ai-mode" data-mode={mode}>{mode === 'live' ? 'Live' : 'Sample data'}</span>}
        </p>
        <h1>Search for whatever you want.</h1>
        <p className="ai-lead">We build a guide backed by evidence.</p>
        <form className="intent" onSubmit={event => { event.preventDefault(); void explore(); }}>
          <label>What do you want to find?
            <textarea value={query} onChange={event => setQuery(event.target.value)} placeholder="A cordless vacuum for pet hair under $300" rows={2} required />
          </label>
          <div className="intent-row">
            {EXAMPLES.map(example => <button type="button" key={example} onClick={() => setQuery(example)}>{example}</button>)}
          </div>
          <button type="submit" disabled={busy || !query.trim()}>{stage === 'planning' ? 'Reading your words…' : stage === 'sources' ? 'Checking sources…' : 'Build my guide'}</button>
        </form>
        <p className="ai-note">We read your words, suggest products worth a look, and link every claim to the page it came from. Nothing counts as checked until you open the source.</p>
      </div>
    </section>

    {needAuth && <form className="home-auth" onSubmit={event => { event.preventDefault(); void signIn(); }}>
      <label>Research token<input type="password" autoComplete="off" value={token} onChange={event => setToken(event.target.value)} required /></label>
      <button type="submit">Continue</button>
      <p className="micro">Planning spends model budget, so it needs the operator token.</p>
    </form>}

    {failure && <p className="explore-alert" role="alert">{failure}</p>}

    {plan && <section className="live-flow" aria-label="Live evidence flow">
      <ol className="flow-steps">
        <li data-state={step(1)}><span>1</span>Your search</li><li data-state={step(2)}><span>2</span>Products we found</li><li data-state={step(3)}><span>3</span>Sources we found</li>
      </ol>
      <ResearchResults plan={plan} research={research} />
      <PlanMap plan={plan} research={research} />
      <p className="micro flow-note">{plan.synthetic ? 'Sample data · ' : 'Live · '}{plan.plan.category.label} · {plan.plan.products.length} products · {research ? `${research.sources.length} sources` : 'no sources yet'} · nothing is checked yet.</p>
    </section>}

    {gifts && <GiftShelfView
      shelf={gifts}
      onSearch={nextQuery => window.location.assign(`/cameras?q=${encodeURIComponent(nextQuery)}`)}
      onFlow={nextIntent => window.location.assign(`/cameras?intent=${encodeURIComponent(nextIntent)}`)}
    />}

    <section className="home-next">
      <a className="home-card" href="/cameras">
        <span className="eyebrow">Sourced camera guide</span>
        <h2>Compare cameras with evidence</h2>
        <p>Four weighted criteria, recorded excerpts and a correction flow.</p>
      </a>
      <a className="home-card home-card--quiet" href="/explore">
        <span className="eyebrow">Full discovery tool</span>
        <h2>Plans, leads and local offers</h2>
        <p>Reopen a saved plan, read every lead, or search nearby stock.</p>
      </a>
    </section>
  </main>;
}
