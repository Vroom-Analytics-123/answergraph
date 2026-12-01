type Criterion = {
  id: string; label: string; origin: 'query' | 'suggested'; why: string;
  value: { text: string | null; number: number | null; unit: string | null; currency: string | null; amount_cents: number | null };
};
type Candidate = { title: string; kind: 'named_model' | 'category_example'; aliases: string[]; reason: string };
type Lead = {
  source_id: string; kind: string; title: string; url: string; excerpt: string;
  observed_at: string; query?: string; synthetic?: boolean;
};
export type ResearchPlan = {
  query: string;
  plan: { category: { label: string }; products: Candidate[]; criteria: Criterion[]; unknowns: string[] };
};
export type ResearchLeads = { sources: Lead[] };

const host = (url: string) => { try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return url; } };

/** A criterion's typed value, said the way a shopper would read it. */
function typed(criterion: Criterion) {
  const { amount_cents: amount, currency, number, unit, text } = criterion.value;
  if (amount != null) return new Intl.NumberFormat('en-US', { style: 'currency', currency: currency ?? 'USD', maximumFractionDigits: 2 }).format(amount / 100);
  if (number != null) return unit ? `${number} ${unit}` : String(number);
  return text ?? '';
}

const words = (value: string) => value.toLowerCase().split(/[^a-z0-9]+/).filter(word => word.length >= 3);

/**
 * A source backs a product only when the product's own words appear in the source's title or the
 * query that found it. No match means no link: the card never invents one.
 */
function backing(candidate: Candidate, leads: Lead[]): Lead[] {
  const wanted = new Set([...words(candidate.title), ...candidate.aliases.flatMap(words)]);
  if (wanted.size === 0) return [];
  return leads.filter(lead => {
    const seen = new Set([...words(lead.title), ...words(lead.query ?? '')]);
    return [...wanted].some(word => seen.has(word));
  });
}

/**
 * Research results in the main page's card style: the filters first, then one card per product
 * anchored on the product and its source links, then every source as its own card. Everything
 * here is unverified, and the cards say so.
 */
export function ResearchResults({ plan, research }: { plan: ResearchPlan; research: ResearchLeads | null }) {
  const leads = research?.sources ?? [];
  return <div className="rr" aria-label="Research results">
    <p className="rr-asked">You asked for: <strong>{plan.query}</strong></p>
    {plan.plan.criteria.length > 0 && <div className="rr-filters" aria-label="Filters from your search">
      {plan.plan.criteria.map(criterion => {
        const detail = typed(criterion);
        // "Under $300 · $300.00" says the same thing twice; the value is only added when it adds.
        const repeats = detail.length > 0 && criterion.label.toLowerCase().includes(detail.toLowerCase());
        return <span className="rr-chip" data-testid="research-criterion" data-origin={criterion.origin} key={criterion.id}>{repeats ? criterion.label : `${criterion.label}${detail ? ` · ${detail}` : ''}`}</span>;
      })}
    </div>}

    <p className="rr-label">Products worth a look · not checked yet</p>
    <div className="rr-grid">
      {plan.plan.products.map(candidate => {
        const sources = backing(candidate, leads);
        return <article className="rr-card" data-testid="research-product" key={candidate.title}>
          <span className="rr-kind">{candidate.kind === 'named_model' ? 'Exact model' : 'Type of product'} · not checked yet</span>
          {sources.length > 0
            ? <a className="rr-name" href={sources[0].url} target="_blank" rel="noreferrer">{candidate.title} ↗</a>
            : <strong className="rr-name">{candidate.title}</strong>}
          <p className="rr-reason">{candidate.reason}</p>
          {candidate.aliases.length > 0 && <p className="rr-meta">Also called {candidate.aliases.join(', ')}</p>}
          {sources.length > 0 && <div className="rr-links">{sources.slice(0, 3).map(source => <a key={source.source_id} href={source.url} target="_blank" rel="noreferrer">{host(source.url)} ↗</a>)}</div>}
        </article>;
      })}
    </div>

    <p className="rr-label">Sources we found · open one to check</p>
    {leads.length === 0
      ? <p className="rr-empty">{research ? 'We found no source for this search.' : 'Sources appear once the search finishes.'}</p>
      : <div className="rr-grid">
        {leads.map(lead => <article className="rr-card" data-testid="research-source" data-kind={lead.kind} key={lead.source_id}>
          <span className="rr-kind">{lead.kind === 'category_metadata' ? 'About the type of product' : 'About this product'} · unverified</span>
          <a className="rr-name" href={lead.url} target="_blank" rel="noreferrer"><span>{lead.title}</span> ↗</a>
          <p className="rr-reason">{lead.excerpt}</p>
          <p className="rr-meta">{host(lead.url)} · observed {lead.observed_at}{lead.synthetic ? ' · sample' : ''}</p>
        </article>)}
      </div>}
    {plan.plan.unknowns.length > 0 && <p className="rr-unknown">We still don't know: {plan.plan.unknowns.join(' · ')}</p>}
  </div>;
}
