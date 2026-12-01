import { useLayoutEffect, useMemo, useRef, useState } from 'react';

type Evidence = { predicate: string; summary: string; source_url?: string };
type Camera = {
  label?: string; name?: string; weight_g: number | null; megapixels: number | null; fps_4k: number | null;
  ibis_stops: number | null; price_cents: number | null; price_source: string | null; spec_source: string; evidence: Evidence[];
};
export type EvidenceMapView = {
  resolution: { constraints: { priority: string | null; budget_max_usd_cents: number | null } | null; assumptions: { note: string }[] };
  ranking?: {
    candidates: { subject_id: string; score: number; coverage_percent: number; criteria: { criterion: string; known: boolean; weight_percent: number }[]; uncertain: string[] }[];
    excluded: { subject_id: string; reason: string }[];
    weights: { criterion: string; weight_percent: number }[];
  };
  catalog?: Record<string, Camera>;
  sources?: { url: string; publisher?: string; license?: string; retrieved_at?: string; subject_id?: string }[];
  source_errors?: { url: string; error: string }[];
  limitations?: string[];
  coverage?: { unknowns?: string[] };
  ember?: { mode?: string };
};

type Kind = 'intent' | 'criterion' | 'product' | 'evidence' | 'gap' | 'source';
type MapNode = { id: string; kind: Kind; title: string; meta?: string; lines?: string[]; href?: string; gap?: 'ibis' | 'spec' | 'offer' | 'guide' };
type MapEdge = { from: string; to: string; state: 'known' | 'unknown' };
type Map = { columns: MapNode[][]; edges: MapEdge[]; products: { node: MapNode; camera?: Camera; evidence: MapNode[]; gaps: MapNode[] }[]; sources: MapNode[]; defaultId: string };

const KIND_LABEL: Record<Kind, string> = { intent: 'Intent', criterion: 'Criterion', product: 'Product', evidence: 'Evidence', gap: 'Gap', source: 'Source' };
const PREDICATES: Record<string, string> = { weight: 'Weight', sensor_megapixels: 'Sensor', max_video_fps4k: '4K frame rate', ibis_stops: 'IBIS stops' };
const COLUMN_LABEL = ['Intent', 'Criteria and guide gaps', 'Products', 'Evidence and gaps', 'Sources'];
const SPEC_FIELDS: [keyof Camera, string][] = [['weight_g', 'Weight'], ['megapixels', 'Sensor'], ['fps_4k', '4K frame rate'], ['ibis_stops', 'IBIS stops']];
const reason = (value: string) => value.replaceAll('_', ' ');
const host = (url: string) => { try { return new URL(url).hostname; } catch { return url; } };
const money = (cents: number) => new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }).format(cents / 100);

