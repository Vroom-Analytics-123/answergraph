import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';

type FilterDef = {
  key: string; label: string; unit: string; better: 'lower' | 'higher';
  hint: string; source: string; weight: number; from_query: boolean;
};
type Product = {
  id: string; name: string; brand: string; price_cents: number;
  price_source: string; source: string; image?: string | null; values: Record<string, number>;
};
type Step = { label: string; detail: string; ms: number };
type Ember = {
  mode: string; model: string; by: string; trace_id: string | null;
  cost: string | null; network_attempts: number; note: string;
};
type GuideCard = { id: string; label: string; blurb: string; products: number; filters: number };
type GiftCard = GuideCard & { trend: boolean; built?: boolean; cost?: string | null; trace?: string | null; store?: string };
type MapData = {
  supported: true; query: string; title: string; category: string; category_label: string; blurb: string;
  parsed: { by: string; subject: string; priorities: string[]; budget_cents: number | null };
  filters: FilterDef[]; products: Product[]; steps: Step[]; ember: Ember;
};
type Unsupported = { supported: false; note: string; categories: GuideCard[] };
type GuideIndex = { total: number; note: string; categories: GuideCard[]; gift?: GiftCard[]; gift_total?: number; gift_source?: string; gift_built?: string; ember_guides?: GiftCard[]; ember_guides_total?: number; ember_guides_spent?: string; ember_guides_calls?: number };
type Status = { mode: string; model: string; caps: { total: string; guide: string }; spent: string; searches: number };

const EXAMPLES = [
  'gifts for dad under $50',
  'noise cancelling headphones under $300',
  'a quiet heater for a small bedroom',
  'robot vacuum',
  'podcast microphone',
  'an espresso machine under $500',
];

const PHASES = [
  'Reading your words',
  'Choosing a guide or building one',
  'Loading cited values',
  'Setting your filters',
];

const money = (cents: number) => new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }).format(cents / 100);

/// A product's small image. Amazon answers a missing image with a 1x1 placeholder, so a
/// load that is not a real picture hides itself instead of showing a broken frame. The
/// slot stays, so every name starts at the same place whether or not a picture exists.
function Thumb({ src, small }: { src?: string | null; small?: boolean }) {
  const [shown, setShown] = useState(true);
  return (
    <span className={small ? 'thumb-slot small' : 'thumb-slot'}>
      {src && shown && <img className="thumb" src={src} alt="" loading="lazy" decoding="async"
        onError={() => setShown(false)}
        onLoad={event => { if (event.currentTarget.naturalWidth <= 1) setShown(false); }} />}
    </span>
  );
}
const host = (url: string) => {
  try {
    return new URL(url).hostname.replace(/^www\./, '');
  } catch {
    return url;
  }
};

/** Values are min-max normalized within the budget pool; price is just another value. */
const valueOf = (product: Product, key: string) => (key === 'price' ? product.price_cents : product.values[key] ?? 0);

function score(product: Product, filters: FilterDef[], weights: Record<string, number>, bounds: Record<string, { min: number; max: number }>): number {
  let total = 0;
  let sum = 0;
  for (const filter of filters) {
    const weight = Math.max(0, weights[filter.key] ?? 0);
    if (weight === 0) continue;
    const { min, max } = bounds[filter.key];
    const raw = valueOf(product, filter.key);
    const normalized = max === min ? 0.5 : (raw - min) / (max - min);
    total += (filter.better === 'lower' ? 1 - normalized : normalized) * weight;
    sum += weight;
  }
  return sum === 0 ? 0 : (total / sum) * 100;
}

