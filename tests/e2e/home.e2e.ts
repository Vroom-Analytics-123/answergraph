import { test, expect } from '@playwright/test';

test('/ responds 200 with the product title and no console errors', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  const response = await page.goto('/');
  expect(response?.status()).toBe(200);
  await expect(page).toHaveTitle('AnswerGraph');
  await expect(page.getByRole('link', { name: 'AnswerGraph home' })).toBeVisible();
  await page.waitForLoadState('networkidle');
  expect(errors).toEqual([]);

  // The exploration entry is visible from the home page and leaves the camera flow intact.
  await page.getByRole('link', { name: 'Explore a product' }).click();
  await expect(page).toHaveURL(/\/explore$/);
  await expect(page.getByRole('heading', { name: 'Start with a product, not a guess.' })).toBeVisible();
});
