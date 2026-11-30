import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { TracePage } from './TracePage.tsx';
import { ShopperPage } from './ShopperPage.tsx';
import { ExplorePage } from './ExplorePage.tsx';
import './style.css';
import './shopper.css';

const root = document.getElementById('root')!;

if (window.location.pathname === '/trace') {
  createRoot(root).render(
    <StrictMode>
      <TracePage />
    </StrictMode>,
  );
} else if (/^\/explore(\/|$)/.test(window.location.pathname)) {
  createRoot(root).render(
    <StrictMode>
      <ExplorePage />
    </StrictMode>,
  );
} else {
  createRoot(root).render(
  <StrictMode>
    <ShopperPage />
  </StrictMode>,
  );
}
