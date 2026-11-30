import { test, expect } from '@playwright/test';

import { signIn } from './operator.ts';

const CORDLESS = 'cordless vacuum for pet hair under $300';
const EMPTY = 'cordless vacuum with no usable snippets';
const ROBOT = 'robot vacuum under $400 for pet hair';

async function plan(page: import('@playwright/test').Page, query: string) {
  await page.getByLabel('What product are you exploring?').fill(query);
  await page.getByRole('button', { name: 'Plan exploration' }).click();
  await page.getByRole('region', { name: 'Exploration plan' }).waitFor();
}

const local = (page: import('@playwright/test').Page) => page.getByRole('region', { name: 'Local leads' });

async function locate(page: import('@playwright/test').Page, country: string, city = '', postcode = '') {
  const region = local(page);
  await region.getByLabel('Country').fill(country);
  await region.getByLabel('City').fill(city);
  await region.getByLabel('Postcode').fill(postcode);
  await region.getByRole('checkbox', { name: /I agree to send this coarse location/ }).check();
}

test('the local action appears only with a plan, stays off until consent, and resets when the location changes', async ({ page, browser }) => {
  await signIn(page);
  await expect(local(page)).toHaveCount(0);

  await plan(page, CORDLESS);
  const region = local(page);
  await expect(region).toBeVisible();
  await expect(region).toContainText('Searches again if you repeat it');
  await expect(region).toContainText('AnswerGraph does not store it');
  await expect(region).toContainText('Exa');
  const button = region.getByRole('button', { name: 'Search local offers' });
  await expect(button).toBeDisabled();

  await region.getByLabel('Country').fill('US');
  await region.getByLabel('City').fill('Oakland');
  await region.getByLabel('Postcode').fill('94612');
  await expect(button).toBeDisabled();
  await region.getByRole('checkbox', { name: /I agree to send this coarse location/ }).check();
  await expect(button).toBeEnabled();

  // Editing the location withdraws consent; nothing is searched with a stale agreement.
  await region.getByLabel('City').fill('Berkeley');
  await expect(button).toBeDisabled();
  await expect(region.getByRole('checkbox')).not.toBeChecked();

  // A client without the operator session is refused before any search runs.
  const anonymous = await browser.newContext();
  const refused = await anonymous.request.post('/api/explore/explore-any/local-offers', {
    data: { city: 'Oakland', country: 'US', consent: true },
  });
  expect(refused.status()).toBe(401);
  await anonymous.close();
});

test('a consented search shows unverified priced and unpriced retailer leads', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  await locate(page, 'US', 'Oakland', '94612');
  await local(page).getByRole('button', { name: 'Search local offers' }).click();

  const region = local(page);
  await expect(region).toContainText('Searched near Oakland 94612, US');
  const leads = region.getByTestId('local-lead');
  await expect(leads).toHaveCount(5);
  await expect(leads.nth(0)).toContainText('USD 279.99');
  await expect(leads.nth(1)).toContainText('USD 329.00');
  await expect(leads.nth(2)).toContainText('Price not stated');
  await expect(leads.nth(3)).toContainText('Price not stated');
  await expect(leads.nth(4)).toContainText('CAD 279.00');
  for (const lead of await leads.all()) {
    await expect(lead).toContainText('unverified');
    await expect(lead).toContainText('synthetic');
    await expect(lead).toContainText('observed');
    await expect(lead.locator('a')).toHaveAttribute('href', /^https:\/\//);
  }
  // The page never adds its own availability claim; only the source excerpt may mention stock.
  await expect(region.getByText('In stock', { exact: true })).toHaveCount(0);
  await expect(region.getByText('Available now', { exact: true })).toHaveCount(0);
});

test('postcode help follows the country and a mismatched postcode is refused', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  const region = local(page);

  await region.getByLabel('Country').fill('US');
  await expect(region).toContainText('ZIP, for example 94612');
  await region.getByLabel('Country').fill('CA');
  await expect(region).toContainText('K1A 0B1');
  await region.getByLabel('Country').fill('GB');
  await expect(region).toContainText('SW1A 1AA');
  await region.getByLabel('Country').fill('DE');
  await expect(region).toContainText('city only');

  // A US ZIP is not a Canadian postcode: the server refuses it and the page says why.
  await locate(page, 'CA', '', '94612');
  await region.getByRole('button', { name: 'Search local offers' }).click();
  await expect(region.getByRole('alert')).toContainText('not a valid CA postcode');
  await expect(region.getByTestId('local-lead')).toHaveCount(0);
});

