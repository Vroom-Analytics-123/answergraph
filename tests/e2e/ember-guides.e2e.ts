import { test, expect } from '@playwright/test';

test('guides built by Ember open without a new model call', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await page.goto('/');

  const cards = page.getByTestId('ember-guide');
  await expect(cards.first()).toBeVisible();
  expect(await cards.count()).toBeGreaterThanOrEqual(40);
  await expect(page.getByTestId('ember-blurb')).toContainText('Ember built');
  await expect(page.getByRole('heading', { name: 'Every guide here was built by Ember.' })).toBeVisible();
  await expect(page.getByText('How cheap Ember was', { exact: true })).toBeVisible();

  const before = await (await page.request.get('/api/status')).json();
  const first = cards.first();
  const label = await first.locator('.gift-label').innerText();
  await first.click();
  await expect(page.getByTestId('map')).toBeVisible();
  await expect(page.getByRole('heading', { level: 1 })).toContainText(label);
  await expect(page.getByText('Built with Ember · no model call to reopen')).toBeVisible();

  const names = await page.getByTestId('product').locator('.product-name strong').allInnerTexts();
  expect(names.length).toBeGreaterThanOrEqual(3);
  for (const name of names) {
    expect(name.trim().split(/\s+/).length).toBeGreaterThan(1);
  }
  const prices = await page.getByTestId('product').locator('.product-price').allInnerTexts();
  for (const price of prices) expect(price).toMatch(/^\$/);
  for (const link of await page.getByTestId('value').locator('a').all()) {
    await expect(link).toHaveAttribute('href', /^https:\/\/www\.amazon\.com\/dp\//);
  }

  const after = await (await page.request.get('/api/status')).json();
  expect(after.searches).toBe(before.searches);
  expect(errors).toEqual([]);
});
