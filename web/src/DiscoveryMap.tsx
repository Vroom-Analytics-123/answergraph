import { useLayoutEffect, useRef, useState } from 'react';
import type { Criterion, Plan, Research } from './HomePage.tsx';

const host = (url: string) => { try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return url; } };

/** A criterion's typed value, said the way a shopper would read it. */
function typed(criterion: Criterion) {
  const { amount_cents: amount, currency, number, unit, text } = criterion.value;
  if (amount != null) return new Intl.NumberFormat('en-US', { style: 'currency', currency: currency ?? 'USD', maximumFractionDigits: 2 }).format(amount / 100);
  if (number != null) return unit ? `${number} ${unit}` : String(number);
  return text ?? '';
}

/**
 * The plan is the only source of this graph: intent in the hub, then the products Ember proposed
 * and the sources Exa returned. Every node below the hub is unverified, and the map says so.
 */
export function DiscoveryMap({ plan, research }: { plan: Plan; research: Research | null }) {
  const canvas = useRef<HTMLDivElement>(null);
  const nodes = useRef(new Map<string, HTMLElement>());
  const [paths, setPaths] = useState<{ key: string; d: string }[]>([]);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const leads = research?.sources ?? [];
  const ids = [...plan.plan.products.map((_, index) => `product-${index}`), ...leads.map((_, index) => `source-${index}`)];

  const bind = (id: string) => (element: HTMLElement | null) => {
    if (element) nodes.current.set(id, element);
    else nodes.current.delete(id);
  };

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
      const hub = box('hub');
      const next = hub ? ids.flatMap(id => {
        const to = box(id);
        if (!to) return [];
        const x1 = hub.x + hub.w;
        const y1 = hub.y + hub.h / 2;
        const x2 = to.x;
        const y2 = to.y + to.h / 2;
        return [{ key: id, d: `M${x1},${y1} C${x1 + 56},${y1} ${x2 - 56},${y2} ${x2},${y2}` }];
      }) : [];
      setPaths(next);
      setSize({ width: element.scrollWidth, height: element.scrollHeight });
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(element);
    for (const node of nodes.current.values()) observer.observe(node);
    return () => observer.disconnect();
  }, [plan, research]);

  return <div className="dm-canvas" ref={canvas} aria-label="Evidence map">
    <svg className="dm-edges" width={size.width} height={size.height} aria-hidden="true">
      {paths.map(path => <path key={path.key} d={path.d} className="dm-edge" />)}
    </svg>
    <div className="dm-grid">
      <div className="dm-hub" ref={bind('hub')}>
        <p className="dm-kind">You asked for</p>
        <p className="dm-intent">{plan.query}</p>
        {plan.plan.criteria.length > 0 && <div className="dm-chips">
          {plan.plan.criteria.map(criterion => {
            const detail = typed(criterion);
            // "Under $300 · $300.00" says the same thing twice; the value is only added when it adds.
            const repeats = detail.length > 0 && criterion.label.toLowerCase().includes(detail.toLowerCase());
            return <span className="dm-chip" data-origin={criterion.origin} key={criterion.id}>{repeats ? criterion.label : `${criterion.label}${detail ? ` · ${detail}` : ''}`}</span>;
          })}
        </div>}
        {plan.plan.unknowns.length > 0 && <p className="dm-unknown">We still don't know: {plan.plan.unknowns.join(' · ')}</p>}
      </div>

      <div className="dm-col">
        <p className="dm-label">Products worth a look · not checked yet</p>
        <div className="dm-stack">
          {plan.plan.products.map((candidate, index) => <div className="dm-node dm-node--product" ref={bind(`product-${index}`)} key={candidate.title}>
            <span className="dm-kind">Product</span>
            <strong>{candidate.title}</strong>
            <span className="dm-meta">{candidate.kind === 'named_model' ? 'Exact model' : 'Type of product'} · not checked yet</span>
          </div>)}
        </div>

        <p className="dm-label">Sources we found · open one to check</p>
        <div className="dm-stack">
          {leads.length === 0
            ? <p className="dm-empty">{research ? 'We found no source for this search.' : 'Sources appear once the search finishes.'}</p>
            : leads.map((lead, index) => <div className="dm-node dm-node--source" ref={bind(`source-${index}`)} key={lead.source_id}>
              <span className="dm-kind">{lead.kind === 'category_metadata' ? 'About the type of product' : 'About this product'}</span>
              <a href={lead.url} target="_blank" rel="noreferrer">{lead.title} ↗</a>
              <span className="dm-meta">{host(lead.url)} · unverified excerpt</span>
            </div>)}
        </div>
      </div>
    </div>
  </div>;
}
