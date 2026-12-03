import { test, expect, type Page, type Route } from '@playwright/test';

// Sample mode answers every search from the saved guides, and those carry no picture
// URLs. A live search does carry them, so the tests add the URLs a live answer would
// have and stub the picture bytes: the test never opens the network, and the browser's
// 1x1 guard is exercised on purpose instead of by accident.
const PICTURE = 'https://m.media-amazon.com/images/P/B000000001.01._AA320_.jpg';
const SMALL = /^https:\/\/m\.media-amazon\.com\/images\/P\//;
// Amazon answers a missing picture with a 1x1 placeholder; a real picture is larger.
const PLACEHOLDER = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  'base64',
);
const PIXEL = '<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"></svg>';

async function withPictures(route: Route) {
  const response = await route.fetch();
  const map = await response.json();
  for (const product of map.products ?? []) product.image = PICTURE;
  await route.fulfill({ response, json: map });
}

async function openDadGuide(page: Page) {
  await page.goto('/');
  await page.getByTestId('gift-guide').filter({ hasText: 'Gifts for Dad' }).first().click();
  await expect(page.getByTestId('map')).toBeVisible();
}

test('a guide with pictures shows small images beside the products and the winners', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await page.route('**/api/search', withPictures);
  await page.route('https://m.media-amazon.com/images/**', route => route.fulfill({ status: 200, contentType: 'image/svg+xml', body: PIXEL }));
  await openDadGuide(page);

  const products = page.getByTestId('product');
  await expect(products.first()).toBeVisible();
  const rows = await products.count();
  expect(rows).toBeGreaterThan(0);

  // Every row keeps its slot, and every slot holds the small picture the answer listed.
  await expect(page.locator('[data-testid="product"] .thumb-slot')).toHaveCount(rows);
  const pictures = page.locator('[data-testid="product"] .thumb-slot img.thumb');
  await expect(pictures).toHaveCount(rows);
  await expect(pictures.first()).toHaveAttribute('src', SMALL);
  await expect(page.locator('.product-list')).toHaveClass(/with-images/);

  // The winners table carries the same picture, smaller, for its top rows.
  const winners = page.getByTestId('winners-table');
  const shown = Math.min(rows, 8);
  await expect(winners.locator('.thumb-slot.small')).toHaveCount(shown);
  await expect(winners.locator('img.thumb')).toHaveCount(shown);
  await expect(winners.locator('img.thumb').first()).toHaveAttribute('src', SMALL);
  await expect(page.locator('section.winners')).toHaveClass(/with-images/);

  expect(errors).toEqual([]);
});

test('a placeholder picture hides itself but the slot keeps the names aligned', async ({ page }) => {
  await page.route('**/api/search', withPictures);
  await page.route('https://m.media-amazon.com/images/**', route => route.fulfill({ status: 200, contentType: 'image/png', body: PLACEHOLDER }));
  await openDadGuide(page);

  const first = page.getByTestId('product').first();
  await expect(first).toBeVisible();
  await first.scrollIntoViewIfNeeded();
  // A 1x1 placeholder is not a picture: the frame goes, the slot stays.
  await expect(first.locator('img.thumb')).toHaveCount(0);
  await expect(first.locator('.thumb-slot')).toHaveCount(1);
});