/** The saved guide is the only source: no node exists without a recorded field behind it. */
function buildMap(view: EvidenceMapView & { ranking: NonNullable<EvidenceMapView['ranking']> }, saved: boolean): Map {
  const columns: MapNode[][] = [[], [], [], [], []];
  const edges: MapEdge[] = [];
  const catalog = view.catalog ?? {};
  const constraints = view.resolution.constraints;
  const intent: MapNode = {
    id: 'intent', kind: 'intent', title: 'Shopping intent',
    meta: [constraints?.priority ? `${reason(constraints.priority)} priority` : null, constraints?.budget_max_usd_cents ? `budget ${money(constraints.budget_max_usd_cents)}` : 'no budget ceiling'].filter(Boolean).join(' · '),
    lines: [
      ...view.resolution.assumptions.map(assumption => assumption.note),
      ...(view.ember?.mode === 'synthetic' ? ['Synthetic test guide: fixture excerpts, not retrieved Wikipedia text.'] : []),
      ...(view.limitations ?? []),
    ],
  };
  columns[0].push(intent);
  for (const weight of view.ranking.weights) {
    const node: MapNode = {
      id: `criterion:${weight.criterion}`, kind: 'criterion', title: reason(weight.criterion),
      meta: `${weight.weight_percent}% weight`,
      lines: ['A ranking weight from this saved guide, not a product claim.'],
    };
    columns[1].push(node);
    edges.push({ from: intent.id, to: node.id, state: 'known' });
  }
  // Guide-level gaps belong to the intent: no product has evidence for them yet.
  for (const unknown of view.coverage?.unknowns ?? []) {
    const node: MapNode = { id: `gap:guide:${unknown}`, kind: 'gap', gap: 'guide', title: unknown, meta: 'unknown, not filled in', lines: ['Recorded as unknown by this guide; it is not filled in from anywhere else.'] };
    columns[1].push(node);
    edges.push({ from: intent.id, to: node.id, state: 'known' });
  }
  for (const failure of view.source_errors ?? []) {
    const node: MapNode = { id: `gap:source:${failure.url}`, kind: 'gap', gap: 'guide', title: 'Source unavailable', meta: failure.error, lines: [failure.url], href: failure.url };
    columns[1].push(node);
    edges.push({ from: intent.id, to: node.id, state: 'known' });
  }

  const sourceIndex = new Map<string, MapNode>();
  const sourceNode = (url: string, listed?: { publisher?: string; license?: string; retrieved_at?: string; subject_id?: string }) => {
    const existing = sourceIndex.get(url);
    if (existing) return existing;
    const article = listed?.subject_id ? catalog[listed.subject_id]?.label ?? listed.subject_id : null;
    const node: MapNode = {
      id: `source:${url}`, kind: 'source', title: article ? `${article} article` : listed?.publisher ?? host(url), href: url,
      meta: [listed?.publisher ?? host(url), listed?.license ? `License ${listed.license}` : 'License not recorded', listed?.retrieved_at ? `retrieved ${listed.retrieved_at}` : null].filter(Boolean).join(' · '),
      lines: ['A global evidence source recorded with this guide. It supports the excerpts above; it is not proof of correctness.'],
    };
    sourceIndex.set(url, node);
    columns[4].push(node);
    return node;
  };

  const products: Map['products'] = [];
  const productNodes = [
    ...view.ranking.candidates.map((candidate, index) => ({ subject: candidate.subject_id, candidate, reason: null as string | null, index })),
    ...view.ranking.excluded.map(excluded => ({ subject: excluded.subject_id, candidate: null, reason: excluded.reason, index: -1 })),
  ];
  for (const { subject, candidate, reason: excludedReason } of productNodes) {
    const camera = catalog[subject];
    const name = camera?.label ?? camera?.name ?? subject;
    const node: MapNode = {
      id: `product:${subject}`, kind: 'product', title: name,
      meta: candidate ? `${candidate.coverage_percent}% coverage · fit ${(candidate.score / 100).toFixed(1)}/100` : 'ranked out',
      href: camera?.spec_source,
      lines: [
        ...(candidate ? [
          `Coverage ${candidate.coverage_percent}% counts which weighted criteria have accepted evidence; it is not confidence.`,
          ...candidate.criteria.map(entry => `${reason(entry.criterion)}: ${entry.known ? 'accepted evidence' : 'no accepted evidence'}`),
        ] : [`Left out: ${reason(excludedReason ?? '')}`]),
        'Source-supported specifications are not verified truth.',
      ],
    };
    columns[2].push(node);
    if (candidate) {
      for (const entry of candidate.criteria) edges.push({ from: `criterion:${entry.criterion}`, to: node.id, state: entry.known ? 'known' : 'unknown' });
    } else {
      edges.push({ from: intent.id, to: node.id, state: 'known' });
    }
    const evidence: MapNode[] = [];
    for (const item of camera?.evidence ?? []) {
      const fact: MapNode = {
        id: `evidence:${subject}:${item.predicate}`, kind: 'evidence',
        title: PREDICATES[item.predicate] ?? reason(item.predicate), meta: item.summary,
        lines: [saved ? 'Recorded excerpt; the source is linked, not independently verified.' : 'Curated specification summary; the source is linked, not independently verified.'], href: item.source_url ?? camera?.spec_source,
      };
      columns[3].push(fact);
      evidence.push(fact);
      edges.push({ from: node.id, to: fact.id, state: 'known' });
      if (item.source_url) edges.push({ from: fact.id, to: sourceNode(item.source_url, view.sources?.find(source => source.url === item.source_url)).id, state: 'known' });
    }
    const gaps: MapNode[] = [];
    const gap = (id: string, kind: 'ibis' | 'spec' | 'offer', title: string, meta: string, lines: string[]) => {
      const item: MapNode = { id: `gap:${subject}:${id}`, kind: 'gap', gap: kind, title, meta, lines };
      columns[3].push(item);
      gaps.push(item);
      edges.push({ from: node.id, to: item.id, state: 'known' });
    };
    for (const [field, label] of SPEC_FIELDS) {
      if (camera && camera[field] == null) {
        gap(field, field === 'ibis_stops' ? 'ibis' : 'spec', label,
          field === 'ibis_stops' ? 'No comparable rating' : 'No accepted evidence',
          ['Recorded as unknown, not zero: no accepted source excerpt covers this field for this product.']);
      }
    }
    if (!camera || camera.price_cents === null || camera.price_source === null) {
      gap('offer', 'offer', 'Offer', 'No retailer offer acquired',
        ['This guide records no price, stock, currency or observation time, so no offer is shown.']);
    }
    products.push({ node, camera, evidence, gaps });
  }
  // Retrieved sources with no accepted excerpt still belong on the map, at the end.
  for (const source of view.sources ?? []) sourceNode(source.url, source);

  return {
    columns, edges, products, sources: columns[4],
    defaultId: view.ranking.candidates[0] ? `product:${view.ranking.candidates[0].subject_id}` : intent.id,
  };
}

