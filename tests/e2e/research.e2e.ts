import { test, expect } from '@playwright/test';

test('source research creates a durable guide, exposes Ember and evaluates a correction', async ({ page }) => {
  await page.goto('/cameras');
  await page.getByLabel('Research operator token').fill('e2e-fixture-operator-token');
  await page.getByRole('button', { name: 'Enable research' }).click();
  await expect(page.getByText('Research enabled · synthetic test mode')).toBeVisible();
  await page.getByLabel('What are you looking for?').fill('camera for photos, image quality');
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await page.getByRole('combobox', { name: 'Budget', exact: true }).selectOption('skip');
  await page.getByRole('button', { name: 'Compare cameras' }).click();
  await page.getByRole('button', { name: 'Build sourced guide' }).click();
  await expect(page).toHaveURL(/\/g\/[a-z0-9-]+$/);
  await expect(page.getByLabel('Ember activity')).toContainText('muse-ember-1.0');
  await expect(page.getByLabel('Ember activity')).toContainText('extraction');
  await expect(page.getByLabel('Ember activity')).toContainText('synthetic');
  await expect(page.getByLabel('Ember activity')).toContainText('simulated $');
  await expect(page.getByLabel('Ember activity')).toContainText('scripted attempts');
  await expect(page.getByTestId('top-pick')).toContainText('Fujifilm X-T5');
  await page.getByTestId('top-pick').getByText('Inspect evidence').click();
  await expect(page.getByTestId('top-pick')).toContainText('Synthetic test excerpts · not retrieved from these links');
  await page.reload();
  await expect(page.getByText('Saved guide · version 1', { exact: true })).toBeVisible();
  await page.getByLabel('Change priority').selectOption('video_quality');
  await expect(page.getByTestId('top-pick')).toContainText('Sony a6700');
  await page.getByRole('button', { name: 'Evaluate correction' }).click();
  await expect(page.getByLabel('Correction decision')).toContainText('unsupported');
  await expect(page.getByLabel('Correction decision')).toContainText('evaluation');
  await expect(page.getByText('Saved guide · version 1', { exact: true })).toBeVisible();
  await page.getByLabel('Search saved guides').fill('camera');
  await page.getByRole('button', { name: 'Search guides', exact: true }).click();
  await expect(page.getByLabel('Saved guide search results').getByRole('link')).not.toHaveCount(0);
  // A real saved guide id is 76 characters; it must wrap instead of widening a phone viewport.
  const shortId = new URL(page.url()).pathname.split('/').pop()!;
  const saved = await page.evaluate(async id => (await fetch(`/api/get_guide/${id}`)).json(), shortId);
  const longId = 'camera-live-cf533039171fbfc20192c9b854b765eed04188a34ee6bbb1306a14d4e4af6e48';
  await page.setViewportSize({ width: 390, height: 844 });
  await page.route(`**/api/get_guide/${longId}`, route => route.fulfill({ json: { ...saved, guide_id: longId } }));
  await page.goto(`/g/${longId}`);
  await expect(page.locator('.demo-notice')).toContainText(longId);
  const layout = await page.evaluate(() => ({
    documentWidth: document.documentElement.scrollWidth,
    viewportWidth: window.innerWidth,
    noticeWidth: document.querySelector('.demo-notice')?.scrollWidth ?? 0,
    noticeBoxWidth: document.querySelector('.demo-notice')?.clientWidth ?? 0,
  }));
  expect(layout.documentWidth).toBeLessThanOrEqual(layout.viewportWidth);
  expect(layout.noticeWidth).toBeLessThanOrEqual(layout.noticeBoxWidth);
});
