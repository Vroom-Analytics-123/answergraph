import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { EmberActivity, type EmberInfo } from './ShopperPage.tsx';

type Criterion = {
  id: string; label: string; kind: string; origin: 'query' | 'suggested'; why: string;
  value: { text: string | null; number: number | null; unit: string | null; currency: string | null; amount_cents: number | null };
};
type Candidate = { title: string; kind: 'named_model' | 'category_example'; aliases: string[]; reason: string; verified: false };
type Plan = {
  exploration_id: string; version: number; status: string; synthetic: boolean; query: string; created_at: string; replayed?: boolean;
  plan: { category: { id: string; label: string }; products: Candidate[]; criteria: Criterion[]; search_queries: string[]; assumptions: string[]; unknowns: string[] };
  local_offers: { status: string; offers: unknown[]; note: string };
  limits: Record<string, number>;
  ember?: EmberInfo;
  sources?: Lead[];
  sources_status?: { outcome: string; query: string; returned: number; detail?: string | null };
  search_requests?: number;
};
type Lead = {
  source_id: string; kind: 'category_metadata' | 'product_evidence'; query: string; title: string; url: string;
  excerpt: string; observed_at: string; unverified: true; synthetic: boolean;
};
type Research = {
  exploration_id: string; research_version: number; status: 'complete' | 'partial' | 'empty'; synthetic: boolean; created_at: string;
  queries: { kind: string; query: string; outcome: string; returned: number }[];
  sources: Lead[];
  errors: { kind: string; query: string; detail: string | null }[];
  limits: Record<string, number>; search_requests: number; replayed?: boolean;
};
type LocalLead = {
  source_id: string; kind: 'retailer_lead'; title: string; url: string; excerpt: string; observed_at: string;
  unverified: true; synthetic: boolean; price_cents?: number; currency?: string;
};
type LocalResult = { exploration_id: string; status: 'ok' | 'empty'; synthetic: boolean; sources: LocalLead[]; limits: Record<string, number>; search_requests: number; note: string };
type Failure = { source: 'plan' | 'research'; status: number; message: string; queries?: { kind: string; query: string; outcome: string; returned: number }[]; errors?: { kind: string; query: string; detail: string | null }[] };

const word = (value: string) => value.replaceAll('_', ' ');
const host = (url: string) => { try { return new URL(url).hostname; } catch { return url; } };
const KIND: Record<string, string> = { category_metadata: 'Category metadata', product_evidence: 'Product evidence' };
const postcodeHelp = (country: string) => {
  switch (country.trim().toUpperCase()) {
    case 'US': return 'Postcode: ZIP, for example 94612 or 94612-1234.';
    case 'CA': return 'Postcode: for example K1A 0B1.';
    case 'GB': return 'Postcode: for example SW1A 1AA.';
    default: return 'Postcode: city only for this country. Postcodes are supported for US, CA and GB.';
  }
};

const localMessage = (error: string | undefined, kind: string | undefined, country: string) => {
  const code = country.trim().toUpperCase();
  switch (error) {
    case 'consent_required': return 'Consent is required before a local search.';
    case 'invalid_location':
      if (code === 'US') return 'That location was refused. Use a US ZIP such as 94612, or search by city.';
      if (code === 'CA') return 'That postcode is not a valid CA postcode. Check the format or search by city.';
      if (code === 'GB') return 'That postcode is not a valid GB postcode. Check the format or search by city.';
      return 'Local search takes a city and a two-letter country. Postcodes are supported for US, CA and GB.';
    case 'local_search_failed': return `Local search failed · ${word(kind ?? 'unknown')}`;
    case 'operator_sign_in_required': return 'Research requires an operator token.';
    case 'exploration_not_found': return 'That saved exploration was not found.';
    case 'request_too_large': return 'The location request was too large.';
    case 'invalid_arguments': return 'The location request carried an unexpected field.';
    default: return 'The local search could not be completed.';
  }
};

