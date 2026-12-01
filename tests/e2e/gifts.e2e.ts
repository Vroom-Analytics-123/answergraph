import { test, expect } from '@playwright/test';

test('the gift shelf shows sourced products and never a ranking', async ({ page }) => {
  await page.goto('/cameras');
  const shelf = page.getByLabel('Gift ideas', { exact: true });
  await expect(shelf).toBeVisible();
  await expect(shelf.getByRole('heading', { name: 'Real products. Every fact cites its page.' })).toBeVisible();

  const cards = shelf.locator('[data-testid="gift-card"]');
  await expect(await cards.count()).toBeGreaterThanOrEqual(5);

  // Photos are real photographs of the exact product, shipped with the app and credited on the card.
  // A product with no freely licensed photo shows none rather than a generated stand-in.
  const images = await cards.locator('img').evaluateAll(nodes => nodes.map(node => node.getAttribute('src') ?? ''));
  expect(images).toHaveLength(4);
  for (const src of images) expect(src).toMatch(/^\/products\/[a-z0-9-]+\.jpg$/);

  // Every card links to the page that states its facts, and every link is a real https page.
  const hrefs = await cards.locator('a').evaluateAll(links => links.map(link => link.getAttribute('href') ?? ''));
  expect(hrefs.length).toBeGreaterThanOrEqual(5);
  for (const href of hrefs) expect(href).toMatch(/^https:\/\//);

  // A product whose page showed no price says so instead of guessing.
  await expect(shelf.getByText('Price not verified')).toHaveCount(2);
  // Prices that are shown carry the date they were read.
  await expect(shelf).toContainText('Prices were read 2026-12-01');
  // Each photo names its photographer and licence, and links back to the file it came from.
  await expect(shelf.getByText(/^Photo: .+CC BY/)).toHaveCount(4);
  // A no-derivatives photo is shown whole rather than cropped to the frame.
  await expect(cards.locator('img[style*="contain"]')).toHaveCount(1);
  // The product with no licensed photo says so in its own frame instead of showing a stand-in.
  await expect(shelf.getByText('No free photo of this model')).toHaveCount(1);

  // The shelf is candidates, not a ranking: no score, coverage or best-pick language.
  await expect(shelf).not.toContainText('%');
  await expect(shelf).not.toContainText('score');
  await expect(shelf).not.toContainText('Best');
});

test('the home page shows real sourced products before any sign-in, and hands a card over', async ({ page }) => {
  await page.goto('/');
  const shelf = page.getByLabel('Gift ideas', { exact: true });
  await expect(shelf).toBeVisible();
  await expect(shelf.getByTestId('gift-card')).toHaveCount(5);
  await expect(shelf).toContainText('Real products. Every fact cites its page.');
  await expect(shelf).toContainText('Price not verified');

  // A card hands the query to the page that holds the saved answers instead of relinking a retailer.
  await shelf.getByTestId('gift-card').first().getByRole('button', { name: 'Search saved guides' }).click();
  await expect(page).toHaveURL(/\/cameras$/);
  await expect(page.getByLabel('Saved answers')).toContainText('No saved guides match');
  await expect(page.locator('.saved-search input')).toHaveValue('Sony WH-1000XM5');
});

test('a gift card acts inside the product, and names the limit it cannot cross', async ({ page }) => {
  await page.goto('/cameras');
  const shelf = page.getByLabel('Gift ideas', { exact: true });

  // The shelf repeats the guide flow's own words instead of implying a comparison it cannot run.
  await expect(shelf).toContainText('Ranked guides: Cameras only for now.');
  // Neither gift category is covered by the ranked flow, so no card is offered that action.
  await expect(shelf.getByRole('button', { name: 'Compare in the guide flow' })).toHaveCount(0);

  // What the host does hold is one public read away: a card can ask for saved answers by name.
  await shelf.getByTestId('gift-card').first().getByRole('button', { name: 'Search saved guides' }).click();
  const answers = page.getByLabel('Saved answers');
  await expect(answers).toBeVisible();
  await expect(answers).toContainText('No saved guides match');
  await expect(page.locator('.saved-search input')).toHaveValue('Sony WH-1000XM5');
});
