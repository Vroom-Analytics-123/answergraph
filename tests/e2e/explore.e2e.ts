import { test, expect } from '@playwright/test';

const TOKEN = 'e2e-fixture-operator-token';
const CORDLESS = 'cordless vacuum for pet hair under $300';
const DYSON = 'dyson v15 detect vs shark stratos cordless vacuum';
const ROBOT = 'robot vacuum under $400 for pet hair';

// The server keeps at most 16 live operator sessions, so the suite signs in once per worker and
// reuses that cookie instead of spending a session on every case.
let session: import('@playwright/test').Cookie | undefined;

test.beforeAll(async ({ browser }) => {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto('/explore');
  await page.getByLabel('Research operator token').fill(TOKEN);
  await page.getByRole('button', { name: 'Enable research' }).click();
  await expect(page.getByText('Research enabled · synthetic test mode')).toBeVisible();
  session = (await context.storageState()).cookies.find(cookie => cookie.name === 'answergraph_operator');
  await context.close();
  expect(session).toBeDefined();
});

async function signIn(page: import('@playwright/test').Page) {
  await page.context().addCookies([session!]);
  await page.goto('/explore');
  await expect(page.getByText('Research enabled · synthetic test mode')).toBeVisible();
}

async function plan(page: import('@playwright/test').Page, query: string) {
  await page.getByLabel('What product are you exploring?').fill(query);
  await page.getByRole('button', { name: 'Plan exploration' }).click();
}

async function research(page: import('@playwright/test').Page) {
  await page.getByRole('button', { name: 'Research these leads' }).click();
}