const MESSAGE: Record<string, string> = {
  synthetic_fixture_unavailable: 'This preview has no recorded fixture for that query.',
  personal_data_not_storable: 'A query that looks like an email address or phone number is refused, because the store keeps no personal data.',
  idempotency_conflict: 'That request key was already used for a different query.',
  operator_sign_in_required: 'Research requires an operator token.',
  exploration_not_found: 'That saved exploration was not found.',
  request_too_large: 'The request was too large.',
  invalid_arguments: 'The request carried an unexpected field.',
  invalid_json: 'The request was not valid JSON.',
};

function typed(criterion: Criterion) {
  const { amount_cents: amount, currency, number, unit, text } = criterion.value;
  if (amount != null) return new Intl.NumberFormat('en-US', { style: 'currency', currency: currency ?? 'USD', minimumFractionDigits: 0, maximumFractionDigits: 2 }).format(amount / 100);
  if (number != null) return unit ? `${number} ${unit}` : String(number);
  return text ?? '';
}

/** The saved plan is the only source of the lead graph: a column exists only for a recorded lead kind. */
function LeadGraph({ category, leads, hidden, hiddenNote }: { category: string; leads: Lead[]; hidden?: Set<string>; hiddenNote?: string }) {
  const canvas = useRef<HTMLDivElement>(null);
  const nodes = useRef(new Map<string, HTMLElement>());
  const [paths, setPaths] = useState<{ key: string; d: string }[]>([]);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const columns: { label: string; kind: Lead['kind'] }[] = [
    { label: 'Category leads', kind: 'category_metadata' },
    { label: 'Product leads', kind: 'product_evidence' },
  ];

  useLayoutEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const draw = () => {
      const base = element.getBoundingClientRect();
      const box = (id: string) => {
        const node = nodes.current.get(id);
        if (!node) return null;
        const rect = node.getBoundingClientRect();
        return { x: rect.left - base.left, y: rect.top - base.top, w: rect.width, h: rect.height };
      };
      const from = box('plan');
      const next = from ? leads.flatMap(lead => {
        const to = box(lead.source_id);
        if (!to) return [];
        const x1 = from.x + from.w;
        const y1 = from.y + from.h / 2;
        const x2 = to.x;
        const y2 = to.y + to.h / 2;
        return [{ key: lead.source_id, d: `M${x1},${y1} C${x1 + 40},${y1} ${x2 - 40},${y2} ${x2},${y2}` }];
      }) : [];
      setPaths(next);
      setSize({ width: element.scrollWidth, height: element.scrollHeight });
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(element);
    for (const node of nodes.current.values()) observer.observe(node);
    return () => observer.disconnect();
  }, [leads]);

  const register = (id: string) => (node: HTMLElement | null) => { if (node) nodes.current.set(id, node); };

  return <div className="map-scroll">
    <div className="map-canvas" ref={canvas}>
      <svg className="map-edges" width={size.width} height={size.height} aria-hidden="true" focusable="false">
        <defs><marker id="lead-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" /></marker></defs>
        {paths.map(path => <path key={path.key} d={path.d} className="map-edge" markerEnd="url(#lead-arrow)" />)}
      </svg>
      <div className="map-columns" aria-label="Lead graph" role="group">
        <div className="map-column">
          <p className="map-column-label">Saved plan</p>
          <div className="map-node map-node--intent" ref={register('plan')}>
            <span className="map-node-kind">Plan</span>
            <strong>{category}</strong>
            <span className="map-node-meta">Intent and suggested criteria only. No lead is a verified fact.</span>
          </div>
        </div>
        {columns.map(column => {
          const items = leads.filter(lead => lead.kind === column.kind);
          return <div className="map-column" key={column.kind}>
            <p className="map-column-label">{column.label}</p>
            {items.length === 0
              ? hidden?.has(column.kind)
                ? <div className="map-node map-node--gap"><span className="map-node-kind">On the plan</span><span className="map-node-meta">{hiddenNote}</span></div>
                : <div className="map-node map-node--gap"><span className="map-node-kind">No lead</span><span className="map-node-meta">This search returned nothing usable.</span></div>
              : items.map(lead => <div className="map-node map-node--source" data-testid="lead-node" key={lead.source_id} ref={register(lead.source_id)}>
                <span className="map-node-kind">{KIND[lead.kind]}</span>
                <strong>{lead.title}</strong>
                <span className="map-node-meta">{host(lead.url)} · unverified</span>
              </div>)}
          </div>;
        })}
      </div>
    </div>
  </div>;
}

