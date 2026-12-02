import { test, expect } from '@playwright/test';

test('a search with no saved guide builds a new one from saved products', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await page.goto('/');
  await page.getByLabel('What are you looking for?').fill('gifts for dad');
  await page.getByRole('button', { name: 'Search and compare' }).click();
  await expect(page.getByTestId('map')).toBeVisible();
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Gifts for Dad');
  await expect(page.getByText('New guide · built from product pages')).toBeVisible();
  await expect(page.getByTestId('filter').first()).toBeVisible();
  await expect(page.getByTestId('product').first()).toBeVisible();
  await expect(page.getByTestId('value').locator('a').first()).toHaveAttribute('href', /^https:\/\//);
  expect(errors).toEqual([]);
});

test('a product search with no occasion still matches saved products', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('What are you looking for?').fill('robot vacuum');
  await page.getByRole('button', { name: 'Search and compare' }).click();
  await expect(page.getByTestId('map')).toBeVisible();
  await expect(page.getByTestId('product').first()).toBeVisible();
});