test('a query becomes a typed, unverified plan before any search runs', async ({ page }) => {
  await signIn(page);
  const searches: string[] = [];
  page.on('request', request => {
    if (request.url().includes('/research')) searches.push(request.url());
  });

  await plan(page, CORDLESS);
  const region = page.getByRole('region', { name: 'Exploration plan' });
  await expect(region).toBeVisible();
  await expect(region).toContainText('Cordless vacuum');
  await expect(region).toContainText('Synthetic plan');

  // Criteria say who stated them and carry their typed value.
  await expect(region.locator('[data-origin="query"]')).toHaveCount(2);
  await expect(region.locator('[data-origin="suggested"]')).toHaveCount(3);
  await expect(region).toContainText('You said');
  await expect(region).toContainText('Suggested');
  await expect(region).toContainText('$300');
  await expect(region).toContainText('30 min');
  await expect(region).toContainText('4 kg');

  // Candidates are named but never carry a price, stock level or verified claim.
  const candidates = region.getByTestId('plan-candidate');
  await expect(candidates).toHaveCount(3);
  for (const candidate of await candidates.all()) {
    await expect(candidate).toContainText('unverified');
    await expect(candidate).not.toContainText('$');
    await expect(candidate).not.toContainText('in stock');
  }
  await expect(region).toContainText('No candidate');

  // Planning alone makes no search request; research is a separate, explicit action.
  expect(searches).toHaveLength(0);
  await expect(page.getByRole('region', { name: 'Research leads' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Research these leads' })).toBeEnabled();
  await expect(page).toHaveURL(/\/explore\/explore-/);
});

test('research retrieves unverified leads and replays them without new searches', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  await research(page);

  const region = page.getByRole('region', { name: 'Research leads' });
  await expect(region).toContainText('Research complete');
  await expect(region.getByTestId('lead')).toHaveCount(5);
  await expect(region.locator('[data-kind="category_metadata"]')).toHaveCount(2);
  await expect(region.locator('[data-kind="product_evidence"]')).toHaveCount(3);
  await expect(region.getByTestId('research-query')).toHaveCount(2);

  // The graph and the readable list are two views of the same leads.
  const graph = page.getByLabel('Lead graph');
  const list = page.getByLabel('Leads as a list');
  if (!(await list.isVisible())) await page.getByText('Read the leads as a list').click();
  for (const lead of await region.getByTestId('lead').all()) {
    await expect(lead).toContainText('unverified lead');
    await expect(lead).toContainText('synthetic');
    await expect(lead.locator('a')).toHaveAttribute('href', /^https:\/\//);
    await expect(lead).not.toContainText('verified fact');
    const title = (await lead.getByTestId('lead-title').innerText()).trim();
    await expect(graph.getByText(title, { exact: true })).toHaveCount(1);
    await expect(list.getByText(title, { exact: true })).toHaveCount(1);
  }

  // A reload replays the saved research: same leads, no second search.
  const searches: string[] = [];
  page.on('request', request => {
    if (request.url().includes('/research') && request.method() === 'POST') searches.push(request.url());
  });
  await page.reload();
  const replayed = page.getByRole('region', { name: 'Research leads' });
  await expect(replayed).toContainText('Research complete');
  await expect(replayed).toContainText('Replayed');
  await expect(replayed).toContainText('0 searches');
  await expect(replayed.getByTestId('lead')).toHaveCount(5);
  expect(searches).toHaveLength(0);
});

test('a partial research keeps the successful leads and names the failed query', async ({ page }) => {
  await signIn(page);
  await plan(page, DYSON);
  await research(page);

  const region = page.getByRole('region', { name: 'Research leads' });
  await expect(region).toContainText('Research partial');
  await expect(region).not.toContainText('Research complete');
  // The failed query is named in the per-query table, not collapsed into success.
  const failed = region.getByTestId('research-query').filter({ hasText: 'rate limited' });
  await expect(failed).toHaveCount(1);
  await expect(failed).toContainText('product');
  // The category search succeeded, so its leads stay visible next to the failure.
  await expect(region.locator('[data-kind="category_metadata"]')).not.toHaveCount(0);
  await expect(region.locator('[data-kind="product_evidence"]')).toHaveCount(0);
});

test('a failed acquisition says nothing was saved and allows a later retry', async ({ page }) => {
  await signIn(page);
  await plan(page, ROBOT);
  await research(page);

  const region = page.getByRole('region', { name: 'Research leads' });
  await expect(region).toContainText('Both searches failed');
  await expect(region).toContainText('Nothing was saved');
  await expect(region.getByTestId('lead')).toHaveCount(0);

  // No research event was persisted, so a reload shows the plan with the action still available.
  await page.reload();
  await expect(page.getByRole('region', { name: 'Exploration plan' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Research leads' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Research these leads' })).toBeEnabled();
});

test('an unrecorded query is refused instead of invented', async ({ page }) => {
  await signIn(page);
  await plan(page, 'espresso machine under $500');

  const alert = page.getByRole('alert');
  await expect(alert).toContainText('no recorded fixture');
  await expect(page.getByRole('region', { name: 'Exploration plan' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Research these leads' })).toHaveCount(0);
});

test('planning and research require the operator token', async ({ page }) => {
  await page.goto('/explore');
  await expect(page.getByRole('button', { name: 'Plan exploration' })).toBeDisabled();
  await expect(page.getByText('Research requires an operator token')).toBeVisible();

  const status = await page.evaluate(async () =>
    (await fetch('/api/explore/plan', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ query: 'cordless vacuum' }) })).status,
  );
  expect(status).toBe(401);
});

test('the phone view keeps leads readable without sideways overflow', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  await plan(page, CORDLESS);
  await research(page);

  const list = page.getByLabel('Leads as a list');
  await expect(list).toBeVisible();
  await expect(list.getByRole('listitem').first()).toBeVisible();
  const layout = await page.evaluate(() => ({ document: document.documentElement.scrollWidth, viewport: window.innerWidth }));
  expect(layout.document).toBeLessThanOrEqual(layout.viewport);
});

test('a saved exploration opens after sign-in without planning or searching again', async ({ page, browser }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  await research(page);
  const saved = page.url();

  // A fresh context has no operator cookie, so the saved read is refused until sign-in.
  const fresh = await browser.newContext();
  const reader = await fresh.newPage();
  const posts: string[] = [];
  reader.on('request', request => {
    if (request.method() === 'POST' && request.url().includes('/api/explore')) posts.push(request.url());
  });
  await reader.goto(saved);
  await expect(reader.getByText('Sign in to read this saved exploration')).toBeVisible();
  await expect(reader.getByRole('region', { name: 'Exploration plan' })).toHaveCount(0);

  await reader.getByLabel('Research operator token').fill(TOKEN);
  await reader.getByRole('button', { name: 'Enable research' }).click();

  await expect(reader.getByRole('region', { name: 'Exploration plan' })).toContainText('Cordless vacuum');
  await expect(reader.getByRole('region', { name: 'Research leads' })).toContainText('Research complete');
  await expect(reader.getByRole('region', { name: 'Research leads' })).toContainText('Replayed');
  // The saved plan and leads come from GET; nothing is re-planned or re-searched.
  expect(posts).toEqual([]);
  await fresh.close();
});

test('a read-only host offers no planning action and says so accurately', async ({ page }) => {
  await page.route('**/api/research/status', route => route.fulfill({
    json: { authorized: false, mode: 'synthetic', writes_available: false, model: 'muse-ember-1.0', mcp_path: '/mcp' },
  }));
  await page.goto('/explore');
  // Without a token the server authorizes nothing, so exploration is unavailable, not read-only.
  await expect(page.getByText(/Read-only snapshot/)).toContainText('unavailable on this host');
  await expect(page.getByRole('button', { name: 'Plan exploration' })).toHaveCount(0);
  await expect(page.getByLabel('What product are you exploring?')).toHaveCount(0);
  await expect(page.getByText(/Reading a saved exploration is public/)).toHaveCount(0);
  await expect(page.getByText(/Open one with the operator token/)).toHaveCount(0);
  await expect(page.getByRole('link', { name: 'Browse saved camera guides' })).toHaveAttribute('href', '/');

  // A saved id on a host with no token is unavailable; it must not ask for a sign-in that cannot work.
  await page.goto('/explore/explore-any');
  await expect(page.getByRole('alert')).toContainText('unavailable on this host');
  await expect(page.getByText(/Sign in to read/)).toHaveCount(0);
  await expect(page.getByLabel('Research operator token')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Plan exploration' })).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Exploration plan' })).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Research leads' })).toHaveCount(0);
});

