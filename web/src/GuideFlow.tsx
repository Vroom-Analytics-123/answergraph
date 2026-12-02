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
        <path d="M2 6a6 6 0 016-6h32a6 6 0 016 6v20a6 6 0 01-6 6H24l-9 8v-8h-7a6 6 0 01-6-6z" fill="none" stroke={color} strokeWidth="1.6" />
        <circle cx="15" cy="16" r="2.2" fill={color} /><circle cx="24" cy="16" r="2.2" fill={color} /><circle cx="33" cy="16" r="2.2" fill={color} />
      </>;
    case 'pages':
      return <>
        <rect x="8" y="1" width="30" height="38" rx="4" fill="none" stroke={color} strokeWidth="1.6" />
        <rect x="17" y="7" width="30" height="38" rx="4" fill="none" stroke={color} strokeWidth="1.6" />
        <path d="M23 17h18M23 23h18M23 29h11" stroke={color} strokeWidth="1.6" strokeLinecap="round" />
      </>;
    case 'fact':
      return <>
        <circle cx="25" cy="22" r="19" fill="none" stroke={color} strokeWidth="1.6" />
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

/** The same dotted panel, gradient root and teal curves the guide's evidence map uses. */
function Canvas({ id, width, height }: { id: string; width: number; height: number }) {
  return <>
    <defs>
      <linearGradient id={`${id}-root`} x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stopColor="#0e9f8a" /><stop offset=".38" stopColor="#0ea5e9" /><stop offset=".72" stopColor="#7c5cff" /><stop offset="1" stopColor="#ec4899" />
      </linearGradient>
      <pattern id={`${id}-dots`} width="16" height="16" patternUnits="userSpaceOnUse">
        <circle cx="1.5" cy="1.5" r="1" fill="#e7e2d9" />
      </pattern>
      <marker id={`${id}-arrow`} viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
        <path d="M0,0 L10,5 L0,10 z" fill="#a8c9c1" />
      </marker>
    </defs>
    <rect width={width} height={height} rx="14" fill="#fffdf8" />
    <rect width={width} height={height} rx="14" fill={`url(#${id}-dots)`} />
    <rect x="0" y="0" width={width} height={height} rx="14" fill="none" stroke="#e7e2d9" />
  </>;
}

/** Wide screens: four cards in a row. Phones show the stacked picture below instead. */
function Wide({ live, sources, facts }: { live: boolean; sources: number; facts: number }) {
  return <svg className="guide-flow-wide" viewBox="0 0 960 188" role="img" aria-label={LABEL}>
    <Canvas id="guide-flow-wide" width={960} height={188} />
    {STEPS.map((step, index) => {
      const root = index === 0;
      return <g key={step.title} transform={`translate(${10 + index * 238} 24)`}>
        <rect width="216" height="140" rx="14" fill={root ? 'url(#guide-flow-wide-root)' : '#fff'} stroke={root ? 'none' : '#e7e2d9'} />
        {/* The root carries the map's gradient; the other steps keep its coloured left bar. */}
        {!root && <rect x="0" y="36" width="3" height="46" rx="1.5" fill={step.color} />}
        <circle cx="27" cy="26" r="12" fill={root ? '#ffffff33' : step.color} />
        <text x="27" y="30.5" textAnchor="middle" fontSize="12" fontWeight="700" fill="#fff">{index + 1}</text>
        <text x="48" y="31" fontSize="14.5" fontWeight="700" fill={root ? '#fff' : '#171512'}>{step.title}</text>
        <g transform="translate(20 44)"><Icon kind={step.icon} color={root ? '#fff' : step.color} /></g>
        <text x="20" y="128" fontSize="11.5" fill={root ? '#eafaf6' : '#6b675f'}>{note(index, live, sources, facts)}</text>
      </g>;
    })}
    {[0, 1, 2].map(index => <path key={index} d={`M${231 + index * 238} 94 C${236 + index * 238} 94 ${240 + index * 238} 94 ${245 + index * 238} 94`}
      stroke="#a8c9c1" strokeWidth="1.6" fill="none" markerEnd="url(#guide-flow-wide-arrow)" />)}
  </svg>;
}

/** Phones: the same four steps, stacked, at a size the words can actually be read at. */
function Tall({ live, sources, facts }: { live: boolean; sources: number; facts: number }) {
  return <svg className="guide-flow-tall" viewBox="0 0 320 340" role="img" aria-label={LABEL}>
    <Canvas id="guide-flow-tall" width={320} height={340} />
    {STEPS.map((step, index) => {
      const y = 16 + index * 80;
      const root = index === 0;
      return <g key={step.title} transform={`translate(12 ${y})`}>
        <rect width="296" height="68" rx="12" fill={root ? 'url(#guide-flow-tall-root)' : '#fff'} stroke={root ? 'none' : '#e7e2d9'} />
        {!root && <rect x="0" y="14" width="3" height="40" rx="1.5" fill={step.color} />}
        <circle cx="32" cy="34" r="12" fill={root ? '#ffffff33' : step.color} />
        <text x="32" y="38.5" textAnchor="middle" fontSize="12" fontWeight="700" fill="#fff">{index + 1}</text>
        <text x="54" y="31" fontSize="13.5" fontWeight="700" fill={root ? '#fff' : '#171512'}>{step.title}</text>
        <text x="54" y="49" fontSize="11.5" fill={root ? '#eafaf6' : '#6b675f'}>{note(index, live, sources, facts)}</text>
        {index < 3 && <path d={`M32 ${y + 68}v6`} stroke="#a8c9c1" strokeWidth="1.6" markerEnd="url(#guide-flow-tall-arrow)" />}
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
