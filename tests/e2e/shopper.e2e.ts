import { test, expect } from '@playwright/test';

test('shopper clarifies, compares, inspects evidence and reranks without inference', async ({ page }) => {
  await page.goto('/cameras');
  await expect(page.getByText('Real manufacturer facts · curated source snapshot · no live AI calls')).toBeVisible();
  await page.getByLabel('What are you looking for?').fill('camera for travel');
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await page.getByRole('combobox', { name: 'Budget', exact: true }).selectOption('skip');
  await page.getByLabel('Main use').selectOption('hybrid');
  await page.getByLabel('What matters most?').selectOption('image_quality');
  await page.getByRole('button', { name: 'Compare cameras' }).click();
  await expect(page.getByTestId('top-pick')).toContainText('Fujifilm X-T5');
  await expect(page.getByTestId('top-pick')).toContainText('Price unverified');
  await page.getByTestId('top-pick').getByText('Inspect evidence').click();
  await expect(page.getByTestId('top-pick').getByText('557 g · battery and memory card included; lens excluded')).toBeVisible();
  await expect(page.getByTestId('top-pick').getByRole('link', { name: 'Manufacturer specifications' })).toHaveAttribute('href', 'https://www.fujifilm-x.com/en-us/products/cameras/x-t5/specifications');
  await expect(page.getByTestId('top-pick')).toContainText('1.14× crop');
  await expect(page.getByTestId('top-pick')).toContainText('Excluded from scoring');
  await page.getByLabel('Change priority').selectOption('video_quality');
  await expect(page.getByTestId('top-pick')).toContainText('Sony a6700');
  await expect(page.getByTestId('top-pick')).toContainText('$1,499.99');
  await page.getByLabel('Change priority').selectOption('low_light');
  await expect(page.getByTestId('top-pick')).toContainText('INCOMPLETE DATA');
  await expect(page.getByTestId('top-pick')).toContainText('45% coverage');
  await expect(page.getByText('Ranked locally · 0 model calls · $0 spend')).toBeVisible();
});

test('shopper sees unsupported and no-match states rather than fabricated recommendations', async ({ page }) => {
  await page.goto('/cameras');
  await page.getByLabel('What are you looking for?').fill('best blender');
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await expect(page.getByRole('status')).toContainText('Cameras only');
  await page.getByLabel('What are you looking for?').fill('camera under $500 for video, lightweight');
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await expect(page.getByRole('heading', { name: 'No cameras fit this budget' })).toBeVisible();
  await expect(page.getByText('over budget', { exact: true })).toHaveCount(1);
  await expect(page.getByText('price unknown', { exact: true })).toHaveCount(2);
  await page.route('**/api/demo/compare', route => route.fulfill({ status: 503, body: '{}' }));
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await expect(page.getByRole('alert')).toContainText('Please try again');
  await expect(page.getByRole('button', { name: 'Find my camera' })).toBeEnabled();
  await page.unroute('**/api/demo/compare');
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(page.getByRole('heading', { name: 'No cameras fit this budget' })).toBeVisible();
});
