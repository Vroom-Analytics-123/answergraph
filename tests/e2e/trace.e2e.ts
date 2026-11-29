import { test, expect } from '@playwright/test';

// Story 1.3: the operator trace. In fake mode the server requires a deliberate operator sign-in;
// every request here is traced into a per-run scratch database and makes zero provider calls.

test('/trace shows rows, totals against $10 and $7, a test-mode banner, and exports JSONL', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error' && !message.text().startsWith('Failed to load resource')) errors.push(message.text()); });

  await page.goto('/trace');
  await expect(page.getByRole('heading', { name: 'Trace' })).toBeVisible();
  await expect(page.getByRole('alert')).toContainText('Operator sign-in required');
  await expect(page.getByRole('table')).toHaveCount(0);

  await page.getByLabel('Operator token').fill('e2e-fixture-operator-token');
  await page.getByRole('button', { name: 'Sign in' }).click();

  await expect(page.getByText('Test mode')).toBeVisible();
  await expect(page.getByText('Test mode')).toContainText('no real Ember calls');
  await expect(page.getByRole('table')).toBeVisible();
  const rows = page.getByRole('row');
  await expect(rows).toHaveCount(2, { timeout: 5_000 }); // header + at least one call
  await expect(page.getByText('Ember spend')).toContainText('$0.000000 of $10');
  await expect(page.getByText('Guide budget')).toContainText('of $7');
  await expect(page.getByRole('columnheader', { name: 'Purpose' })).toBeVisible();
  await expect(page.getByRole('columnheader', { name: 'Cost' })).toBeVisible();

  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Export JSONL' }).click();
  const file = await download;
  expect(file.suggestedFilename()).toBe('answergraph-trace.jsonl');
  expect(await page.getByRole('status')).toContainText('Export ready');
  expect(errors).toEqual([]);
});

test('an unauthenticated browser cannot read trace rows or export them', async ({ page, request }) => {
  await page.goto('/trace');
  await expect(page.getByRole('alert')).toContainText('Operator sign-in required');
  await expect(page.getByRole('table')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Export JSONL' })).toHaveCount(0);
  expect((await request.get('/api/trace')).status()).toBe(401);
  expect((await request.post('/api/trace/export.jsonl')).status()).toBe(401);

  await page.getByLabel('Operator token').fill('wrong-token');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toContainText('Operator sign-in required');
  await expect(page.getByRole('table')).toHaveCount(0);
});