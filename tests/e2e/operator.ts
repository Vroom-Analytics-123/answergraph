import { expect, type Cookie, type Page } from '@playwright/test';

export const OPERATOR_TOKEN = 'e2e-fixture-operator-token';
const ENABLED = 'Research enabled · synthetic test mode';

// The server keeps at most 16 live operator sessions, so a worker signs in once and reuses that
// cookie for every case it runs. If the session was evicted anyway, sign in again once.
let cached: Cookie | undefined;

async function session(page: Page): Promise<Cookie> {
  if (cached) return cached;
  const context = await page.context().browser()!.newContext();
  const signer = await context.newPage();
  await signer.goto('/explore');
  await signer.getByLabel('Research operator token').fill(OPERATOR_TOKEN);
  await signer.getByRole('button', { name: 'Enable research' }).click();
  await expect(signer.getByText(ENABLED)).toBeVisible();
  const cookie = (await context.storageState()).cookies.find(entry => entry.name === 'answergraph_operator');
  await context.close();
  expect(cookie).toBeDefined();
  cached = cookie;
  return cookie!;
}

/** Sign a page in through the shared operator session. */
export async function signIn(page: Page) {
  await page.context().addCookies([await session(page)]);
  // The form renders before the status call settles, so wait for it before deciding.
  const status = page.waitForResponse(response => response.url().includes('/api/research/status'));
  await page.goto('/explore');
  await status.catch(() => {});
  if (await page.getByText(ENABLED).isVisible()) return;
  await page.getByLabel('Research operator token').fill(OPERATOR_TOKEN);
  await page.getByRole('button', { name: 'Enable research' }).click();
  await expect(page.getByText(ENABLED)).toBeVisible();
  cached = (await page.context().storageState()).cookies.find(entry => entry.name === 'answergraph_operator') ?? cached;
}
