import { test, expect } from '@playwright/test';
import { readFile } from 'node:fs/promises';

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
  const signInRequest = page.waitForRequest(request => request.url().endsWith('/api/operator/sign-in'));
  await page.getByRole('button', { name: 'Sign in' }).click();
  const credentialRequest = await signInRequest;
  expect(credentialRequest.url()).not.toContain('token=');
  expect(credentialRequest.postDataJSON()).toEqual({ token: 'e2e-fixture-operator-token' });

  await expect(page.getByText('Test mode')).toBeVisible();
  await expect(page.getByText('Test mode')).toContainText('no real Ember calls');
  await expect(page.getByRole('table')).toBeVisible();
  const rows = page.getByRole('row');
  await expect(rows).toHaveCount(2, { timeout: 5_000 }); // header + at least one call
  await expect(page.getByRole('heading', { name: 'Ember spend' }).locator('..')).toContainText('$0.00 of $10');
  await expect(page.getByRole('heading', { name: 'Guide budget' }).locator('..')).toContainText('$0.00 of $7');
  const view = await (await page.request.get('/api/trace')).json();
  expect(view.totals.total_spend).toBe('0.000020');
  await expect(page.getByRole('columnheader', { name: 'Purpose' })).toBeVisible();
  await expect(page.getByRole('columnheader', { name: 'Cost' })).toBeVisible();

  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Export JSONL' }).click();
  const file = await download;
  expect(file.suggestedFilename()).toBe('answergraph-trace.jsonl');
  await expect(page.getByRole('status').filter({ hasText: 'Export ready' })).toBeVisible();
  const exported = JSON.parse((await readFile((await file.path())!, 'utf8')).trim());
  expect(exported.trace_id).toBe(view.calls[0].trace_id);
  expect(exported.input_tokens).toBe(100);
  expect(exported.output_tokens).toBe(20);
  expect(JSON.stringify(exported)).not.toContain('fixture-not-a-real-api-key');
  expect(JSON.stringify(exported)).not.toContain('SYNTHETIC offline browser test');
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