test('the plan shows the recorded Ember call instead of implying it was free', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  const activity = page.getByText(/muse-ember-1\.0 · planning/);
  await expect(activity).toBeVisible();
  await expect(activity).toContainText('synthetic');
  await expect(activity).toContainText('scripted');
  await expect(activity).toContainText(/simulated \$|cost unconfirmed/);
});

test('a fractional budget keeps its cents instead of rounding', async ({ page }) => {
  const planBody = {
    exploration_id: 'explore-cents', version: 1, status: 'planned', synthetic: true,
    query: 'cordless vacuum', created_at: '2026-11-30T00:00:00Z',
    plan: {
      category: { id: 'cordless_vacuum', label: 'Cordless vacuum' },
      products: [{ title: 'Test model', kind: 'named_model', aliases: [], reason: 'A candidate to research.', verified: false }],
      criteria: [{
        id: 'budget', label: 'Budget', kind: 'price_max', origin: 'query', why: 'The shopper stated a ceiling.',
        value: { text: null, number: null, unit: null, currency: 'USD', amount_cents: 30049 },
      }],
      search_queries: ['cordless vacuum review'], assumptions: [], unknowns: ['Nothing is verified yet.'],
    },
    local_offers: { status: 'not_requested', offers: [], note: 'Location is sent only when you explicitly search local offers.' },
    limits: { max_model_requests: 1, max_network_attempts: 2, max_products: 8, max_criteria: 12, max_search_queries: 5, max_sources: 5 },
    ember: { model: 'muse-ember-1.0', purpose: 'planning', mode: 'synthetic', trace_id: 'trc-cents', cost_usd: '0.000123', network_attempts: 1, retried: false, replayed: false, ok: true },
  };
  await page.route('**/api/explore/plan', route => route.fulfill({ json: planBody }));
  await signIn(page);
  await plan(page, 'cordless vacuum');
  const region = page.getByRole('region', { name: 'Exploration plan' });
  await expect(region).toContainText('$300.49');
  await expect(region).not.toContainText('$300.00');
  await expect(page.getByText(/muse-ember-1\.0 · planning/)).toContainText('simulated $0.000123');
});
