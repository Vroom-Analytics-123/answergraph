/**
 * The whole guide as one picture: your question, the pages we read, the facts we checked, the map.
 * It makes no argument and no promise — only the mode this run actually used.
 */
const STEPS = [
  { color: '#0e9f8a', title: 'Your question', note: 'what you typed', icon: 'question' },
  { color: '#0ea5e9', title: 'Pages we read', note: 'found with Exa', icon: 'pages' },
  { color: '#7c5cff', title: 'Facts we checked', note: 'each one linked', icon: 'fact' },
  { color: '#ec4899', title: 'The map', note: 'open any claim', icon: 'map' },
] as const;

const LABEL = 'A guide is made in four steps: your question, the pages we read, the facts we checked, and the map.';

/** The step notes name only what this run has, so the picture never overstates a sample. */
function note(index: number, live: boolean, sources: number, facts: number) {
  if (index === 1) return live ? `${sources} sources found` : 'not fetched live yet';
  if (index === 2) return live ? `${facts} facts, each linked` : 'test facts, each linked';
  return STEPS[index].note;
}

function Icon({ kind, color }: { kind: (typeof STEPS)[number]['icon']; color: string }) {
  switch (kind) {
    case 'question':
      return <>
        <path d="M2 6a6 6 0 016-6h32a6 6 0 016 6v20a6 6 0 01-6 6H24l-9 8v-8h-7a6 6 0 01-6-6z" fill="#eafaf6" stroke={color} strokeWidth="1.6" />
        <circle cx="15" cy="16" r="2.2" fill={color} /><circle cx="24" cy="16" r="2.2" fill={color} /><circle cx="33" cy="16" r="2.2" fill={color} />
      </>;
    case 'pages':
      return <>
        <rect x="8" y="1" width="30" height="38" rx="4" fill="#eef7ff" stroke={color} strokeWidth="1.6" />
        <rect x="17" y="7" width="30" height="38" rx="4" fill="#fff" stroke={color} strokeWidth="1.6" />
        <path d="M23 17h18M23 23h18M23 29h11" stroke={color} strokeWidth="1.6" strokeLinecap="round" />
      </>;
    case 'fact':
      return <>
        <circle cx="25" cy="22" r="19" fill="#f4f0ff" stroke={color} strokeWidth="1.6" />
        <path d="M16 23l6.5 6.5L35 15" fill="none" stroke={color} strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
      </>;
    case 'map':
      return <>
        <path d="M15 13L46 9M14 17L29 33M47 14L35 31" stroke={color} strokeWidth="1.4" strokeDasharray="3 3" />
        <circle cx="13" cy="12" r="6.5" fill="#fff" stroke={color} strokeWidth="1.8" />
        <circle cx="48" cy="8" r="6.5" fill="#fff" stroke={color} strokeWidth="1.8" />
        <circle cx="31" cy="35" r="6.5" fill="#fff" stroke={color} strokeWidth="1.8" />
      </>;
  }
}

function Arrow({ id }: { id: string }) {
  return <defs>
    <marker id={id} viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M0,0 L10,5 L0,10 z" fill="#b3ada1" />
    </marker>
  </defs>;
}

/** Wide screens: four cards in a row. Phones show the stacked picture below instead. */
function Wide({ live, sources, facts }: { live: boolean; sources: number; facts: number }) {
  return <svg className="guide-flow-wide" viewBox="0 0 960 190" role="img" aria-label={LABEL}>
    <Arrow id="guide-flow-arrow" />
    {STEPS.map((step, index) => <g key={step.title} transform={`translate(${8 + index * 240} 16)`}>
      <rect width="216" height="150" rx="16" fill="#fff" stroke="#e7e2d9" />
      <circle cx="27" cy="29" r="12" fill={step.color} />
      <text x="27" y="33.5" textAnchor="middle" fontSize="12" fontWeight="700" fill="#fff">{index + 1}</text>
      <text x="47" y="34" fontSize="14.5" fontWeight="700" fill="#171512">{step.title}</text>
      <g transform="translate(20 56)"><Icon kind={step.icon} color={step.color} /></g>
      <text x="20" y="130" fontSize="11.5" fill="#6b675f">{note(index, live, sources, facts)}</text>
    </g>)}
    {[0, 1, 2].map(index => <path key={index} d={`M${228 + index * 240} 91H${242 + index * 240}`} stroke="#b3ada1" strokeWidth="1.6" markerEnd="url(#guide-flow-arrow)" />)}
  </svg>;
}

/** Phones: the same four steps, stacked, at a size the words can actually be read at. */
function Tall({ live, sources, facts }: { live: boolean; sources: number; facts: number }) {
  return <svg className="guide-flow-tall" viewBox="0 0 320 292" role="img" aria-label={LABEL}>
    <Arrow id="guide-flow-arrow-tall" />
    {STEPS.map((step, index) => {
      const y = index * 76;
      return <g key={step.title} transform={`translate(0 ${y})`}>
        <rect width="320" height="64" rx="14" fill="#fff" stroke="#e7e2d9" />
        <circle cx="28" cy="32" r="12" fill={step.color} />
        <text x="28" y="36.5" textAnchor="middle" fontSize="12" fontWeight="700" fill="#fff">{index + 1}</text>
        <text x="50" y="29" fontSize="13.5" fontWeight="700" fill="#171512">{step.title}</text>
        <text x="50" y="47" fontSize="11.5" fill="#6b675f">{note(index, live, sources, facts)}</text>
        {index < 3 && <path d={`M28 ${y + 64}v10`} stroke="#b3ada1" strokeWidth="1.6" markerEnd="url(#guide-flow-arrow-tall)" />}
      </g>;
    })}
  </svg>;
}

export function GuideFlow({ mode, sources, facts }: { mode?: string; sources: number; facts: number }) {
  const live = mode === 'live';
  return <figure className="guide-flow" data-testid="guide-flow" data-mode={live ? 'live' : 'sample'}>
    <Wide live={live} sources={sources} facts={facts} />
    <Tall live={live} sources={sources} facts={facts} />
    <figcaption className="guide-flow-note">{live
      ? `Live run · ${sources} pages read · ${facts} facts · every claim links to its page`
      : 'Sample run · no live search has run yet, so the pages and facts here are test data'}</figcaption>
  </figure>;
}