export function App() {
  const [index, setIndex] = useState<GuideIndex | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [query, setQuery] = useState('');
  const [map, setMap] = useState<MapData | null>(null);
  const [unsupported, setUnsupported] = useState<Unsupported | null>(null);
  const [failure, setFailure] = useState('');
  const [loading, setLoading] = useState(false);
  const [weights, setWeights] = useState<Record<string, number>>({});
  const [selected, setSelected] = useState<string | null>(null);
  const [guideFilter, setGuideFilter] = useState('');
  const productList = useRef<HTMLDivElement>(null);
  const productPositions = useRef(new Map<string, number>());
  const lastQuery = useRef<string | undefined>(undefined);
  const booted = useRef(false);

  async function run(body: { query?: string; category?: string }) {
    setLoading(true);
    setFailure('');
    setUnsupported(null);
    try {
      const response = await fetch('/api/search', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      const data = await response.json().catch(() => ({}));
      if (!response.ok) {
        setFailure(typeof data.error === 'string' ? data.error : 'That search could not be drawn.');
        return;
      }
      if (data.supported === false) {
        setMap(null);
        setUnsupported(data as Unsupported);
        return;
      }
      const next = data as MapData;
      setMap(next);
      setWeights(Object.fromEntries(next.filters.map(filter => [filter.key, filter.weight])));
      setSelected(null);
      // Each view is its own page with its own URL, holding the guide it showed, so the
      // browser's back button returns to it without asking the server again.
      const url = body.category
        ? `/?category=${encodeURIComponent(body.category)}`
        : body.query ? `/?q=${encodeURIComponent(body.query)}` : '/';
      const entry = { map: next, q: body.query ?? '' };
      if (booted.current) window.history.pushState(entry, '', url);
      else window.history.replaceState(entry, '', url);
      booted.current = true;
    } catch {
      setFailure('The search could not reach the server.');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    let live = true;
    void fetch('/api/guides')
      .then(response => (response.ok ? response.json() : null))
      .then((data: GuideIndex | null) => { if (live && data) setIndex(data); })
      .catch(() => {});
    void fetch('/api/status')
      .then(response => (response.ok ? response.json() : null))
      .then((data: Status | null) => { if (live && data) setStatus(data); })
      .catch(() => {});
    const params = new URLSearchParams(window.location.search);
    const category = params.get('category');
    const asked = params.get('q');
    if (category) void run({ category });
    else if (asked) {
      setQuery(asked);
      void run({ query: asked });
    } else booted.current = true;
    return () => { live = false; };
  }, []);

  useEffect(() => {
    const restore = (event: PopStateEvent) => {
      const state = event.state as { map?: MapData; q?: string } | null;
      setUnsupported(null);
      setFailure('');
      setQuery(state?.q ?? '');
      setMap(state?.map ?? null);
      setWeights(state?.map ? Object.fromEntries(state.map.filters.map(filter => [filter.key, filter.weight])) : {});
      setSelected(null);
      window.scrollTo(0, 0);
    };
    window.addEventListener('popstate', restore);
    return () => window.removeEventListener('popstate', restore);
  }, []);

  const giftList = useMemo(() => {
    const all = index?.gift ?? [];
    const needle = guideFilter.trim().toLowerCase();
    return needle ? all.filter(card => card.label.toLowerCase().includes(needle)) : all;
  }, [index, guideFilter]);
  const budget = map?.parsed.budget_cents ?? null;
  const emberGuides = index?.ember_guides ?? [];
  const emberTotal = index?.ember_guides_total ?? 0;
  const emberSpent = index?.ember_guides_spent ?? '0';
  const emberCalls = index?.ember_guides_calls ?? 0;
  const emberAverage = emberTotal > 0 ? Number(emberSpent) / emberTotal : 0;
  const emberSpentText = `$${Number(emberSpent).toFixed(4)}`;
  const emberAverageText = `$${emberAverage.toFixed(6).replace(/0+$/, '').replace(/\.$/, '')}`;
  const capTotal = status?.caps.total ? `$${Number(status.caps.total).toFixed(0)}` : '$10';
  const emberShare = status && Number(status.caps.total) > 0 ? (Number(emberSpent) / Number(status.caps.total)) * 100 : 0;
  const emberShareText = `${emberShare.toFixed(2)}%`;
  const found = useMemo(() => (map ? map.products.filter(product => budget === null || product.price_cents <= budget) : []), [map, budget]);
  const leftOut = map ? map.products.length - found.length : 0;
  const bounds = useMemo(() => {
    const next: Record<string, { min: number; max: number }> = {};
    for (const filter of map?.filters ?? []) {
      const values = found.map(product => valueOf(product, filter.key));
      next[filter.key] = { min: Math.min(...values), max: Math.max(...values) };
    }
    return next;
  }, [map, found]);
  const ranked = useMemo(() => (map
    ? [...found].map(product => ({ product, score: score(product, map.filters, weights, bounds) })).sort((a, b) => b.score - a.score || a.product.name.localeCompare(b.product.name))
    : []), [map, found, weights, bounds]);
  const active = ranked.find(row => row.product.id === selected) ?? ranked[0];
  const totalWeight = Object.values(weights).reduce((sum, weight) => sum + weight, 0);

  // FLIP: keep each row's old offset, then slide it from there to its new slot. The winners
  // table changes at the same time; this makes the products column's reorder visible.
  useLayoutEffect(() => {
    const list = productList.current;
    if (!list) return;
    const rows = [...list.querySelectorAll<HTMLElement>('[data-testid="product"]')];
    const next = new Map(rows.map(row => [row.dataset.product ?? '', row.offsetTop]));
    const sameGuide = lastQuery.current === map?.query;
    lastQuery.current = map?.query;
    if (sameGuide && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      for (const row of rows) {
        const id = row.dataset.product ?? '';
        const before = productPositions.current.get(id);
        const after = next.get(id);
        if (before === undefined || after === undefined) continue;
        const delta = before - after;
        if (Math.abs(delta) < 1) continue;
        row.animate(
          [{ transform: `translateY(${delta}px)` }, { transform: 'translateY(0)' }],
          { duration: 340, easing: 'cubic-bezier(.2,.8,.2,1)' },
        );
      }
    }
    productPositions.current = next;
  }, [ranked, map?.query]);

  function bump(key: string, delta: number) {
    setWeights(current => ({
      ...current,
      [key]: Math.min(100, Math.max(key === 'price' ? 10 : 0, (current[key] ?? 0) + delta)),
    }));
  }

  async function open(card: GuideCard) {
    setQuery('');
    await run({ category: card.id });
    window.scrollTo(0, 0);
  }

  function reset() {
    setMap(null);
    setUnsupported(null);
    setFailure('');
    setQuery('');
    if (booted.current) window.history.pushState(null, '', '/');
    window.scrollTo(0, 0);
  }

  return <main className="app">
    <header className="top">
      <button type="button" className="wordmark" onClick={reset} aria-label="AnswerGraph home">a<span>g</span><b>AnswerGraph</b></button>
      <p className="tagline">Evidence before answers.</p>
      <p className="mode-chip" data-mode={status?.mode}>{status?.mode === 'synthetic' ? 'Sample data' : 'Live'}</p>
    </header>

    <section className="hero">
      <p className="eyebrow">One search · 200 gift guides · every value cited</p>
      <h1>{map ? map.parsed.subject || map.title : 'Search anything you want to buy.'}</h1>
      <p className="lede">{map ? map.blurb : 'We read your words, open a saved guide or build a new one, and draw the trade-offs as a map you can weigh yourself.'}</p>
      <form onSubmit={event => { event.preventDefault(); void run({ query: query.trim() }); }}>
        <label htmlFor="query">What are you looking for?</label>
        <div className="search-row">
          <input id="query" value={query} maxLength={280} disabled={loading} autoComplete="off" placeholder="Noise cancelling headphones under $300" onChange={event => setQuery(event.target.value)} required />
          <button type="submit" disabled={loading || !query.trim()}>{loading ? 'Searching…' : 'Search and compare'}</button>
        </div>
      </form>
      <div className="chips">{EXAMPLES.map(example => <button type="button" key={example} onClick={() => setQuery(example)}>{example}</button>)}</div>
      <p className="micro">Four curated guides, 200 gift guides and a live guide for anything else. Every price, rating and review count links the product page it came from.</p>
      {emberTotal > 0 && <p className="ember-blurb" data-testid="ember-blurb">Ember built {emberTotal} new guides for {emberSpentText} — about {emberAverageText} per guide. Reopening one costs nothing.</p>}
    </section>

    {loading && <section className="steps" data-testid="search-steps" aria-busy="true" aria-label="Search in progress">
      <p className="steps-title">Searching now</p>
      <ol>{PHASES.map((phase, position) => <li key={phase} data-state={position === 0 ? 'active' : 'waiting'}>
        <span>{position + 1}</span>{phase}{position === 0 && <i className="spinner" aria-hidden="true" />}
      </li>)}</ol>
    </section>}

    {failure && <p className="alert" role="alert">{failure}</p>}

    {unsupported && <section className="unsupported" aria-label="Not covered yet">
      <p className="eyebrow">Not covered yet</p>
      <h2>{unsupported.note}</h2>
      <div className="guide-grid">{unsupported.categories.map(card => <button type="button" key={card.id} className="guide-card" data-testid="category-card" onClick={() => open(card)}>
        <Glyph id={card.id} />
        <span className="guide-label">{card.label}</span>
        <span className="guide-meta">{card.products} products · {card.filters} filters</span>
      </button>)}</div>
    </section>}

    {map && <section className="map" data-testid="map" aria-label="Guide mind map">
      <div className="map-head">
        <p className="eyebrow">Title · the product you searched · {found.length} found{leftOut > 0 ? ` · ${leftOut} left out over ${money(budget ?? 0)}` : ''}</p>
        <p className="map-tag">{map.category === 'gift'
          ? (map.parsed.by === 'guide' ? 'Saved gift guide · no model call' : map.parsed.by === 'ember' ? 'Built with Ember · no model call to reopen' : map.parsed.by === 'fallback' ? 'Fallback guide · saved products, no model call' : 'New guide · built from product pages')
          : map.parsed.by === 'ember' ? 'Ember read your words' : map.parsed.by === 'guide' ? 'Saved guide, no model call' : 'Rules read your words'}{map.parsed.priorities.length > 0 ? ` · ${map.parsed.priorities.filter(key => key !== 'price').map(key => map.filters.find(filter => filter.key === key)?.label).filter(Boolean).join(' · ')}` : ''}</p>
        <button type="button" className="jump" onClick={() => {
          const guides = document.getElementById('gift-guides');
          if (guides) window.scrollTo({ top: guides.getBoundingClientRect().top + window.scrollY - 18 });
        }}>{index?.gift_total ?? 200} gift guides ↓</button>
        <button type="button" className="quiet" onClick={reset}>New search</button>
      </div>

      <ol className="steps-done" data-testid="search-steps" aria-label="Search steps">
        {map.steps.map((step, position) => <li key={step.label} data-state="done">
          <span>{position + 1}</span>
          <div><strong>{step.label}</strong><small>{step.detail}</small></div>
          <code>{step.ms > 0 ? `${step.ms} ms` : '<1 ms'}</code>
        </li>)}
        <li data-state="done"><span>{map.steps.length + 1}</span><div><strong>Ranked in your browser</strong><small>Scores, winners and highlights are plain code; no model call.</small></div><code>&lt;1 ms</code></li>
      </ol>

      <div className="columns">
        <div className="column column-filters">
          <h2>Your filters <small>· weight them up or down</small></h2>
          {map.filters.map(filter => {
            const percent = totalWeight === 0 ? 0 : Math.round(((weights[filter.key] ?? 0) / totalWeight) * 100);
            return <div className="filter" data-testid="filter" data-filter={filter.key} key={filter.key}>
              <div className="filter-head"><strong>{filter.label}</strong><span>{percent}%</span></div>
              <div className="weight-bar"><i style={{ width: `${percent}%` }} /></div>
              <div className="arrows">
                <button type="button" aria-label={`Count ${filter.label} more`} onClick={() => bump(filter.key, 10)}>↑</button>
                <button type="button" aria-label={`Count ${filter.label} less`} onClick={() => bump(filter.key, -10)}>↓</button>
                <span>{filter.unit} · {filter.better === 'lower' ? 'lower wins' : 'higher wins'}</span>
              </div>
              <p className="filter-hint">{filter.hint}</p>
              <div className="filter-links">
                {filter.from_query && <span className="tag">from your words</span>}
                {filter.key === 'price' && <span className="tag">always counted</span>}
                <a href={filter.source} target="_blank" rel="noreferrer">What this means ↗</a>
              </div>
            </div>;
          })}
        </div>

        <div className="column column-products">
          <h2>Products found <small>· {found.length} in this guide</small></h2>
          <div className={found.some(product => product.image) ? 'product-list with-images' : 'product-list'} ref={productList}>{ranked.map((row, position) => <button type="button" key={row.product.id} data-testid="product" data-product={row.product.id} data-rank={position + 1} aria-pressed={active?.product.id === row.product.id} className="product" onClick={() => setSelected(row.product.id)}>
            <span className="product-rank">{position + 1}</span>
            <span className="product-name"><Thumb src={row.product.image} /><span className="product-text"><strong>{row.product.name}</strong><small>{row.product.brand}</small></span></span>
            <span className="product-price">{money(row.product.price_cents)}</span>
            <span className="product-score">{row.score.toFixed(1)}</span>
          </button>)}</div>
        </div>

        <div className="column column-values">
          <h2>{active ? active.product.name : 'Selected product'} <small>· its values</small></h2>
          {active && map.filters.map(filter => {
            const sorted = [...found].sort((a, b) => filter.better === 'lower' ? valueOf(a, filter.key) - valueOf(b, filter.key) : valueOf(b, filter.key) - valueOf(a, filter.key));
            const rank = sorted.findIndex(product => product.id === active.product.id);
            const state = rank === 0 ? 'win' : rank === 1 ? 'close' : 'lose';
            const value = valueOf(active.product, filter.key);
            return <div className="value" data-testid="value" data-filter={filter.key} data-state={state} data-rank={rank + 1} key={filter.key}>
              <div className="value-head"><span>{filter.label}</span><strong>{filter.key === 'price' ? money(value) : `${value.toLocaleString('en-US')} ${filter.unit}`}</strong></div>
              <p>{state === 'win' ? 'Wins this filter' : state === 'close' ? 'Close second on this filter' : 'Looser on this filter'} · #{rank + 1} of {found.length}</p>
              <a href={active.product.price_source} target="_blank" rel="noreferrer">Read it on {host(active.product.price_source)} ↗</a>
            </div>;
          })}
        </div>
      </div>

      <section className={found.some(product => product.image) ? 'winners with-images' : 'winners'} aria-label="Winners table">
        <h3>Winners <small>· scores move with your weights</small></h3>
        <div className="table-scroll"><table data-testid="winners-table">
          <thead><tr><th>#</th><th>Product</th><th>Score</th><th>Price</th><th>Leads on</th></tr></thead>
          <tbody key={JSON.stringify(weights)}>{ranked.slice(0, 8).map((row, position) => {
            const leads = map.filters.filter(filter => {
              const sorted = [...found].sort((a, b) => filter.better === 'lower' ? valueOf(a, filter.key) - valueOf(b, filter.key) : valueOf(b, filter.key) - valueOf(a, filter.key));
              return sorted[0]?.id === row.product.id;
            }).map(filter => filter.label);
            return <tr key={row.product.id} data-product={row.product.id}>
              <td>{position + 1}</td>
              <td><span className="winner-product"><Thumb src={row.product.image} small /><span><strong>{row.product.name}</strong><small>{row.product.brand}</small></span></span></td>
              <td>{row.score.toFixed(1)}</td>
              <td>{money(row.product.price_cents)}</td>
              <td>{leads.length > 0 ? leads.join(' · ') : 'Balanced across filters'}</td>
            </tr>;
          })}</tbody>
        </table></div>
        <p className="table-note">Score = weights × normalized values, in this browser. Change an arrow and the table moves.</p>
      </section>
    </section>}

    {!unsupported && !loading && <section className="guides" aria-label="Saved guides by category">
      <div className="guides-head">
        <p className="eyebrow">Four saved guides · {index?.total ?? 200} products</p>
        <h2>Four guides. Every product inside them.</h2>
        <p>Each card opens one saved guide: fifty products, five filters, and a value on every filter linking its manufacturer page. No model call to open a saved guide.</p>
      </div>
      <div className="guide-grid">{(index?.categories ?? []).map(card => <article className="guide-card" data-testid="category-card" key={card.id}>
        <Glyph id={card.id} />
        <p className="guide-label">{card.label}</p>
        <p className="guide-blurb">{card.blurb}</p>
        <p className="guide-meta">{card.products} products · {card.filters} filters · every value cited</p>
        <button type="button" onClick={() => open(card)}>Open the guide</button>
      </article>)}</div>
    </section>}

    {!unsupported && !loading && (index?.gift?.length ?? 0) > 0 && <section className="gift-guides" id="gift-guides" aria-label="Gift guides">
      <div className="guides-head">
        <p className="eyebrow">{index?.gift_total ?? 200} gift guides · every product page cited</p>
        <h2>Google's Holiday 100 2026, turned into guides.</h2>
        <p>Each guide lists real products with the price, rating and review count its product page showed. A guide opens without a model call; searching for anything else builds a new one.</p>
      </div>
      <label className="gift-search" htmlFor="guide-filter">Find a gift guide</label>
      <input id="guide-filter" className="gift-filter" value={guideFilter} maxLength={60} onChange={event => setGuideFilter(event.target.value)} placeholder="Try dad, coffee, cozy, under 25…" />
      <div className="gift-grid">{giftList.map(card => <button type="button" key={card.id} className="gift-card" data-testid="gift-guide" onClick={() => open(card)}>
        <span className="gift-label">{card.label}</span>
        <span className="guide-meta">{card.products} products · {card.filters} filters</span>
        {card.trend && <span className="gift-badge">Holiday 100</span>}
      </button>)}</div>
      {giftList.length === 0 && <p className="micro">No saved guide matches “{guideFilter}”. Search above to build one.</p>}
    </section>}

    {!unsupported && !loading && emberGuides.length > 0 && <section className="ember-guides" aria-label="Guides built with Ember">
      <div className="guides-head">
        <p className="eyebrow">Trending Google searches and holiday gifts · {emberTotal} guides</p>
        <h2>Every guide here was built by Ember.</h2>
        <p>One small Ember call per guide: it read the search and verified each product fact from a live Amazon product page. Each card opens the saved guide with no new model call.</p>
      </div>
      <div className="gift-grid">{emberGuides.map(card => <button type="button" key={card.id} className="gift-card" data-testid="ember-guide" onClick={() => open(card)}>
        <span className="gift-label">{card.label}</span>
        <span className="guide-meta">{card.products} products · {card.filters} filters</span>
        <span className="ember-badge">Built with Ember{card.cost ? ` · ${card.cost}` : ''}</span>
      </button>)}</div>
    </section>}

    <section className="ember" aria-label="How cheap Ember was">
      <p className="eyebrow">How cheap Ember was</p>
      {emberTotal > 0 ? <>
        <h2>{emberTotal} new guides, one small Ember call each.</h2>
        <p>Building every trending-search and holiday-gift guide on this page cost <strong>{emberSpentText}</strong> in {emberCalls} Ember calls — about {emberAverageText} per guide. That is {emberShareText} of the {capTotal} allowance; the running ledger is ${status?.spent ? Number(status.spent).toFixed(4) : '0'} across {status?.searches ?? 0} calls.</p>
        <p>Ember's role is the judgement: it reads one sentence into a subject and priorities, and verifies which live product facts are complete. Everything after the call — the filters, scores, winners and highlights — is deterministic code. Reopening a built guide makes no model call; only a new search spends.</p>
      </> : <h2>The power of Ember: one small call, then plain code.</h2>}
      <p>The 200 saved gift guides still open without a model call, and a search that names no saved guide correctly falls back to the saved index and says so. Every price, rating and review count links the product page it came from.</p>
      <p className="ember-stats">Model {status?.model ?? 'muse-ember-1.0'} · {status?.mode === 'synthetic' ? 'sample mode, no model is called' : 'live mode'} · ceiling {capTotal} · spent ${status?.spent ? Number(status.spent).toFixed(4) : '0'} · {status?.searches ?? 0} searches · {index?.gift_total ?? 200} saved gift guides.</p>
      {map && <p className="ember-stats">{map.ember.note}{map.ember.trace_id ? ` Trace ${map.ember.trace_id}.` : ''}{map.ember.cost ? ` Cost ${map.ember.cost}.` : ''}</p>}
    </section>

    <footer>
      <span>AnswerGraph · Evidence before answers.</span>
      <span>Prices, ratings and review counts come from the linked product pages. Check the link before you buy.</span>
    </footer>
  </main>;
}

/** A small line drawing per guide, so the front page carries no product photos. */
function Glyph({ id }: { id: string }) {
  return <svg className="glyph" viewBox="0 0 64 48" aria-hidden="true" focusable="false">
    {id === 'cameras' && <>
      <rect x="8" y="14" width="48" height="28" rx="6" />
      <path d="M24 14l4-6h8l4 6" />
      <circle cx="32" cy="28" r="9" />
      <circle cx="32" cy="28" r="4" />
    </>}
    {id === 'heaters' && <>
      <rect x="14" y="10" width="36" height="32" rx="5" />
      <path d="M22 22c0 4 4 4 4 8M32 18c0 6 4 6 4 12M42 22c0 4 4 4 4 8" />
      <path d="M22 36h20" />
    </>}
    {id === 'headphones' && <>
      <path d="M14 30v-4a18 18 0 0136 0v4" />
      <rect x="10" y="28" width="9" height="14" rx="4" />
      <rect x="45" y="28" width="9" height="14" rx="4" />
    </>}
    {id === 'coffee' && <>
      <path d="M14 18h28v10a12 12 0 01-12 12h-4a12 12 0 01-12-12V18z" />
      <path d="M42 21h6a5 5 0 010 10h-6" />
      <path d="M22 10c0 3 3 3 3 6M32 8c0 4 3 4 3 8" />
      <path d="M12 44h32" />
    </>}
  </svg>;
}
