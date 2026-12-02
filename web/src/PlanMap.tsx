import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { backing } from './leads.ts';

type Value = { text: string | null; number: number | null; unit: string | null; currency: string | null; amount_cents: number | null };
type Criterion = { id: string; label: string; value: Value };
type Candidate = { title: string; kind: 'named_model' | 'category_example'; aliases: string[]; reason: string };
type Lead = { source_id: string; kind: string; title: string; url: string; excerpt: string; observed_at: string; query?: string; synthetic?: boolean };
type Plan = {
  query: string;
  plan: { category: { label: string }; products: Candidate[]; criteria: Criterion[]; unknowns: string[] };
  ember?: { mode?: string };
};
type Research = { status: string; sources: Lead[] } | null;

type Kind = 'intent' | 'criterion' | 'product' | 'source' | 'gap';
type MapNode = { id: string; kind: Kind; title: string; meta?: string; lines?: string[]; href?: string };
type MapEdge = { from: string; to: string; state: 'known' | 'unknown' };
type Map = { columns: MapNode[][]; edges: MapEdge[]; products: { node: MapNode; sources: Lead[] }[]; sources: MapNode[]; defaultId: string };

const KIND_LABEL: Record<Kind, string> = { intent: 'You asked', criterion: 'What you compared', product: 'Product', source: 'Source', gap: 'Still missing' };
const COLUMN_LABEL = ['What you asked', 'What you compared', 'Products', 'Sources'];

const host = (url: string) => { try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return url; } };
/** A read date is a day, not a machine timestamp. */
const day = (value: string) => {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
};

/** A criterion's typed value, said the way a shopper would read it. */
function typed(criterion: Criterion) {
  const { amount_cents: amount, currency, number, unit, text } = criterion.value;
  if (amount != null) return new Intl.NumberFormat('en-US', { style: 'currency', currency: currency ?? 'USD', maximumFractionDigits: 0 }).format(amount / 100);
  if (number != null) return unit ? `${number} ${unit}` : String(number);
  return text ?? '';
}

/**
 * The same picture as the guide map, built only from the plan and the pages actually retrieved:
 * what was asked, the filters, the suggested products, and the unverified sources behind them.
 */
function buildMap(plan: Plan, research: Research): Map {
  const columns: MapNode[][] = [[], [], [], []];
  const edges: MapEdge[] = [];
  const leads = research?.sources ?? [];
  const intent: MapNode = {
    id: 'intent', kind: 'intent', title: 'What you asked for',
    meta: `${plan.plan.category.label} · ${plan.plan.criteria.length} filters`,
    lines: [
      plan.query,
      ...(plan.ember?.mode === 'synthetic' ? ['Sample plan: test products and test pages, not a live search.'] : []),
    ],
  };
  columns[0].push(intent);

  for (const criterion of plan.plan.criteria) {
    const value = typed(criterion);
    const node: MapNode = {
      id: `criterion:${criterion.id}`, kind: 'criterion', title: criterion.label,
      meta: value || 'no value',
      lines: ['A filter you set. It says what you want, not what a product does.'],
    };
    columns[1].push(node);
    edges.push({ from: intent.id, to: node.id, state: 'known' });
  }
  // An unknown from the plan is a gap: it was never known, so it is never filled in.
  for (const unknown of plan.plan.unknowns) {
    const node: MapNode = { id: `gap:${unknown}`, kind: 'gap', title: unknown, meta: 'not known', lines: ['This was never known, and it was not guessed.'] };
    columns[1].push(node);
    edges.push({ from: intent.id, to: node.id, state: 'known' });
  }

  const products: Map['products'] = [];
  for (const [index, candidate] of plan.plan.products.entries()) {
    const backed = backing(candidate, leads);
    const node: MapNode = {
      id: `product:${index}`, kind: 'product', title: candidate.title,
      meta: backed.length > 0 ? `${backed.length} matching ${backed.length === 1 ? 'source' : 'sources'} · not checked yet` : 'no source yet · not checked yet',
      lines: [candidate.reason, 'No one has checked this product against a source yet.'],
    };
    columns[2].push(node);
    for (const criterion of plan.plan.criteria) edges.push({ from: `criterion:${criterion.id}`, to: node.id, state: 'known' });
    // A product with no backing page keeps a dashed "no source yet" edge: nothing is invented.
    if (backed.length === 0) edges.push({ from: intent.id, to: node.id, state: 'unknown' });
    products.push({ node, sources: backed });
  }

  const seen = new Set<string>();
  const sources: MapNode[] = [];
  for (const lead of leads) {
    if (seen.has(lead.url)) continue;
    seen.add(lead.url);
    const node: MapNode = {
      id: `source:${lead.url}`, kind: 'source', title: lead.title, href: lead.url,
      meta: [host(lead.url), lead.kind === 'category_metadata' ? 'about the category' : 'about a product', `read ${day(lead.observed_at)}`].join(' · '),
      lines: [lead.excerpt, 'Unverified: a page saying something does not make it true.'],
    };
    columns[3].push(node);
    sources.push(node);
    const backedBy = products.filter(product => product.sources.some(entry => entry.url === lead.url));
    if (backedBy.length > 0) for (const product of backedBy) edges.push({ from: product.node.id, to: node.id, state: 'known' });
    else edges.push({ from: intent.id, to: node.id, state: 'known' });
  }

  return { columns, edges, products, sources, defaultId: products[0]?.node.id ?? intent.id };
}