test('a search that finds nothing says so instead of showing success', async ({ page }) => {
  await signIn(page);
  await plan(page, EMPTY);
  await locate(page, 'US', 'Oakland');
  await local(page).getByRole('button', { name: 'Search local offers' }).click();

  const region = local(page);
  await expect(region).toContainText('No local leads');
  await expect(region.getByTestId('local-lead')).toHaveCount(0);
});

test('a rate-limited local search reports the failure and keeps no leads', async ({ page }) => {
  await signIn(page);
  await plan(page, ROBOT);
  await locate(page, 'US', 'Oakland');
  await local(page).getByRole('button', { name: 'Search local offers' }).click();

  const region = local(page);
  await expect(region.getByRole('alert')).toContainText('rate limited');
  await expect(region.getByTestId('local-lead')).toHaveCount(0);
});

test('the location stays out of the URL and storage, and a reload drops the local leads', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  await locate(page, 'US', 'Oakland', '94612');
  await local(page).getByRole('button', { name: 'Search local offers' }).click();
  await expect(local(page).getByTestId('local-lead')).toHaveCount(5);

  expect(page.url()).not.toContain('Oakland');
  expect(page.url()).not.toContain('94612');
  const stored = await page.evaluate(() => JSON.stringify({ ...localStorage }));
  expect(stored).not.toContain('Oakland');
  expect(stored).not.toContain('94612');

  // Repeating the action searches again rather than replaying a cache.
  let searches = 0;
  page.on('request', request => {
    if (request.method() === 'POST' && request.url().endsWith('/local-offers')) searches++;
  });
  await local(page).getByRole('button', { name: 'Search local offers' }).click();
  await expect(local(page).getByTestId('local-lead')).toHaveCount(5);
  expect(searches).toBe(1);

  // A reload loses the transient leads and must not reissue the search.
  await page.reload();
  await expect(page.getByRole('region', { name: 'Exploration plan' })).toBeVisible();
  await expect(page.getByTestId('local-lead')).toHaveCount(0);
  expect(searches).toBe(1);
});

test('the local action works on a phone and is absent on a read-only host', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  await plan(page, CORDLESS);
  await locate(page, 'US', 'Oakland', '94612');
  await local(page).getByRole('button', { name: 'Search local offers' }).click();
  await expect(local(page).getByTestId('local-lead')).toHaveCount(5);
  const layout = await page.evaluate(() => ({ document: document.documentElement.scrollWidth, viewport: window.innerWidth }));
  expect(layout.document).toBeLessThanOrEqual(layout.viewport);

  await page.route('**/api/research/status', route => route.fulfill({
    json: { authorized: false, mode: 'synthetic', writes_available: false, model: 'muse-ember-1.0', mcp_path: '/mcp' },
  }));
  await page.goto('/explore');
  await expect(page.getByText(/unavailable on this host/).first()).toBeVisible();
  await expect(page.getByRole('region', { name: 'Local leads' })).toHaveCount(0);
});

test('a local response for an old plan cannot attach to a new one', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  await locate(page, 'US', 'Oakland');

  // Hold the local response so a different plan can be created while it is pending.
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/local-offers', async route => { await gate; await route.continue(); });
  const pending = page.waitForRequest(request => request.url().endsWith('/local-offers'));
  await local(page).getByRole('button', { name: 'Search local offers' }).click();
  await pending;

  await page.getByLabel('What product are you exploring?').fill(ROBOT);
  await page.getByRole('button', { name: 'Plan exploration' }).click();
  await expect(page.getByRole('region', { name: 'Exploration plan' })).toContainText('Robot vacuum');

  const answered = page.waitForResponse(response => response.url().endsWith('/local-offers'));
  release();
  await answered;
  await page.waitForTimeout(400);

  // The obsolete response must not attach cordless leads to the robot plan, and it must not leave
  // the new plan's action stuck busy.
  await expect(page.getByTestId('local-lead')).toHaveCount(0);
  await local(page).getByRole('checkbox').check();
  await expect(local(page).getByRole('button', { name: 'Search local offers' })).toBeEnabled();
});
