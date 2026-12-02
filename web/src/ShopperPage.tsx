import { useEffect, useState } from 'react';
import { EvidenceMap } from './EvidenceMap.tsx';
import { GuideFlow } from './GuideFlow.tsx';

type Answer = { question: string; value: string };
type Question = { id: string; prompt: string; options: { value: string; label: string }[] };
type Resolution = {
  status: string; questions: Question[]; coverage_note: string | null;
  constraints: { budget_max_usd_cents: number | null; priority: string | null } | null;
  assumptions: { note: string }[];
};
type Camera = {
  name: string; label?: string; description: string; price_cents: number | null; price_current: boolean; weight_g: number | null;
  megapixels: number | null; fps_4k: number | null; ibis_stops: number | null;
  spec_source: string; price_source: string | null; stabilization_note: string; video_note: string;
  evidence: { predicate: string; summary: string; source_url?: string; source_excerpt?: string }[];
};
export type EmberInfo = { model?: string; mode?: string; purpose?: string; trace_id?: string; cost?: string | null; cost_usd?: string | null; network_attempts?: number };
type Guide = { guide_id: string; version: number; view: Result; reason: string; render_hash: string };
type Gift = {
  id: string; name: string; blurb: string; photo: { src: string; credit: string; page: string; fit: 'cover' | 'contain' } | null;
  price: { cents: number; source: string; observed_at: string } | null;
  specs: { label: string; value: string; source: string }[];
};
type GiftFlow = { supported: boolean; intent: string | null };
export type GiftShelf = { observed_at: string; note: string; limit: string; categories: { name: string; flow: GiftFlow; products: Gift[] }[] };
type Result = {
  source_checked_at?: string; evaluated_at?: string;
  ember?: EmberInfo;
  sources?: { url: string; publisher?: string; retrieved_at?: string; content_hash?: string; license?: string; error?: string }[];
  source_errors?: { url: string; error: string }[];
  limitations?: string[];
  resolution: Resolution; catalog?: Record<string, Camera>;
  ranking?: {
    explanation: string; ranking: string;
    candidates: { subject_id: string; score: number; coverage_percent: number; criteria: { criterion: string; known: boolean; weight_percent: number }[]; uncertain: string[] }[];
    excluded: { subject_id: string; reason: string }[];
    weights: { criterion: string; weight_percent: number }[];
  };
};
const priorities = [
  ['portability', 'Travel light'], ['video_quality', 'Video'],
  ['image_quality', 'Photo detail'], ['low_light', 'Stabilization'],
];
const money = (cents: number) => new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' }).format(cents / 100);
const reason = (value: string) => value.replaceAll('_', ' ');
/** One saved guide becomes one card, and every value on it is read from that saved version. */
function answerCard(guide: Guide) {
  const { view } = guide;
  const top = view.ranking?.candidates?.[0];
  const camera = top ? view.catalog?.[top.subject_id] : undefined;
  const constraints = view.resolution?.constraints;
  const evidence = Object.values(view.catalog ?? {}).reduce((total, item) => total + item.evidence.length, 0);
  // The card names the whole shortlist, not only the pick, so the guide's options are visible
  // before it is opened. Names come from the saved catalog, in the saved rank order.
  const options = (view.ranking?.candidates ?? []).map(candidate => {
    const item = view.catalog?.[candidate.subject_id];
    return item ? item.label ?? item.name : candidate.subject_id;
  });
  return {
    title: camera ? camera.label ?? camera.name : 'No cameras fit this budget',
    options,
    meta: [constraints?.priority ? reason(constraints.priority) : 'No priority recorded', constraints?.budget_max_usd_cents == null ? 'no budget ceiling' : `budget ${money(constraints.budget_max_usd_cents)}`].join(' · '),
    facts: top ? `${top.coverage_percent}% known · ${evidence} facts` : `${view.ranking?.excluded.length ?? 0} left out with a reason`,
  };
}
const host = (url: string) => { try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return url; } };
/** Gift candidates: every value is a manufacturer fact, and every card names the page it came from. */
export function GiftShelfView({ shelf, onSearch, onFlow }: { shelf: GiftShelf; onSearch: (query: string) => void; onFlow: (intent: string) => void }) {
  const count = shelf.categories.reduce((total, category) => total + category.products.length, 0);
  return <section className="gifts" aria-label="Gift ideas">
    <div className="gifts-head">
      <p className="eyebrow">Gift ideas · {count} researched products</p>
      <h2>Real products. Every fact cites its page.</h2>
      <p className="gift-note">Prices were read {shelf.observed_at} · photos are real photos of the exact product; a card with no free photo shows none</p>
      {/* The flow's own limit, so the shelf never implies a comparison it cannot run. */}
      <p className="gift-limit">Ranked guides: {shelf.limit}</p>
      <details className="gift-about"><summary>How this shelf is sourced</summary><p>{shelf.note}</p></details>
    </div>
    {shelf.categories.map(category => <div className="gift-category" key={category.name}>
      <div className="gift-category-head"><h3>{category.name}</h3>
        {/* Only a category the engine resolves gets an action; a gift never guesses its own way in. */}
        {category.flow.supported && <button type="button" onClick={() => onFlow(category.flow.intent ?? category.name)}>Compare in the guide flow</button>}
      </div>
      <div className="gift-grid">{category.products.map(product => {
        const sources = [...new Set([...product.specs.map(spec => spec.source), ...(product.price ? [product.price.source] : [])])];
        return <article className="gift-card" data-testid="gift-card" key={product.id}>
          {product.photo
            ? <img className="gift-photo" src={product.photo.src} alt={`Photo of ${product.name}`} width={960} height={960} loading="lazy" style={{ objectFit: product.photo.fit }} />
            : <p className="gift-photo-none">No free photo of this model</p>}
          <div className="gift-top"><strong>{product.name}</strong>{product.price ? <span>{money(product.price.cents)}</span> : <span className="gift-unpriced">Price not verified</span>}</div>
          <p className="gift-blurb">{product.blurb}</p>
          <dl className="gift-specs">{product.specs.map(spec => <div key={spec.label}><dt>{spec.label}</dt><dd>{spec.value}</dd></div>)}</dl>
          <div className="gift-actions"><button type="button" onClick={() => onSearch(product.name)}>Search saved guides</button></div>
          <div className="gift-sources">{sources.map(source => <a key={source} href={source} target="_blank" rel="noreferrer">{host(source)} ↗</a>)}</div>
          {product.photo && <p className="gift-credit"><a href={product.photo.page} target="_blank" rel="noreferrer">Photo: {product.photo.credit}</a></p>}
        </article>;
      })}</div>
    </div>)}
  </section>;
}
function savedView(view: Result): Result {
  return { ...view, catalog: Object.fromEntries(Object.entries(view.catalog ?? {}).map(([id, camera]) => [id, { ...camera, name: camera.label ?? camera.name }])) };
}

