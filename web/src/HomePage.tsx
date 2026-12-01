import { useEffect, useState } from 'react';
import { GiftShelfView, type GiftShelf } from './ShopperPage.tsx';

const EXAMPLES = [
  'cordless vacuum for pet hair under $300',
  'robot vacuum under $400 for pet hair',
];

/** The AI-native entry: one intent, then the typed plan and its unverified leads. */
export function HomePage() {
  const [intent, setIntent] = useState('');
  const [gifts, setGifts] = useState<GiftShelf | null>(null);

  useEffect(() => {
    let active = true;
    // Curated manufacturer facts are a public read with no model call, so the entry page can show
    // real products with their sources before anyone signs in.
    void fetch('/api/gifts').then(response => (response.ok ? response.json() : null))
      .then((shelf: GiftShelf | null) => { if (active && shelf) setGifts(shelf); })
      .catch(() => {});
    return () => { active = false; };
  }, []);

  return <main className="home">
    <header>
      <a className="wordmark" href="/" aria-label="AnswerGraph home">a<span>g</span><b>AnswerGraph</b></a>
      <span>Evidence before answers.</span>
      <a className="nav-link" href="/cameras">Camera guides</a>
    </header>

    <section className="home-hero">
      <div className="ai-hero">
        <p className="ai-eyebrow">AnswerGraph · intent to evidence</p>
        <h1>What are you deciding?</h1>
        <form className="intent" onSubmit={event => {
          event.preventDefault();
          // The intent is private text, so it is handed over in this tab's memory rather than the URL.
          sessionStorage.setItem('answergraph:intent', intent.trim());
          window.location.assign('/explore');
        }}>
          <label>Describe what you are deciding
            <textarea value={intent} onChange={event => setIntent(event.target.value)} placeholder="A cordless vacuum for pet hair under $300" rows={2} required />
          </label>
          <div className="intent-row">
            {EXAMPLES.map(example => <button type="button" key={example} onClick={() => setIntent(example)}>{example}</button>)}
          </div>
          <button type="submit" disabled={!intent.trim()}>Explore this</button>
        </form>
        <p className="ai-note">You get a typed plan first, then leads you can inspect with their sources. Plans and leads stay unverified, and a supporting excerpt is judged by the trust policy rather than accepted on its own.</p>
      </div>
    </section>

    {/* Real products, real sources: the visitor sees what the evidence looks like before signing in. */}
    {gifts && <GiftShelfView
      shelf={gifts}
      onSearch={query => window.location.assign(`/cameras?q=${encodeURIComponent(query)}`)}
      onFlow={nextIntent => window.location.assign(`/cameras?intent=${encodeURIComponent(nextIntent)}`)}
    />}

    <section className="home-next">
      <a className="home-card" href="/cameras">
        <span className="eyebrow">Sourced camera guide</span>
        <h2>Compare cameras with evidence</h2>
        <p>Four weighted criteria, recorded excerpts and a correction flow, so you can see why one camera fits and another does not.</p>
      </a>
      <div className="home-card home-card--quiet">
        <span className="eyebrow">How this works</span>
        <h2>Intent, then plan, then leads</h2>
        <p>Describe the decision and get a plan you can inspect, with sources you can check and gaps left visible. Nothing about where you are is sent unless you ask for local leads.</p>
      </div>
    </section>
  </main>;
}
