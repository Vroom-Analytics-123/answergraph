import { test, expect } from '@playwright/test';

test('the front page is one search and four saved guides', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  const response = await page.goto('/');
  expect(response?.status()).toBe(200);
  await expect(page).toHaveTitle('AnswerGraph');
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Search anything you want to buy.');
  await expect(page.getByTestId('category-card')).toHaveCount(4);
  await expect(page.getByTestId('gift-guide')).toHaveCount(200);
  for (const label of ['Cameras', 'Heaters', 'Headphones', 'Coffee machines']) {
    await expect(page.getByText(label, { exact: true })).toBeVisible();
  }
  await expect(page.getByText('Sample data')).toBeVisible();
  await expect(page.getByText(/Price unknown/i)).toHaveCount(0);
  await expect(page.getByText(/unverified/i)).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a saved gift guide opens with its cited products', async ({ page }) => {
  await page.goto('/');
  await page.getByTestId('gift-guide').filter({ hasText: 'Gifts for Dad' }).first().click();
  await expect(page.getByTestId('map')).toBeVisible();
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Gifts for Dad');
  await expect(page.getByTestId('product').first()).toBeVisible();
  await expect(page.getByTestId('filter').first()).toBeVisible();
  await expect(page.getByText('Saved gift guide · no model call')).toBeVisible();
});

test('an unsupported search says so instead of guessing', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('What are you looking for?').fill('a quantum flux capacitor for time travel');
  await page.getByRole('button', { name: 'Search and compare' }).click();
  await expect(page.getByText('Not covered yet')).toBeVisible();
  await expect(page.getByTestId('category-card')).toHaveCount(4);
  await expect(page.getByTestId('map')).toHaveCount(0);
});
