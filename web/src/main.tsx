import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { TracePage } from './TracePage.tsx';
import { ShopperPage } from './ShopperPage.tsx';
import './style.css';
import './shopper.css';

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
    <ShopperPage />
  </StrictMode>,
  );
}
