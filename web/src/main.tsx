import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { TracePage } from './TracePage.tsx';
import './style.css';

const root = document.getElementById('root')!;

if (window.location.pathname === '/trace') {
  createRoot(root).render(
    <StrictMode>
      <TracePage />
    </StrictMode>,
  );
} else {
  createRoot(root).render(
  <StrictMode>
    <main>
      <header><span className="mark" aria-hidden="true">a<span>g</span></span><span>Evidence before answers.</span></header>
      <section aria-labelledby="title">
        <p className="eyebrow"><span aria-hidden="true" /> Foundation preview</p>
        <h1 id="title">AnswerGraph</h1>
        <p className="intro">A foundation for answers<br />you can trace.</p>
        <p className="note">The scaffold is ready. Guides, sources, and verified edits are still to come.</p>
      </section>
      <footer><span>Story 1.1</span><span>No provider calls. No sample claims.</span></footer>
    </main>
  </StrictMode>,
  );
}
