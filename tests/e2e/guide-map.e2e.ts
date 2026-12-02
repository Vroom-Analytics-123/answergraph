import { test, expect } from '@playwright/test';

const HEADPHONES = 'noise cancelling headphones with a long battery';

async function draw(page: import('@playwright/test').Page, query: string) {
  await page.goto('/');
  await page.getByLabel('What are you looking for?').fill(query);
  await page.getByRole('button', { name: 'Search and compare' }).click();
  await expect(page.getByTestId('map')).toBeVisible();
}

test('a search becomes a weighted map with cited values and a winners table', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await draw(page, HEADPHONES);

  // The title is the product being searched, and the columns are filters, products, values.
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Headphones');
  await expect(page.getByTestId('filter')).toHaveCount(5);
  await expect(page.getByTestId('product')).toHaveCount(50);
  await expect(page.getByTestId('value')).toHaveCount(5);
  await expect(page.getByTestId('value').locator('a')).toHaveCount(5);
  await expect(page.getByTestId('search-steps').getByText('Ranked in your browser')).toBeVisible();
  await expect(page.getByText(/left out over/)).toHaveCount(0);

  // Selecting the cheapest product makes its price the winning value; every value links its page.
  const products = page.getByTestId('product');
  const prices = (await products.locator('.product-price').allInnerTexts()).map(price => Number(price.replace(/[^0-9]/g, '')));
  const cheapest = prices.indexOf(Math.min(...prices));
  await products.nth(cheapest).click();
  await expect(page.locator('[data-testid="value"][data-filter="price"]')).toHaveAttribute('data-state', 'win');
  for (const link of await page.getByTestId('value').locator('a').all()) {
    await expect(link).toHaveAttribute('href', /^https:\/\//);
  }
  for (const filter of await page.getByTestId('filter').all()) {
    await expect(filter.locator('a')).toHaveCount(1);
    await expect(filter.locator('a')).toHaveAttribute('href', /^https:\/\//);
  }

  // The winners table holds eight scored rows.
  await expect(page.getByTestId('winners-table').locator('tbody tr')).toHaveCount(8);
  await expect(page.getByText(/Price unknown/i)).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a budget leaves the expensive products out of the map', async ({ page }) => {
  await draw(page, 'noise cancelling headphones under $300');
  await expect(page.getByText(/left out over \$300/)).toBeVisible();
  const prices = await page.getByTestId('product').locator('.product-price').allInnerTexts();
  expect(prices.length).toBeGreaterThan(0);
  expect(prices.length).toBeLessThan(50);
  for (const price of prices) expect(Number(price.replace(/[^0-9]/g, ''))).toBeLessThanOrEqual(300);
  const rows = page.getByTestId('winners-table').locator('tbody tr');
  await expect(rows).toHaveCount(8);
  for (const price of await rows.locator('td:nth-child(4)').allInnerTexts()) {
    expect(Number(price.replace(/[^0-9]/g, ''))).toBeLessThanOrEqual(300);
  }
});

test('the steps are visible while the search is running', async ({ page }) => {
  await page.route('**/api/search', async route => {
    await new Promise(resolve => setTimeout(resolve, 700));
    await route.continue();
  });
  await page.goto('/');
  await page.getByLabel('What are you looking for?').fill('a quiet heater for a small bedroom');
  await page.getByRole('button', { name: 'Search and compare' }).click();
  await expect(page.getByRole('button', { name: 'Searching…' })).toBeVisible();
  await expect(page.getByTestId('search-steps')).toContainText('Searching now');
  await expect(page.getByTestId('map')).toBeVisible();
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Heaters');
});

test('an arrow changes a weight and both the products and winners move', async ({ page }) => {
  await draw(page, HEADPHONES);
  const price = page.locator('[data-testid="filter"][data-filter="price"]');
  const order = page.getByTestId('product').locator('.product-name strong');
  const before = await order.allInnerTexts();
  const weight = await price.locator('.filter-head span').innerText();
  await page.getByRole('button', { name: 'Count Price more' }).click();
  await page.getByRole('button', { name: 'Count Price more' }).click();
  expect(await price.locator('.filter-head span').innerText()).not.toBe(weight);
  expect(await order.allInnerTexts()).not.toEqual(before);
  await expect(page.getByTestId('product').first()).toHaveAttribute('data-rank', '1');
  const leader = await order.first().innerText();
  await expect(page.getByTestId('winners-table').locator('tbody tr').first().locator('td:nth-child(2) strong')).toHaveText(leader);
});

test('a category card opens a saved guide with no model call', async ({ page }) => {
  await page.goto('/?category=coffee');
  await expect(page.getByTestId('map')).toBeVisible();
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Coffee machines');
  await expect(page.getByTestId('product')).toHaveCount(50);
  await expect(page.getByText('Saved guide, no model call')).toBeVisible();
  await expect(page.getByText('A saved guide opens without a model call.')).toBeVisible();
  await expect(page).toHaveURL(/\?category=coffee/);
});

test('the map fits a phone without sideways scroll', async ({ page }, testInfo) => {
  test.skip(testInfo.project.name !== 'phone');
  await page.goto('/?category=heaters');
  await expect(page.getByTestId('map')).toBeVisible();
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  expect(overflow).toBeLessThanOrEqual(1);
});
