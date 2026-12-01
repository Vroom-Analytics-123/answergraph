import { test, expect } from '@playwright/test';

import { signIn } from './operator.ts';

const VACUUM = 'cordless vacuum for pet hair under $300';

test('/ turns an intent into a plan, its sources and a mind map', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await signIn(page);
  const response = await page.goto('/');
  expect(response?.status()).toBe(200);
  await expect(page).toHaveTitle('AnswerGraph');
  await expect(page.getByRole('heading', { level: 1 })).toContainText('What are you deciding?');

  // The chip reports the mode that is actually running instead of promising a live call.
  await expect(page.getByText('SYNTHETIC PREVIEW')).toBeVisible();

  await page.getByRole('button', { name: VACUUM }).click();
  await page.getByRole('button', { name: 'Explore this' }).click();

  // One action: the plan arrives, the sources arrive, and both are drawn as one map.
  const map = page.getByLabel('Evidence map');
  await expect(map).toBeVisible();
  await expect(map).toContainText(VACUUM);
  await expect(map.locator('.dm-chip')).toHaveCount(5);
  await expect(map.locator('.dm-node--product')).toHaveCount(3);
  await expect(map.locator('.dm-node--source')).toHaveCount(5);
  await expect(page.getByText(/Synthetic plan from a recorded fixture/)).toBeVisible();

  // Every source is a real page Exa returned, and it is still marked unverified.
  const firstSource = map.locator('.dm-node--source a').first();
  await expect(firstSource).toHaveAttribute('href', /^https:\/\//);
  await expect(map.locator('.dm-node--source').first()).toContainText('unverified');

  // The camera flow stays reachable from the entry.
  await page.getByRole('link', { name: /Compare cameras/ }).click();
  await expect(page).toHaveURL(/\/cameras$/);
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Expert knowledge.');
  expect(errors).toEqual([]);
});

test('without the operator token the entry asks for it instead of spending', async ({ page }) => {
  const plans: string[] = [];
  page.on('request', request => { if (request.url().includes('/api/explore/plan')) plans.push(request.url()); });
  await page.goto('/');
  await page.getByRole('button', { name: VACUUM }).click();
  await page.getByRole('button', { name: 'Explore this' }).click();
  // The request is refused, and the page asks for the token rather than showing an empty plan.
  await expect(page.getByLabel('Research token')).toBeVisible();
  await expect(page.getByLabel('Evidence map')).toHaveCount(0);
  expect(plans).toHaveLength(1);
});