export function EvidenceMap({ view, saved }: { view: EvidenceMapView; saved: boolean }) {
  const map = useMemo(() => view.ranking ? buildMap({ ...view, ranking: view.ranking }, saved) : null, [view, saved]);
  const [selected, setSelected] = useState<string | null>(null);
  const [paths, setPaths] = useState<{ key: string; d: string; state: MapEdge['state']; from: string; to: string }[]>([]);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const canvas = useRef<HTMLDivElement>(null);
  const nodes = useRef(new Map<string, HTMLElement>());
  const drawn = useRef('');
  const narrow = typeof window !== 'undefined' && window.matchMedia('(max-width: 700px)').matches;

  useLayoutEffect(() => {
    const element = canvas.current;
    if (!element || !map) return;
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
      // Edges keep their endpoints so the selected branch can be emphasised without redrawing.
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

  if (!map) return null;
  const active = map.columns.flat().find(node => node.id === selected) ?? map.columns.flat().find(node => node.id === map.defaultId) ?? map.columns[0][0];
  return <section className="evidence-map" aria-label="Evidence map">
    <div className="map-head"><div><p className="eyebrow">03 / Evidence map</p><h2>{saved ? 'Follow the evidence from intent to source.' : 'See how this comparison is assembled.'}</h2><p className="map-caveat">{saved ? '' : 'Curated specification facts and their links, not retrieved page excerpts. '}Arrows follow recorded provenance. Coverage is not confidence. Source-supported is not verified truth, and missing values stay gaps.</p><p className="map-legend"><span className="map-legend-solid" /> accepted evidence <span className="map-legend-dash" /> no accepted evidence <span className="map-legend-gap" /> gap</p></div>
      {view.ember?.mode === 'synthetic' && <p className="map-fixture">Synthetic test guide · fixture excerpts</p>}</div>
    <div className="map-scroll" data-testid="evidence-map-scroll">
      <div className="map-canvas" ref={canvas}>
        <svg className="map-edges" width={size.width} height={size.height} aria-hidden="true" focusable="false">
          <defs>
            <marker id="map-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" /></marker>
            <marker id="map-arrow-gap" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" /></marker>
          </defs>
          {paths.map(path => <path key={path.key} data-testid="evidence-map-edge" data-state={path.state} data-active={path.from === active.id || path.to === active.id} d={path.d} className={`map-edge map-edge--${path.state}`} markerEnd={`url(#${path.state === 'unknown' ? 'map-arrow-gap' : 'map-arrow'})`} />)}
        </svg>
        <div className="map-columns">
          {map.columns.map((column, index) => <div className="map-column" key={index}>
            <p className="map-column-label">{COLUMN_LABEL[index]}</p>
            {column.map(node => <button type="button" key={node.id} className={`map-node map-node--${node.kind}`} data-node-kind={node.kind} data-node-id={node.id} data-gap={node.gap} aria-pressed={active.id === node.id}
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
      <div aria-label="Evidence map as a list">
        <p><strong>Intent:</strong> {map.columns[0][0].meta}. {map.columns[0][0].lines?.join(' ')}</p>
        <p><strong>Criteria:</strong> {(view.ranking?.weights ?? []).map(weight => `${reason(weight.criterion)} ${weight.weight_percent}%`).join(' · ')}</p>
        {map.products.map(product => <div key={product.node.id}>
          <h4>{product.node.title}</h4>
          <ul>
            <li>{product.node.meta}. {product.node.lines?.[0]}</li>
            {product.evidence.map(item => <li key={item.id}>Evidence · {item.title}: {item.meta} — source: {item.href ? host(item.href) : 'not recorded'}.</li>)}
            {product.gaps.map(item => <li key={item.id}>Gap · {item.title}: {item.meta}.</li>)}
          </ul>
        </div>)}
        <h4>Sources</h4>
        <ul>{map.sources.map(source => <li key={source.id}>{source.title} · <a href={source.href} target="_blank" rel="noreferrer">{source.href}</a> · {source.meta}</li>)}</ul>
        <h4>Guide gaps</h4>
        <ul>{map.columns[1].filter(node => node.kind === 'gap').map(node => <li key={node.id}>{node.title}: {node.meta}.</li>)}</ul>
      </div>
    </details>
  </section>;
}