/** The live flow as a mind map; every card is a button and only its detail can open a source. */
export function PlanMap({ plan, research }: { plan: Plan; research: Research }) {
  const map = useMemo(() => buildMap(plan, research), [plan, research]);
  const [selected, setSelected] = useState<string | null>(null);
  const [paths, setPaths] = useState<{ key: string; d: string; state: MapEdge['state']; from: string; to: string }[]>([]);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const canvas = useRef<HTMLDivElement>(null);
  const nodes = useRef(new Map<string, HTMLElement>());
  const drawn = useRef('');
  const narrow = typeof window !== 'undefined' && window.matchMedia('(max-width: 700px)').matches;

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
      const next = map.edges.flatMap(edge => {
        const from = box(edge.from);
        const to = box(edge.to);
        if (!from || !to) return [];
        const x1 = from.x + from.w;
        const y1 = from.y + from.h / 2;
        const x2 = to.x;
        const y2 = to.y + to.h / 2;
        const bend = Math.max(24, (x2 - x1) / 2);
        return [{ key: `${edge.from}->${edge.to}`, state: edge.state, from: edge.from, to: edge.to, d: `M${x1},${y1} C${x1 + bend},${y1} ${x2 - bend},${y2} ${x2},${y2}` }];
      });
      const key = next.map(path => `${path.key}:${path.state}:${path.d}`).join('|');
      if (key !== drawn.current) {
        drawn.current = key;
        setPaths(next);
      }
      const bounds = { width: element.scrollWidth, height: element.scrollHeight };
      setSize(current => current.width === bounds.width && current.height === bounds.height ? current : bounds);
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(element);
    for (const node of nodes.current.values()) observer.observe(node);
    return () => observer.disconnect();
  }, [map]);

  const active = map.columns.flat().find(node => node.id === selected) ?? map.columns.flat().find(node => node.id === map.defaultId) ?? map.columns[0][0];
  return <section className="evidence-map mind-map" aria-label="Research map">
    <div className="map-head"><div><p className="eyebrow">How this came together</p><h2>Follow each product back to the pages we found.</h2><p className="map-caveat">Arrows show what came from what. A suggested product is not checked, a page saying something is not proof, and a missing value stays missing.</p><p className="map-legend"><span className="map-legend-solid" /> we found a source <span className="map-legend-dash" /> no source yet <span className="map-legend-gap" /> still missing</p></div>
      {plan.ember?.mode === 'synthetic' && <p className="map-fixture">Sample plan · test data</p>}</div>
    <p className="map-swipe">Four steps, left to right. Swipe the map sideways to read them all.</p>
    <div className="map-scroll" data-testid="research-map-scroll" role="group" aria-label="Map columns, left to right" tabIndex={0}>
      <div className="map-canvas" ref={canvas}>
        <svg className="map-edges" width={size.width} height={size.height} aria-hidden="true" focusable="false">
          <defs>
            <marker id="map-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" /></marker>
            <marker id="map-arrow-gap" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" /></marker>
          </defs>
          {paths.map(path => <path key={path.key} data-testid="research-map-edge" data-state={path.state} data-active={path.from === active.id || path.to === active.id} d={path.d} className={`map-edge map-edge--${path.state}`} markerEnd={`url(#${path.state === 'unknown' ? 'map-arrow-gap' : 'map-arrow'})`} />)}
        </svg>
        <div className="map-columns">
          {map.columns.map((column, index) => <div className="map-column" key={index}>
            <p className="map-column-label">{COLUMN_LABEL[index]}</p>
            {column.map(node => <button type="button" key={node.id} className={`map-node map-node--${node.kind}`} data-node-kind={node.kind} data-node-id={node.id} aria-pressed={active.id === node.id}
              ref={element => { if (element) nodes.current.set(node.id, element); else nodes.current.delete(node.id); }}
              onClick={() => setSelected(node.id)}>
              <span className="map-node-kind">{KIND_LABEL[node.kind]}</span>
              <strong>{node.title}</strong>
              {node.meta && <span className="map-node-meta">{node.meta}</span>}
            </button>)}
          </div>)}
        </div>
      </div>
    </div>
    <div className="map-detail" role="region" aria-label="Node detail" aria-live="polite">
      <p className="eyebrow">{KIND_LABEL[active.kind]} · selected</p>
      <h3>{active.title}</h3>
      {active.meta && <p className="map-detail-meta">{active.meta}</p>}
      {active.lines?.map(line => <p key={line}>{line}</p>)}
      {active.href && <a href={active.href} target="_blank" rel="noreferrer">Open source ↗</a>}
    </div>
    <details className="map-list" open={narrow}>
      <summary>Read the map as a list</summary>
      <div aria-label="Research map as a list">
        <p><strong>You asked:</strong> {map.columns[0][0].meta}. {map.columns[0][0].lines?.join(' ')}</p>
        <h4>What you compared</h4>
        <ul>{map.columns[1].filter(node => node.kind === 'criterion').map(node => <li key={node.id}>{node.title}: {node.meta}.</li>)}</ul>
        {map.products.map(product => <div key={product.node.id}>
          <h4>{product.node.title}</h4>
          <ul>
            <li>{product.node.meta}. {product.node.lines?.[0]}</li>
            {product.node.lines?.slice(1).map(line => <li key={line}>{line}</li>)}
          </ul>
        </div>)}
        <h4>Sources</h4>
        <ul>{map.sources.map(source => <li key={source.id}>{source.title} · <a href={source.href} target="_blank" rel="noreferrer">{source.href}</a> · {source.meta}</li>)}</ul>
        <h4>Never known</h4>
        <ul>{map.columns[1].filter(node => node.kind === 'gap').map(node => <li key={node.id}>{node.title}: {node.meta}.</li>)}</ul>
      </div>
    </details>
  </section>;
}
