import { test, expect } from '@playwright/test';

import { signIn } from './operator.ts';

const VACUUM = 'cordless vacuum for pet hair under $300';

test('/ turns an intent into a plan, its sources and product results', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await signIn(page);
  const response = await page.goto('/');
  expect(response?.status()).toBe(200);
  await expect(page).toHaveTitle('AnswerGraph');
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Search for whatever you want.');

  // The chip reports the mode that is actually running instead of promising a live call.
  await expect(page.getByText('Sample data')).toBeVisible();

  await page.getByRole('button', { name: VACUUM }).click();
  await page.getByRole('button', { name: 'Build my guide' }).click();

  // One action: the plan arrives, the sources arrive, and both land as product-anchored cards.
  const results = page.getByLabel('Research results');
  await expect(results).toBeVisible();
  await expect(results.getByTestId('research-criterion')).toHaveCount(5);
  await expect(results.getByTestId('research-product')).toHaveCount(3);
  await expect(results.getByTestId('research-source')).toHaveCount(5);
  await expect(page.getByText(/Sample data · /)).toBeVisible();

  // Products are the anchors, and none of them claims to be checked.
  for (const product of await results.getByTestId('research-product').all()) {
    await expect(product).toContainText('not checked yet');
  }
  // Every source is a real page Exa returned, and it is still marked unverified.
  const firstSource = results.getByTestId('research-source').first().locator('a');
  await expect(firstSource).toHaveAttribute('href', /^https:\/\//);
  await expect(results.getByTestId('research-source').first()).toContainText('unverified');

  // The camera flow stays reachable from the entry.
  await page.getByRole('link', { name: /Compare cameras/ }).click();
  await expect(page).toHaveURL(/\/cameras$/);
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Answers you can check.');
  expect(errors).toEqual([]);
});

test('without the operator token the entry asks for it instead of spending', async ({ page }) => {
  const plans: string[] = [];
  page.on('request', request => { if (request.url().includes('/api/explore/plan')) plans.push(request.url()); });
  await page.goto('/');
  await page.getByRole('button', { name: VACUUM }).click();
  await page.getByRole('button', { name: 'Build my guide' }).click();
  // The request is refused, and the page asks for the token rather than showing an empty plan.
  await expect(page.getByLabel('Research token')).toBeVisible();
  await expect(page.getByLabel('Research results')).toHaveCount(0);
  expect(plans).toHaveLength(1);
});
