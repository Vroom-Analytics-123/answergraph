import { test, expect } from '@playwright/test';

test('/ opens the AI-native intent entry and reaches exploration and the camera guide', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  const response = await page.goto('/');
  expect(response?.status()).toBe(200);
  await expect(page).toHaveTitle('AnswerGraph');
  await expect(page.getByRole('link', { name: 'AnswerGraph home' })).toBeVisible();
  await page.waitForLoadState('networkidle');
  expect(errors).toEqual([]);

  await expect(page.getByRole('heading', { level: 1 })).toContainText('What are you deciding?');
  // The home page never invents activity, inventory or rewards.
  await expect(page.getByText(/happening now/i)).toHaveCount(0);
  await expect(page.getByText(/in stock|available now|earned points|live mode/i)).toHaveCount(0);

  // An example fills the intent, and the intent hands off to the exploration plan entry.
  await page.getByRole('button', { name: 'cordless vacuum for pet hair under $300' }).click();
  await expect(page.getByLabel('Describe what you are deciding')).toHaveValue('cordless vacuum for pet hair under $300');
  await page.getByRole('button', { name: 'Explore this' }).click();
  await expect(page).toHaveURL(/\/explore$/);
  await expect(page.getByLabel('What product are you exploring?')).toHaveValue('cordless vacuum for pet hair under $300');
  // Private intent text stays out of the URL and is cleared after the handoff.
  expect(page.url()).not.toContain('vacuum');
  expect(await page.evaluate(() => sessionStorage.getItem('answergraph:intent'))).toBeNull();

  // The camera flow stays reachable and unchanged.
  await page.goto('/');
  await page.getByRole('link', { name: /Compare cameras/ }).click();
  await expect(page).toHaveURL(/\/cameras$/);
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Expert knowledge.');
});