export function EmberActivity({ info }: { info: EmberInfo }) {
  const cost = info.cost ?? info.cost_usd;
  return <p className="ember-activity">AI {info.model ?? 'muse-ember-1.0'} · {({ planning: 'reading your request', extraction: 'reading the sources', evaluation: 'checking a correction' } as Record<string, string>)[info.purpose ?? ''] ?? info.purpose} · {info.mode === 'synthetic' ? 'test run' : 'live'} · ref {info.trace_id ?? 'not sent'} · {cost == null ? 'cost unconfirmed' : `${info.mode === 'synthetic' ? 'simulated ' : ''}$${cost}`} · {info.network_attempts ?? 0} {info.mode === 'synthetic' ? 'test' : 'network'} attempts</p>;
}

export function ShopperPage() {
  const [intent, setIntent] = useState('A camera for travel');
  const [answers, setAnswers] = useState<Answer[]>([]);
  const [result, setResult] = useState<Result | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [guide, setGuide] = useState<Guide | null>(null);
  const [operator, setOperator] = useState(false);
  const [writesAvailable, setWritesAvailable] = useState(false);
  const [mode, setMode] = useState('');
  const [token, setToken] = useState('');
  const [search, setSearch] = useState('');
  const [savedGuides, setSavedGuides] = useState<Guide[]>([]);
  const [gifts, setGifts] = useState<GiftShelf | null>(null);
  const [searched, setSearched] = useState(false);
  const [decision, setDecision] = useState<{ decision: string; reasoning?: string; reason?: string; ember?: EmberInfo } | null>(null);
  const [correctionValue, setCorrectionValue] = useState('5.5');
  const [correctionSubject, setCorrectionSubject] = useState('sony-a6700-body');
  const [correctionPredicate, setCorrectionPredicate] = useState('ibis_stops');
  const [correctionUrl, setCorrectionUrl] = useState('https://en.wikipedia.org/wiki/Sony_%CE%B16700');

  async function api(path: string, body?: unknown) {
    const response = await fetch(path, body === undefined ? undefined : { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const data = await response.json();
    if (!response.ok) throw new Error(typeof data.error === 'string' ? data.error : 'Request failed. No change was published.');
    return data;
  }
  useEffect(() => {
    let active = true;
    // A link from the home shelf carries one query and no personal text; the address is cleaned
    // immediately so a reload runs nothing twice.
    const handed = new URLSearchParams(window.location.search);
    const handedQuery = handed.get('q');
    const handedIntent = handed.get('intent');
    if (handedQuery || handedIntent) window.history.replaceState(null, '', '/cameras');

    void api('/api/research/status').then(status => { if (active) { setOperator(Boolean(status.authorized) || Boolean(status.public_writes)); setMode(status.mode); setWritesAvailable(status.writes_available); } }).catch(() => {});
    // Saved guides are a public read, so the gallery loads without an operator session. A handed
    // query fills the gallery itself, so the unfiltered list is skipped rather than racing it.
    if (!handedQuery) void api('/api/find_guides?query=').then((data: { guides: Guide[] }) => { if (active) setSavedGuides(data.guides); }).catch(() => {});
    // Curated manufacturer facts: a public read with no model call.
    void api('/api/gifts').then((data: GiftShelf) => { if (active) setGifts(data); }).catch(() => {});
    const match = window.location.pathname.match(/^\/g\/([^/]+)(?:\/v\/(\d+))?\/?$/);
    if (match) void api(`/api/get_guide/${encodeURIComponent(match[1])}${match[2] ? `/v/${match[2]}` : ''}`).then((saved: Guide) => {
      if (active) { setGuide(saved); setResult(savedView(saved.view)); }
    }).catch(failure => { if (active) setError(String(failure)); });
    if (handedQuery) {
      setSearch(handedQuery);
      void api(`/api/find_guides?query=${encodeURIComponent(handedQuery)}`).then((data: { guides: Guide[] }) => {
        if (!active) return;
        setSavedGuides(data.guides); setSearched(true);
        window.setTimeout(() => document.querySelector('.answers')?.scrollIntoView({ behavior: 'smooth', block: 'start' }), 0);
      }).catch(() => {});
    }
    if (handedIntent) { setIntent(handedIntent); void compare([], handedIntent); }
    return () => { active = false; };
  }, []);

  async function work(action: () => Promise<void>) {
    setBusy(true); setError('');
    try { await action(); } catch (failure) { setError(failure instanceof Error ? failure.message : 'Request failed.'); }
    finally { setBusy(false); }
  }
  async function signIn() {
    await work(async () => {
      const response = await fetch('/api/operator/sign-in', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ token }) });
      if (!response.ok) throw new Error('Operator sign-in failed. Check the token.');
      const status = await api('/api/research/status');
      if (!status.authorized) throw new Error('Operator session could not be established.');
      setToken(''); setOperator(true); setMode(status.mode);
    });
  }
  async function build() {
    await work(async () => {
      const built = await api('/api/build_guide', { intent, answers: answers.filter(entry => entry.value !== 'skip'), skipped: answers.filter(entry => entry.value === 'skip').map(entry => entry.question), idempotency_key: crypto.randomUUID() });
      if (!built.guide) { setResult(built); return; }
      const saved = built.guide as Guide;
      setGuide(saved); setResult(savedView(saved.view)); setDecision(null);
      // The new version is a saved answer now, so it takes its place in the gallery immediately.
      setSavedGuides(current => [saved, ...current.filter(item => item.guide_id !== saved.guide_id)]);
      window.history.pushState(null, '', `/g/${saved.guide_id}`);
    });
  }

  async function compare(next: Answer[], nextIntent = intent) {
    setBusy(true); setError('');
    try {
      const response = await fetch('/api/demo/compare', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ intent: nextIntent, answers: next.filter(entry => entry.value !== 'skip'), skipped: next.filter(entry => entry.value === 'skip').map(entry => entry.question) }),
      });
      if (!response.ok) throw new Error('Comparison could not be completed. Please try again.');
      setResult(await response.json() as Result);
      setGuide(null); setDecision(null);
      window.history.replaceState(null, '', '/');
      setAnswers(next);
    } catch (failure) { setError(failure instanceof Error ? failure.message : 'Unable to connect.'); }
    finally { setBusy(false); }
  }
  function answer(question: string, value: string) {
    setAnswers(current => [...current.filter(entry => entry.question !== question), { question, value }]);
  }
  /** A gift enters the flow the engine resolves; an uncovered category is never handed one. */
  function giftFlow(nextIntent: string) {
    setIntent(nextIntent); setAnswers([]); setGuide(null); setDecision(null);
    void compare([], nextIntent);
  }
  /** Saved answers are a public read, so a card can ask this host what it already holds. */
  function giftSearch(query: string) {
    setSearch(query);
    void work(async () => { const data = await api(`/api/find_guides?query=${encodeURIComponent(query)}`); setSavedGuides(data.guides); setSearched(true); });
    window.setTimeout(() => document.querySelector('.answers')?.scrollIntoView({ behavior: 'smooth', block: 'start' }), 0);
  }
  const ranking = result?.ranking;
  const ready = Boolean(ranking);
  return <main className="shopper">
    <header><a className="wordmark" href="/" aria-label="AnswerGraph home">a<span>g</span><b>AnswerGraph</b></a><span>Evidence before answers.</span><span className="offline">Every claim linked</span><a className="nav-link" href="/explore">Explore a product</a></header>
    {/* The banner reports the mode it is actually running in, never a promise. */}
    <div className="demo-notice">{guide ? `${result?.ember?.mode === 'synthetic' ? 'SAMPLE GUIDE' : 'LIVE GUIDE'} · ${guide.guide_id} · check each source yourself` : mode === 'live' ? 'LIVE · searched and read just now · every claim linked' : 'Sample guide · test data'}</div>
    <section className="shopper-intro">
      <p className="eyebrow"><span /> Guides you can check</p>
      <h1>Answers you can check.<br /><em>Before you buy.</em></h1>
      <p className="lede">Every claim comes with the page it came from,<br className="desktop-break" /> so you can check it yourself.</p>
      <form onSubmit={event => { event.preventDefault(); setAnswers([]); void compare([]); }}>
        <label htmlFor="intent">What are you looking for?</label>
        <div className="intent-row"><input id="intent" value={intent} disabled={busy} maxLength={1000} required onChange={event => { setIntent(event.target.value); setResult(null); setGuide(null); setDecision(null); setAnswers([]); }} placeholder="A camera for travel" /><button disabled={busy} type="submit">{busy ? 'Working…' : 'Find my camera'} <span aria-hidden="true">↗</span></button></div>
      </form>
      <p className="micro">Cameras only for now. No sign-up. No paid placements.</p>
    </section>
    {gifts && <GiftShelfView shelf={gifts} onSearch={giftSearch} onFlow={giftFlow} />}
    {(savedGuides.length > 0 || searched) && <section className="answers" aria-label="Saved answers">
      <div className="answers-head">
        <div><p className="eyebrow">Saved answers · {savedGuides.length}</p><h2>Already researched. Open a guide.</h2><p>Each card is one saved guide. It shows only what that saved copy recorded.</p></div>
        <form className="saved-search" onSubmit={event => { event.preventDefault(); void work(async () => { const data = await api(`/api/find_guides?query=${encodeURIComponent(search)}`); setSavedGuides(data.guides); setSearched(true); }); }}><label>Search saved guides<input value={search} onChange={event => setSearch(event.target.value)} maxLength={200} placeholder="camera, video, photo" /></label><button disabled={busy} type="submit">Search guides</button></form>
      </div>
      <div className="answer-grid" aria-label="Saved guide search results">
        {savedGuides.length === 0
          ? <p className="answer-empty">No saved guides match. Build a supported camera guide above.</p>
          : savedGuides.map(guide => { const card = answerCard(guide); return <a className="answer-card" key={guide.guide_id} href={`/g/${guide.guide_id}`}>
            <span className="answer-top"><span className="answer-version">v{guide.version}</span><span>{card.facts}</span></span>
            <strong>{card.title}</strong>
            {card.options.length > 0 && <span className="answer-options">Options: {card.options.join(' · ')}</span>}
            <span className="answer-meta">{card.meta}</span>
            <span className="answer-open">Open guide <span aria-hidden="true">↗</span></span>
          </a>; })}
      </div>
    </section>}
    <section className="audience-pitch" aria-label="For buyers and experts">
      <div><p className="eyebrow">For buyers · Available now</p><h2>Start with the sources. Not from scratch.</h2><p>Open the facts behind each camera, see what is still missing, and change what matters to you. The order updates without asking an AI again.</p><p className="micro">Every source shows the day we read it. We do not promise it is still current.</p></div>
      <div><p className="eyebrow">For experts · Not available yet</p><h2>Make your experience count.</h2><p>One day, people who know a product can add what they learned and be credited for it.</p><p className="micro">None of this exists yet: no profiles, no rewards, no free products. If it ever does, gifts and sponsorship will be disclosed.</p></div>
    </section>
    {error && <p className="error" role="alert">{error}</p>}
    <section className="research-tools" aria-label="Research and saved guides">
      <div><p className="eyebrow">From a quick look to a saved guide</p><h2>Research once. Check every claim.</h2><p>Build fetches the three camera pages we support, reads the facts, and saves them as your guide. Pages that fail stay listed as failed.</p></div>
      {!writesAvailable ? <p className="micro">Read-only snapshot: search saved guides, inspect sources and change priorities. New research and corrections are disabled on this host.</p> : !operator ? <form onSubmit={event => { event.preventDefault(); void signIn(); }}><label>Research operator token<input type="password" autoComplete="off" value={token} onChange={event => setToken(event.target.value)} required /></label><button disabled={busy} type="submit">Enable research</button><p className="micro">Reading is open to everyone. Research and corrections need the operator token because they cost money.</p></form> : <p className="research-enabled">Research enabled · {mode === 'synthetic' ? 'test mode' : 'live mode · budget capped'}</p>}
      {writesAvailable && ready && !guide && <button disabled={busy || !operator} onClick={() => void build()}>Build sourced guide</button>}
      {busy && <p role="status">Working… we are reading the sources. Nothing is saved until the checks pass.</p>}
      <details className="agent-connect"><summary>Use AnswerGraph from Claude or another AI agent</summary><p>If your AI assistant can add a web tool, point it at this address. It can search saved guides and read their sources without spending anything.</p><code>{window.location.origin}/mcp</code><p>In Claude, add it under Customize → Connectors → Add custom connector. This copy runs on a laptop, so Claude’s cloud cannot reach it; use a deployed address instead.</p><p>Sources can be wrong. We link them so you can judge for yourself.</p></details>
    </section>
    {guide && <section className="guide-accountability" aria-label="Saved guide accountability"><p>Saved guide · version {guide.version}</p><p><a href={`/g/${guide.guide_id}/v/${guide.version}`}>Permanent copy ↗</a> · saved with our review steps</p>{/* The flow replaces the paragraphs that used to explain it: four steps, then one honest line. */}<GuideFlow mode={result?.ember?.mode} sources={result?.sources?.filter(source => !source.error).length ?? 0} facts={Object.values(result?.catalog ?? {}).reduce((total, item) => total + item.evidence.length, 0)} />{result?.ember && <div aria-label="Ember activity"><EmberActivity info={result.ember} /></div>}<details><summary>Pages we read</summary>{result?.sources?.map(source => <p key={source.url}><a href={source.url} target="_blank" rel="noreferrer">{source.publisher ?? source.url}</a> · {source.license} · {source.error ? `Unavailable: ${source.error}` : `retrieved ${source.retrieved_at}`}<br /><code>{source.content_hash}</code></p>)}{result?.source_errors?.map(source => <p key={source.url}>Unavailable: {source.url} · {source.error}</p>)}<p className="micro">Wikipedia text · <a href="https://creativecommons.org/licenses/by-sa/4.0/" target="_blank" rel="noreferrer">CC BY-SA 4.0</a> · excerpts shortened</p>{result?.limitations?.map(note => <p className="micro" key={note}>{note}</p>)}</details></section>}
    {result?.resolution.status === 'unsupported_category' && <p role="status" className="empty-state">{result.resolution.coverage_note}</p>}
    {result?.resolution.status === 'needs_clarification' && <section className="clarification" aria-label="Refine your needs">
      <div><p className="eyebrow">01 / Make it yours</p><h2>A little context goes a long way.</h2><p>Only the questions your request hasn’t already answered.</p></div>
      <form onSubmit={event => { event.preventDefault(); void compare(answers); }}>
        {result.resolution.questions.map(question => <label key={question.id}>
          {question.id === 'primary_use' ? 'Main use' : question.id === 'priority' ? 'What matters most?' : 'Budget'}
          <select required value={answers.find(entry => entry.question === question.id)?.value ?? ''} onChange={event => answer(question.id, event.target.value)}>
            <option value="" disabled>Choose an option</option>
            {question.options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
            {question.id === 'budget' && <option value="skip">No budget ceiling</option>}
          </select>
        </label>)}
        <button type="submit" disabled={busy}>Compare cameras <span aria-hidden="true">→</span></button>
      </form>
    </section>}
    {ready && ranking && result?.catalog && <section className="results" aria-label="Your comparison" aria-busy={busy}>
      <div className="results-heading"><div><p className="eyebrow">02 / Your shortlist</p><h2>{ranking.candidates.length ? 'Different strengths. Your choice.' : 'No cameras fit this budget'}</h2><p>{ranking.candidates.length ? `Best match among ${ranking.candidates.length} cameras we cover, not the whole market.` : 'These prices are over your limit or unknown. Each reason is listed below.'}</p></div>
        <label className="priority-control">Change priority<select disabled={busy} value={result.resolution.constraints?.priority ?? ''} onChange={event => {
          const priority = event.target.value;
          if (guide) { void work(async () => { const comparison = await api('/api/compare_products', { guide_id: guide.guide_id, priority }); setResult(current => current && { ...current, ranking: comparison.ranking, resolution: { ...current.resolution, constraints: current.resolution.constraints && { ...current.resolution.constraints, priority } } }); }); return; }
          const next = [...answers.filter(entry => entry.question !== 'priority'), { question: 'priority', value: priority }];
          void compare(next);
        }}><option value="" disabled>Choose priority</option>{priorities.map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select></label>
      </div>
      <div role="status" className="ranking-status">Ranked on this device · $0 spent · no AI needed</div>
      <div className="camera-grid">{ranking.candidates.map((candidate, index) => {
        const camera = result.catalog![candidate.subject_id];
        return <article className={`camera-card ${index === 0 ? 'recommended' : ''}`} data-testid={index === 0 ? 'top-pick' : undefined} key={candidate.subject_id}>
          <div className="card-top"><span>{index === 0 ? candidate.coverage_percent < 75 ? 'SOME FACTS MISSING' : 'BEST MATCH' : `ALSO CONSIDERED 0${index + 1}`}</span><span>{candidate.coverage_percent}% known</span></div>
          <div className={`camera-drawing camera-${candidate.subject_id}`} aria-hidden="true"><div className="camera-body"><div className="camera-hump" /><div className="camera-lens"><i /></div><div className="camera-grip" /></div></div>
          <div className="camera-title"><h3>{camera.name}</h3><span>{camera.price_current && camera.price_cents !== null ? money(camera.price_cents) : camera.price_cents !== null ? 'Price expired' : 'Price unverified'}</span></div>
          <p className="camera-description">{camera.description}</p>
          <dl className="camera-specs"><div><dt>With battery/card, no lens</dt><dd>{camera.weight_g == null ? 'Unknown' : `${camera.weight_g} g`}</dd></div><div><dt>4K max · crop/mode caveats below</dt><dd>{camera.fps_4k == null ? 'Unknown' : `${camera.fps_4k} fps`}</dd></div><div><dt>Sensor</dt><dd>{camera.megapixels == null ? 'Unknown' : `${camera.megapixels} MP`}</dd></div><div><dt>Stabilisation · depends on lens</dt><dd>{camera.ibis_stops == null ? 'Unknown' : `${camera.ibis_stops} stops`}</dd></div></dl>
          <div className="fit-score"><span>Match</span><strong>{(candidate.score / 100).toFixed(1)}<small> / 100</small></strong></div>
          <p className="tradeoff">{camera.video_note}</p>
          <details><summary>Inspect evidence <span aria-hidden="true">＋</span></summary><p className="fixture-label">{guide ? result.ember?.mode === 'synthetic' ? 'Test excerpts · not retrieved from these links' : 'Read from the source · open it and judge for yourself' : 'Manually checked · factual summaries, not source quotations'}</p><a href={camera.spec_source} target="_blank" rel="noreferrer">{guide ? 'Where these facts come from ↗' : 'Manufacturer specifications ↗'}</a><ul>{camera.evidence.map(item => <li key={item.predicate}><span>{reason(item.predicate)}</span><p>{item.summary}</p>{item.source_excerpt && <blockquote>{item.source_excerpt}</blockquote>}{item.source_url && <a href={item.source_url} target="_blank" rel="noreferrer">Original source ↗</a>}</li>)}</ul><p className="micro">{camera.ibis_stops === null && camera.stabilization_note} Excluded from scoring: IBIS ratings use different lens/test setups, so they are not treated as comparable measurements.</p>{camera.price_source ? <p className="micro"><a href={camera.price_source} target="_blank" rel="noreferrer">Sony US body-only listing ↗</a> · New · USD · before tax/shipping. Observed {result.source_checked_at}. {camera.price_current ? 'Eligible for 48 hours; recheck before buying.' : 'Expired or not yet valid; not eligible for budget filtering.'}</p> : <p className="micro">No directly verified new US body-only price. Excluded whenever you set a budget.</p>}<p className="micro">{guide ? 'Guide evaluated' : 'Sources checked'} {result.source_checked_at ?? result.evaluated_at}. The camera drawings are shapes, not photos of the product.</p></details>
        </article>;
      })}</div>
      {ranking.excluded.length > 0 && <div className="exclusions"><h3>Left out, with a reason</h3>{ranking.excluded.map(item => <p key={item.subject_id}><span>{result.catalog![item.subject_id].name}</span><strong>{reason(item.reason)}</strong></p>)}</div>}
      <details className="method"><summary>How this comparison works</summary><p>We drop anything over your budget, then score four things. Your top priority counts for 55%; the other three count for 15% each. Without a priority, your main use picks them. These scores are how well a camera matches what you asked for, not probabilities or review scores. Megapixels and frame rate are rough stand-ins for picture quality: crop, lenses, autofocus and noise are not scored.</p><p>{ranking.weights.map(weight => `${reason(weight.criterion)} ${weight.weight_percent}%`).join(' · ')}</p><p>A fact we do not have counts as zero and lowers how much we know. Below 75%, the answer is marked incomplete. Unknown or older-than-48-hour prices cannot pass a hard budget.</p><p>{guide ? 'This saved guide keeps the pages it used and the facts it read. Changing a priority re-sorts it without asking an AI again. A correction only changes it once it is accepted.' : 'This first look was put together by hand from public pages. Build a saved guide to fetch the articles and read them for you.'}</p><code>{ranking.ranking} · evaluated {result.evaluated_at}</code></details>
    </section>}
    {result?.ranking && <EvidenceMap view={result} saved={Boolean(guide)} />}
    {guide && writesAvailable && <section className="correction-panel" aria-label="Propose a correction"><p className="eyebrow">04 / Evidence can change the answer</p><h2>Challenge a fact, not a preference.</h2><p>We check the page you cite. A fixed rule decides, and a weak page cannot overrule a strong one. The Sony example already filled in is a real disagreement between two pages, not a planted mistake.</p><form onSubmit={event => { event.preventDefault(); void work(async () => { const outcome = await api('/api/propose_challenge', { guide_id: guide.guide_id, expected_version: guide.version, subject_id: correctionSubject, predicate: correctionPredicate, value: Number(correctionValue), source_url: correctionUrl, idempotency_key: crypto.randomUUID() }); setDecision(outcome); if (outcome.guide) { setGuide(outcome.guide); setResult(savedView(outcome.guide.view)); } }); }}><label>Camera<select value={correctionSubject} onChange={event => setCorrectionSubject(event.target.value)}>{Object.entries(result?.catalog ?? {}).map(([id, camera]) => <option value={id} key={id}>{camera.name}</option>)}</select></label><label>Fact<select value={correctionPredicate} onChange={event => setCorrectionPredicate(event.target.value)}><option value="ibis_stops">IBIS stops</option><option value="weight">Weight (g)</option><option value="sensor_megapixels">Sensor (MP)</option><option value="max_video_fps4k">4K frame rate</option></select></label><label>Your value<input type="number" step="any" min="0" required value={correctionValue} onChange={event => setCorrectionValue(event.target.value)} /></label><label>The page that says so<input type="url" required value={correctionUrl} onChange={event => setCorrectionUrl(event.target.value)} /></label><button type="submit" disabled={busy || !operator}>Evaluate correction</button></form>{!operator && <p className="micro">Turn on research above to submit.</p>}{decision && <div className="decision" aria-label="Correction decision"><strong>{decision.decision}</strong><p>{decision.reasoning ?? decision.reason}</p>{decision.ember && <EmberActivity info={decision.ember} />}<p>A saved guide only changes when a correction is accepted.</p></div>}</section>}
    {!result && <div className="flow-preview"><div><span>01</span><h2>Your needs, understood</h2><p>A few useful questions. No endless quiz.</p></div><div><span>02</span><h2>Trade-offs, made visible</h2><p>Your priorities decide the order.</p></div><div><span>03</span><h2>Evidence, not guesswork</h2><p>Inspect the facts behind the fit.</p></div></div>}
    <footer><span>AnswerGraph · Evidence before answers.</span><span>Check the sources and prices before you buy</span></footer>
  </main>;
}
