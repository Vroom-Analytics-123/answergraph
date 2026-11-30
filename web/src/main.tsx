import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { TracePage } from './TracePage.tsx';
import { ShopperPage } from './ShopperPage.tsx';
import { ExplorePage } from './ExplorePage.tsx';
import { HomePage } from './HomePage.tsx';
import './style.css';
import './shopper.css';

const root = document.getElementById('root')!;

const path = window.location.pathname;

if (path === '/trace') {
  createRoot(root).render(
    <StrictMode>
      <TracePage />
    </StrictMode>,
  );
} else if (path === '/') {
  createRoot(root).render(
    <StrictMode>
      <HomePage />
    </StrictMode>,
  );
} else if (/^\/explore(\/|$)/.test(path)) {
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