export function ExplorePage() {
  const [operator, setOperator] = useState(false);
  const [writesAvailable, setWritesAvailable] = useState(true);
  const [mode, setMode] = useState('');
  const [token, setToken] = useState('');
  const [query, setQuery] = useState('cordless vacuum for pet hair under $300');
  const [plan, setPlan] = useState<Plan | null>(null);
  const [research, setResearch] = useState<Research | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const [country, setCountry] = useState('US');
  const [city, setCity] = useState('');
  const [postcode, setPostcode] = useState('');
  const [consent, setConsent] = useState(false);
  const [localResult, setLocalResult] = useState<LocalResult | null>(null);
  const [localNear, setLocalNear] = useState('');
  const [localFailure, setLocalFailure] = useState('');
  const [localBusy, setLocalBusy] = useState(false);
  // Bumped whenever the plan changes, so a local response for an obsolete plan is dropped.
  const planGeneration = useRef(0);

  async function call(path: string, body?: unknown) {
    const response = await fetch(path, body === undefined ? undefined : { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const data = await response.json().catch(() => ({}));
    return { ok: response.ok, status: response.status, data };
  }

  // A saved read needs the operator token, so it is retried after sign-in; the id guard keeps a
  // mount and a sign-in from racing into two reads of the same exploration.
  const loaded = useRef<string | null>(null);
  const savedId = () => window.location.pathname.match(/^\/explore\/([^/]+)\/?$/)?.[1];

  async function readSaved() {
    const raw = savedId();
    if (!raw) return;
    const id = decodeURIComponent(raw);
    if (loaded.current === id) return;
    loaded.current = id;
    const saved = await call(`/api/explore/${id}`);
    if (!saved.ok) {
      loaded.current = null;
      setFailure(saved.status === 401
        ? { source: 'plan', status: 401, message: 'Sign in to read this saved exploration' }
        : { source: 'plan', status: saved.status, message: MESSAGE[saved.data.error] ?? 'That saved exploration could not be read.' });
      return;
    }
    setPlan(saved.data);
    setQuery(saved.data.query);
    setFailure(null);
    planGeneration.current += 1;
    setLocalResult(null); setLocalNear(''); setLocalFailure(''); setLocalBusy(false);
    const leads = await call(`/api/explore/${id}/research`);
    if (leads.ok) setResearch(leads.data);
    else if (leads.status !== 404) setFailure({ source: 'research', status: leads.status, message: MESSAGE[leads.data.error] ?? 'The saved leads could not be read.' });
  }

  useEffect(() => {
    let active = true;
    // Read once and clear, so the private intent never lingers in this tab.
    const handed = sessionStorage.getItem('answergraph:intent');
    if (handed) { sessionStorage.removeItem('answergraph:intent'); setQuery(handed); }
    void call('/api/research/status').then(status => {
      if (!active) return;
      const authorized = Boolean(status.data.authorized) || Boolean(status.data.public_writes);
      setOperator(authorized);
      setMode(status.data.mode ?? '');
      const writable = status.data.writes_available !== false;
      setWritesAvailable(writable);
      if (authorized) void readSaved();
      else if (!writable) {
        if (savedId()) setFailure({ source: 'plan', status: 0, message: 'Product exploration is unavailable on this host, so this saved plan cannot be read here.' });
      } else if (savedId()) setFailure({ source: 'plan', status: 401, message: 'Sign in to read this saved exploration' });
    }).catch(() => {});
    return () => { active = false; };
  }, []);

  async function work(action: () => Promise<void>) {
    setBusy(true); setFailure(null);
    try { await action(); } catch { setFailure({ source: 'plan', status: 0, message: 'The request could not be sent.' }); }
    finally { setBusy(false); }
  }

  async function signIn() {
    await work(async () => {
      const response = await fetch('/api/operator/sign-in', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ token }) });
      if (!response.ok) throw new Error('sign-in failed');
      const status = await call('/api/research/status');
      if (!status.data.authorized) throw new Error('no session');
      setToken(''); setOperator(true); setMode(status.data.mode ?? '');
      await readSaved();
    });
  }

  async function explore() {
    await work(async () => {
      const outcome = await call('/api/explore/plan', { query });
      if (!outcome.ok) {
        setPlan(null); setResearch(null);
        setFailure({ source: 'plan', status: outcome.status, message: MESSAGE[outcome.data.error] ?? 'The plan could not be created.' });
        return;
      }
      setPlan(outcome.data); setResearch(null);
      planGeneration.current += 1;
      setLocalResult(null); setLocalNear(''); setLocalFailure(''); setConsent(false); setLocalBusy(false);
      window.history.pushState(null, '', `/explore/${outcome.data.exploration_id}`);
    });
  }

  async function retrieve() {
    if (!plan) return;
    await work(async () => {
      const outcome = await call(`/api/explore/${encodeURIComponent(plan.exploration_id)}/research`, {});
      if (outcome.ok) { setResearch(outcome.data); return; }
      setResearch(null);
      setFailure({
        source: 'research', status: outcome.status,
        message: outcome.data.error === 'search_failed' ? 'Both searches failed. Nothing was saved.' : MESSAGE[outcome.data.error] ?? 'The leads could not be retrieved.',
        queries: outcome.data.queries, errors: outcome.data.errors,
      });
    });
  }

  // The location lives only in this component's state: not in the URL, not in storage, and gone
  // when the page reloads. A repeat search runs again rather than replaying anything.
  async function searchLocal() {
    if (!plan) return;
    const generation = planGeneration.current;
    const near = [city.trim(), postcode.trim()].filter(Boolean).join(' ');
    setLocalBusy(true); setLocalFailure('');
    try {
      const body: Record<string, unknown> = { country: country.trim().toUpperCase(), consent: true };
      if (city.trim()) body.city = city.trim();
      if (postcode.trim()) body.postcode = postcode.trim();
      const outcome = await call(`/api/explore/${encodeURIComponent(plan.exploration_id)}/local-offers`, body);
      // A different plan was created while this search ran: its leads belong to neither plan.
      if (planGeneration.current !== generation) return;
      if (outcome.ok) { setLocalResult(outcome.data); setLocalNear(`${near}, ${country.trim().toUpperCase()}`); return; }
      setLocalResult(null); setLocalNear('');
      setLocalFailure(localMessage(outcome.data.error, outcome.data.kind, country));
    } catch {
      if (planGeneration.current !== generation) return;
      setLocalFailure('The local search could not be sent.');
    } finally {
      if (planGeneration.current === generation) setLocalBusy(false);
    }
  }

  // Research returns the canonical union, which includes pages saved with the plan; this filters
  // them out for display so one page is never shown twice, and remembers what was filtered.
  const planLeads = [...new Map((plan?.sources ?? []).map(lead => [lead.url, lead])).values()];
  const planUrls = new Set(planLeads.map(lead => lead.url));
  const researchLeads = (research?.sources ?? []).filter(lead => !planUrls.has(lead.url));
  const hidden = (research?.sources ?? []).filter(lead => planUrls.has(lead.url));
  // The columns say "category"/"product" while leads say category_metadata/product_evidence.
  const hiddenKinds = new Set(hidden.flatMap(lead => lead.kind === 'product_evidence' ? ['product', 'product_evidence'] : ['category', 'category_metadata']));
  const hiddenNote = hidden.length > 0 ? 'Already shown with the plan; not repeated here.' : undefined;

  const planLeadsStatus = (() => {
    const status = plan?.sources_status;
    if (!status) return '';
    const found = planLeads.length;
    const replay = plan?.replayed ? ' · Replayed from the saved plan · 0 searches' : '';
    if (status.outcome === 'ok') return `${found} unverified ${found === 1 ? 'lead' : 'leads'} for “${status.query}”${replay}`;
    if (status.outcome === 'empty') return `No leads for this query yet — the search ran and returned nothing${replay}`;
    if (status.outcome === 'no_usable_results') return `The search returned records but no usable lead, so none is shown${replay}`;
    return `Plan search failed · ${word(status.outcome)}. Research can try again${replay}`;
  })();

  const statusWord = research ? { complete: 'Research complete', partial: 'Research partial', empty: 'Research empty' }[research.status] : '';
  const narrow = typeof window !== 'undefined' && window.matchMedia('(max-width: 700px)').matches;

  return <main className="shopper explore">
    <header><a className="wordmark" href="/">Answer<span>Graph</span><b>Evidence before answers.</b></a><span className="offline">EXPLORATION PREVIEW</span></header>

    <section className="explore-intro">
      <p className="eyebrow">Explore / Plan, then retrieve</p>
      <h1>Start with a product, not a guess.</h1>
      <p className="lede">{writesAvailable
        ? 'Describe what you want to buy. You get a typed plan first, then you choose whether to retrieve leads. Every lead stays unverified until an exact source is read.'
        : 'Product exploration is unavailable on this host, including saved plans and leads. The public saved camera guides are still readable.'}</p>
      {!writesAvailable ? <p className="micro">Read-only snapshot: product exploration, including saved plans and leads, is unavailable on this host because no operator token is configured. <a href="/">Browse saved camera guides</a>.</p> : !operator ? <form onSubmit={event => { event.preventDefault(); void signIn(); }}><label>Research operator token<input type="password" autoComplete="off" value={token} onChange={event => setToken(event.target.value)} required /></label><button disabled={busy} type="submit">Enable research</button><p className="micro">Research requires an operator token to protect the search and model budget. Reading a saved exploration also requires it.</p></form> : <p className="research-enabled">Research enabled · {mode === 'synthetic' ? 'synthetic test mode' : 'live mode · budget capped'}</p>}

      {writesAvailable && <form className="explore-form" onSubmit={event => { event.preventDefault(); void explore(); }}>
        <label>What product are you exploring?<input value={query} onChange={event => setQuery(event.target.value)} required maxLength={512} /></label>
        <button type="submit" disabled={busy || !operator}>Plan exploration</button>
      </form>}
      {writesAvailable && <p className="micro">Planning makes one model request and no search. It stores the plan, never your location.</p>}
    </section>

    {failure && failure.source === 'plan' && <p className="explore-alert" role="alert">{failure.message}</p>}

    {plan && <section className="explore-plan" aria-label="Exploration plan">
      <div className="map-head"><div><p className="eyebrow">01 / Plan</p><h2>{plan.plan.category.label}</h2></div>{plan.synthetic && <p className="map-fixture">Synthetic plan · fixture model output</p>}</div>
      <p className="map-caveat">A plan is intent plus suggestions. It names what to research; it is not a result. Candidates and criteria are unverified, and no price, stock or measured specification is stated anywhere below.</p>
      {plan.ember && <EmberActivity info={plan.ember} />}

      <h3 className="explore-heading">Criteria</h3>
      <ul className="explore-criteria">
        {plan.plan.criteria.map(criterion => <li key={criterion.id} data-origin={criterion.origin}>
          <span className={`origin origin--${criterion.origin}`}>{criterion.origin === 'query' ? 'You said' : 'Suggested'}</span>
          <strong>{criterion.label}</strong>
          <span className="explore-value">{typed(criterion)}</span>
          <p>{criterion.why}</p>
        </li>)}
      </ul>

      <h3 className="explore-heading">Candidate products</h3>
      <ul className="explore-candidates">
        {plan.plan.products.map(candidate => <li key={candidate.title} data-testid="plan-candidate">
          <span className="origin origin--unverified">unverified</span>
          <strong>{candidate.title}</strong>
          <span className="explore-value">{candidate.kind === 'named_model' ? 'Named model' : 'Category example'}{candidate.aliases.length > 0 ? ` · also ${candidate.aliases.join(', ')}` : ''}</span>
          <p>{candidate.reason}</p>
        </li>)}
      </ul>

      <div className="explore-notes">
        <div><h4>Assumptions</h4><ul>{plan.plan.assumptions.map(note => <li key={note}>{note}</li>)}</ul></div>
        <div><h4>Still unknown</h4><ul>{plan.plan.unknowns.map(note => <li key={note}>{note}</li>)}</ul></div>
      </div>
      {plan.sources_status && <div className="plan-leads" role="region" aria-label="Plan leads">
        <p className="eyebrow">Plan leads · one search of the plan's first query</p>
        <p className={`research-status${plan.sources_status.outcome === 'ok' ? '' : plan.sources_status.outcome === 'empty' || plan.sources_status.outcome === 'no_usable_results' ? ' plan-leads-status--empty' : ' plan-leads-status--failed'}`} data-testid="plan-leads-status">{planLeadsStatus}</p>
        {planLeads.length > 0 && <ul className="local-leads">
          {planLeads.map(lead => <li key={lead.source_id} data-testid="plan-lead">
            <span className="origin origin--unverified">unverified lead</span>
            {lead.synthetic && <span className="origin origin--synthetic">synthetic</span>}
            <strong>{lead.title}</strong>
            <p>{lead.excerpt}</p>
            <p className="lead-meta">Plan lead · observed {lead.observed_at}</p>
            <a href={lead.url} target="_blank" rel="noreferrer">Open source · {host(lead.url)}</a>
          </li>)}
        </ul>}
        <p className="micro">A lead is a dated search result, not a confirmed fact, price or stock level. Research can look further.</p>
      </div>}

      <p className="micro">Searches queued for this plan: {plan.plan.search_queries.map(word).join(' · ')}. Local offers are not part of this preview; {plan.local_offers.note.toLowerCase()}</p>
      <button type="button" disabled={busy || !operator} onClick={() => void retrieve()}>Research these leads</button>
      <p className="micro">Retrieval runs at most two free searches, one for category context and one for product evidence. It makes no model call and sends no location. Later visits replay the saved leads.</p>
    </section>}

    {failure && failure.source === 'research' && <section className="explore-research" aria-label="Research leads">
      <p className="explore-alert" role="alert">{failure.message}</p>
      {failure.queries && <ul className="explore-queries">{failure.queries.map(entry => <li key={`${entry.kind}:${entry.query}`} data-testid="research-query">{word(entry.kind)} · {entry.query} · {word(entry.outcome)}</li>)}</ul>}
      {failure.errors?.some(entry => entry.detail) && <ul className="explore-errors">{failure.errors.map(entry => <li key={`${entry.kind}:${entry.query}`} data-testid="research-error">Search error: {word(entry.kind)}{entry.detail ? ` · ${entry.detail}` : ''}</li>)}</ul>}
      <p className="micro">The plan is still saved; only the leads are missing. Retrying runs the same two searches again.</p>
    </section>}

    {research && <section className="explore-research" aria-label="Research leads">
      <div className="map-head"><div><p className="eyebrow">02 / Leads</p><h2>{statusWord}</h2></div>{research.synthetic && <p className="map-fixture">Synthetic leads · fixture search results</p>}</div>
      <p className="research-status">{research.replayed ? `Replayed from the saved exploration · ${research.search_requests} searches` : `Retrieved just now · ${research.search_requests} searches`}</p>
      <p className="map-caveat">Every item below is an unverified lead. There are no prices, stock levels or ratings here, and {research.synthetic ? 'these are synthetic fixtures, not live search results' : 'a lead is not a verified fact'}.</p>

      <ul className="explore-queries">{research.queries.map(entry => <li key={`${entry.kind}:${entry.query}`} data-testid="research-query">{word(entry.kind)} · {entry.query} · {word(entry.outcome)} · {entry.returned} returned</li>)}</ul>
      {research.errors.some(entry => entry.detail) && <ul className="explore-errors">{research.errors.map(entry => <li key={`${entry.kind}:${entry.query}`} data-testid="research-error">Search error: {word(entry.kind)}{entry.detail ? ` · ${entry.detail}` : ''}</li>)}</ul>}

      {researchLeads.length === 0
        ? hiddenNote
          // Everything research returned is already on the plan: not a failure, and not new evidence.
          ? <p className="local-empty" role="status">Every page this research returned is already shown with the plan above; there is nothing new to show.</p>
          : <p className="explore-alert" role="status">No usable leads. This is not a success: the searches ran and returned nothing worth showing.</p>
        : <>
          <LeadGraph category={plan?.plan.category.label ?? research.exploration_id} leads={researchLeads} hidden={hiddenKinds} hiddenNote={hiddenNote} />
          <details className="map-list" open={narrow}>
            <summary>Read the leads as a list</summary>
            <ul aria-label="Leads as a list">
              {researchLeads.map(lead => <li key={lead.source_id} data-testid="lead" data-kind={lead.kind}>
                <span className="origin origin--unverified">unverified lead</span>
                {lead.synthetic && <span className="origin origin--synthetic">synthetic</span>}
                <strong data-testid="lead-title">{lead.title}</strong>
                <p>{lead.excerpt}</p>
                <p className="lead-meta">{KIND[lead.kind]} · queried “{lead.query}” · observed {lead.observed_at}</p>
                <a href={lead.url} target="_blank" rel="noreferrer">Open source · {host(lead.url)}</a>
              </li>)}
            </ul>
          </details>
        </>}
    </section>}

    {plan && <section className="explore-local" aria-label="Local leads">
      <div className="map-head"><div><p className="eyebrow">03 / Local leads</p><h2>Look near you, if you choose.</h2></div>{localResult?.synthetic && <p className="map-fixture">Synthetic leads · fixture search results</p>}</div>
      <p className="map-caveat">Optional and explicit. Nothing is sent until you agree, and the place you type stays on this page: it is not in the URL, AnswerGraph does not store it, and it is not remembered after a reload. The search query goes to Exa, the outbound search provider. Prices come only from a snippet that states one exact amount, and a price is not a stock guarantee.</p>
      <div className="local-form">
        <label>Country<input value={country} maxLength={2} placeholder="US" onChange={event => { setCountry(event.target.value.toUpperCase()); setConsent(false); }} /></label>
        <label>City<input value={city} onChange={event => { setCity(event.target.value); setConsent(false); }} /></label>
        <label>Postcode<input value={postcode} onChange={event => { setPostcode(event.target.value); setConsent(false); }} /></label>
      </div>
      <p className="micro">{postcodeHelp(country)}</p>
      <label className="local-consent"><input type="checkbox" checked={consent} onChange={event => setConsent(event.target.checked)} /> I agree to send this coarse location for one retailer search. AnswerGraph does not store it.</label>
      <button type="button" disabled={localBusy || !operator || !consent || !(city.trim() || postcode.trim())} onClick={() => void searchLocal()}>Search local offers</button>
      <p className="micro">Searches again if you repeat it, and reloading loses these leads. AnswerGraph does not store this location.</p>

      {localFailure && <p className="explore-alert" role="alert">{localFailure}</p>}
      {localResult && <div className="local-results">
        <p className="research-status">Searched near {localNear} · {localResult.search_requests} search</p>
        {localResult.status === 'empty'
          ? <p className="local-empty" role="status">No local leads. The search ran and found nothing usable; this is not an error.</p>
          : <ul className="local-leads">
            {localResult.sources.map(lead => <li key={lead.source_id} data-testid="local-lead">
              <span className="origin origin--unverified">unverified lead</span>
              {lead.synthetic && <span className="origin origin--synthetic">synthetic</span>}
              <strong>{lead.title}</strong>
              <p>{lead.excerpt}</p>
              <p className="lead-meta">Retailer lead · observed {lead.observed_at}</p>
              <p className="local-price">{lead.price_cents == null || !lead.currency
                ? 'Price not stated'
                : new Intl.NumberFormat('en-US', { style: 'currency', currency: lead.currency, currencyDisplay: 'code' }).format(lead.price_cents / 100)}</p>
              <a href={lead.url} target="_blank" rel="noreferrer">Open retailer · {host(lead.url)}</a>
            </li>)}
          </ul>}
        <p className="micro">{localResult.note}</p>
      </div>}
    </section>}
  </main>;
}
