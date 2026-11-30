import { useState } from 'react';

const EXAMPLES = [
  'cordless vacuum for pet hair under $300',
  'robot vacuum under $400 for pet hair',
];

/** The AI-native entry: one intent, then the typed plan and its unverified leads. */
export function HomePage() {
  const [intent, setIntent] = useState('');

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
        <form className="intent" onSubmit={event => { event.preventDefault(); window.location.assign(`/explore?q=${encodeURIComponent(intent.trim())}`); }}>
          <label>Describe what you are deciding
            <textarea value={intent} onChange={event => setIntent(event.target.value)} placeholder="A cordless vacuum for pet hair under $300" rows={2} required />
          </label>
          <div className="intent-row">
            {EXAMPLES.map(example => <button type="button" key={example} onClick={() => setIntent(example)}>{example}</button>)}
          </div>
          <button type="submit" disabled={!intent.trim()}>Explore this</button>
        </form>
        <p className="ai-note">You get a typed plan first, then unverified leads with their sources. There is no catalog and no live feed here, and nothing is called verified until a source excerpt supports it.</p>
      </div>
    </section>

    <section className="home-next">
      <a className="home-card" href="/cameras">
        <span className="eyebrow">Sourced camera guide</span>
        <h2>Compare cameras with evidence</h2>
        <p>Four weighted criteria, recorded excerpts and a correction flow. The camera guide is unchanged and still here.</p>
      </a>
      <div className="home-card home-card--quiet">
        <span className="eyebrow">How this works</span>
        <h2>Intent, then plan, then leads</h2>
        <p>One model call turns your words into a plan. Two free searches can find leads. Nothing about where you are is sent unless you ask for local leads.</p>
      </div>
    </section>
  </main>;
}
