import { test, expect } from '@playwright/test';
import { signIn } from './operator.ts';

const CORDLESS = 'cordless vacuum for pet hair under $300';
const DYSON = 'dyson v15 detect vs shark stratos cordless vacuum';
const NO_LEADS = 'cordless vacuum with no search leads';
const NO_USABLE = 'cordless vacuum with no usable snippets';

async function plan(page: import('@playwright/test').Page, query: string) {
  await page.getByLabel('What product are you exploring?').fill(query);
  await page.getByRole('button', { name: 'Plan exploration' }).click();
  await page.getByRole('region', { name: 'Exploration plan' }).waitFor();
}

const leads = (page: import('@playwright/test').Page) => page.getByRole('region', { name: 'Plan leads' });

test('a plan shows its own unverified leads with the query that found them', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);

  const region = leads(page);
  await expect(region).toBeVisible();
  await expect(region.getByTestId('plan-leads-status')).toContainText('cordless vacuum pet hair review');
  const items = region.getByTestId('plan-lead');
  await expect(items).not.toHaveCount(0);
  for (const lead of await items.all()) {
    await expect(lead).toContainText('unverified');
    await expect(lead).toContainText('sample');
    await expect(lead.locator('a')).toHaveAttribute('href', /^https:\/\//);
  }
});

test('a failed plan search says which failure it was and keeps the plan usable', async ({ page }) => {
  await signIn(page);
  await plan(page, DYSON);

  const region = leads(page);
  await expect(region.getByTestId('plan-leads-status')).toContainText('rate limited');
  await expect(region.getByTestId('plan-lead')).toHaveCount(0);
  // The plan itself is still there and research is still offered.
  await expect(page.getByRole('region', { name: 'Exploration plan' })).toContainText('Dyson V15 Detect');
  await expect(page.getByRole('button', { name: 'Research these leads' })).toBeEnabled();
});

test('a valid empty plan search is empty, not an error', async ({ page }) => {
  await signIn(page);
  await plan(page, NO_LEADS);
  await expect(leads(page).getByTestId('plan-leads-status')).toContainText('No leads for this query');
  await expect(leads(page).getByTestId('plan-lead')).toHaveCount(0);
});

test('records that cannot be shown are named as unusable, not empty', async ({ page }) => {
  await signIn(page);
  await plan(page, NO_USABLE);
  await expect(leads(page).getByTestId('plan-leads-status')).toContainText('no usable lead');
  await expect(leads(page).getByTestId('plan-lead')).toHaveCount(0);
});

test('a saved plan replays its leads without searching again', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  const saved = page.url();
  await page.goto(saved);

  const region = leads(page);
  await expect(region.getByTestId('plan-lead')).not.toHaveCount(0);
  await expect(region).toContainText('Replayed');
  await expect(region).toContainText('0 searches');
});

test('plan leads and research leads never show the same page twice', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  await page.getByRole('button', { name: 'Research these leads' }).click();
  await page.getByRole('region', { name: 'Research leads' }).waitFor();

  const hrefs = await page.locator('[data-testid="plan-lead"] a, [data-testid="research-source"] a').evaluateAll(anchors => anchors.map(anchor => anchor.getAttribute('href') ?? ''));
  expect(hrefs.length).toBeGreaterThan(0);
  expect(new Set(hrefs).size).toBe(hrefs.length);

  // A column emptied only by dedupe says so, not that the search found nothing: replay a research
  // response whose product lead is the plan's own first lead.
  const target = await page.locator('[data-testid="plan-lead"] a').first().getAttribute('href');
  expect(target).toMatch(/^https:\/\//);
  await page.getByRole('button', { name: 'Research these leads' }).click();
  await page.getByRole('region', { name: 'Research leads' }).waitFor();
  await page.route('**/research', route => route.fulfill({ json: {
    exploration_id: 'stub', research_version: 1, status: 'complete', synthetic: true, created_at: '2026-11-30T00:00:00Z',
    queries: [{ kind: 'product', query: 'stubbed', outcome: 'ok', returned: 1 }], errors: [], limits: {}, search_requests: 0, replayed: true,
    sources: [
      { source_id: 'dup', kind: 'product_evidence', query: 'stubbed', title: 'Duplicate page', url: target!, excerpt: 'Same page.', observed_at: '2026-11-30T00:00:00Z', unverified: true, synthetic: true },
      { source_id: 'fresh', kind: 'category_metadata', query: 'stubbed', title: 'Fresh page', url: 'https://fresh.example.com/x', excerpt: 'New page.', observed_at: '2026-11-30T00:00:00Z', unverified: true, synthetic: true },
    ],
  } }));
  // A repeat action re-reads research, which now returns the plan's own page plus a fresh one.
  await page.getByRole('button', { name: 'Research these leads' }).click();
  await expect(page.getByText('Fresh page').first()).toBeVisible();
  // The page the plan already shows is not repeated, and the section says why.
  await expect(page.getByTestId('research-source').filter({ hasText: 'Duplicate page' })).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Research leads' })).toContainText('already shown with the plan');
  await expect(page.getByTestId('research-source')).toHaveCount(1);
});

test('research made only of pages the plan already shows is not reported as a failure', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  // Category search fails while the product search returns only pages the plan already saved.
  const saved = await page.locator('[data-testid="plan-lead"] a').evaluateAll(anchors => anchors.map(anchor => anchor.getAttribute('href') ?? ''));
  expect(saved.length).toBeGreaterThan(1);
  await page.route('**/research', route => route.fulfill({ json: {
    exploration_id: 'stub', research_version: 1, status: 'partial', synthetic: true, created_at: '2026-11-30T00:00:00Z',
    queries: [{ kind: 'product', query: 'stubbed', outcome: 'ok', returned: saved.length }],
    errors: [{ kind: 'rate_limited', query: 'stubbed category', detail: null }],
    limits: {}, search_requests: 0, replayed: true,
    sources: saved.map((url, index) => ({
      source_id: `dup-${index}`, kind: 'product_evidence', query: 'stubbed', title: `Saved page ${index + 1}`, url,
      excerpt: 'Already on the plan.', observed_at: '2026-11-30T00:00:00Z', unverified: true, synthetic: true,
    })),
  } }));
  await page.getByRole('button', { name: 'Research these leads' }).click();

  const region = page.getByRole('region', { name: 'Research leads' });
  await expect(region).toContainText('Research partial');
  // Every research page is already on the plan, so nothing new is shown and that is explained.
  await expect(region).not.toContainText('No usable leads');
  await expect(region).toContainText('already shown with the plan');
  await expect(page.getByTestId('research-source')).toHaveCount(0);
});

test('research that truly found nothing still says so', async ({ page }) => {
  await signIn(page);
  await plan(page, CORDLESS);
  await page.route('**/research', route => route.fulfill({ json: {
    exploration_id: 'stub', research_version: 1, status: 'empty', synthetic: true, created_at: '2026-11-30T00:00:00Z',
    queries: [{ kind: 'product', query: 'stubbed', outcome: 'ok', returned: 0 }], errors: [], limits: {}, search_requests: 0, replayed: false,
    sources: [],
  } }));
  await page.getByRole('button', { name: 'Research these leads' }).click();

  const region = page.getByRole('region', { name: 'Research leads' });
  await expect(region).toContainText('No usable leads');
  await expect(region.getByLabel('Research results')).toHaveCount(0);
});
