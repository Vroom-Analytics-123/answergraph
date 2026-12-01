import { test, expect } from '@playwright/test';

test('the gift shelf shows sourced products and never a ranking', async ({ page }) => {
  await page.goto('/');
  const shelf = page.getByLabel('Gift ideas', { exact: true });
  await expect(shelf).toBeVisible();
  await expect(shelf.getByRole('heading', { name: 'Real products. Every fact cites its page.' })).toBeVisible();

  const cards = shelf.locator('[data-testid="gift-card"]');
  await expect(await cards.count()).toBeGreaterThanOrEqual(5);

  // Every card links to the page that states its facts, and every link is a real https page.
  const hrefs = await cards.locator('a').evaluateAll(links => links.map(link => link.getAttribute('href') ?? ''));
  expect(hrefs.length).toBeGreaterThanOrEqual(5);
  for (const href of hrefs) expect(href).toMatch(/^https:\/\//);

  // A product whose page showed no price says so instead of guessing.
  await expect(shelf.getByText('Price not verified')).toHaveCount(2);
  // Prices that are shown carry the date they were read.
  await expect(shelf).toContainText('Prices were read 2026-12-01');

  // The shelf is candidates, not a ranking: no score, coverage or best-pick language.
  await expect(shelf).not.toContainText('%');
  await expect(shelf).not.toContainText('score');
  await expect(shelf).not.toContainText('Best');
});
