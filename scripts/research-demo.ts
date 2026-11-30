import { chromium, expect } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';

const url = process.env.DEMO_URL;
const token = process.env.DEMO_OPERATOR_TOKEN;
if (!url || !token) throw new Error('Set DEMO_URL and DEMO_OPERATOR_TOKEN for the running app.');
const status = await (await fetch(new URL('/api/research/status', url))).json();
if (status.mode !== 'synthetic' && process.env.DEMO_ALLOW_LIVE !== '1') {
  throw new Error('Live recording requires a specifically approved run and DEMO_ALLOW_LIVE=1.');
}
const directory = '.artifacts/in/artifacts';
const prefix = status.mode === 'live' ? 'live-research' : 'research';
mkdirSync(directory, { recursive: true });
const browser = await chromium.launch();
try {
  const context = await browser.newContext({ viewport: { width: 1100, height: 900 }, recordVideo: { dir: `${directory}/research-video`, size: { width: 1100, height: 900 } } });
  const started = performance.now();
  const page = await context.newPage();
  page.on('response', async response => {
    const operation = new URL(response.url()).pathname.split('/').pop();
    if (response.ok() && ['build_guide', 'propose_challenge', 'compare_products'].includes(operation ?? '')) {
      writeFileSync(`${directory}/${prefix}-${operation}.json`, JSON.stringify(await response.json(), null, 2));
    }
  });
  await page.goto(url);
  await page.getByLabel('Research operator token').fill(token);
  await page.getByRole('button', { name: 'Enable research' }).click();
  await expect(page.getByText('Research enabled', { exact: false })).toBeVisible();
  const leadIn = ((performance.now() - started) / 1000).toFixed(3);
  await page.screenshot({ path: `${directory}/${prefix}-home.png` });
  await page.waitForTimeout(1200);
  await page.getByLabel('What are you looking for?').fill('camera for photos, image quality');
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await page.getByRole('combobox', { name: 'Budget', exact: true }).selectOption('skip');
  await page.getByRole('button', { name: 'Compare cameras' }).click();
  await page.getByRole('button', { name: 'Build sourced guide' }).click();
  await expect(page.getByLabel('Ember activity')).toContainText('muse-ember-1.0', { timeout: 180_000 });
  await page.getByLabel('Saved guide accountability').evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.screenshot({ path: `${directory}/${prefix}-guide.png` });
  await page.waitForTimeout(2200);
  await page.getByTestId('top-pick').getByText('Inspect evidence').click();
  await page.getByTestId('top-pick').locator('details').evaluate(element => element.scrollIntoView({ block: 'center' }));
  await page.screenshot({ path: `${directory}/${prefix}-evidence.png` });
  await page.waitForTimeout(2000);
  const reranked = page.waitForResponse(response => response.url().endsWith('/api/compare_products') && response.ok());
  await page.getByLabel('Change priority').selectOption('video_quality');
  expect((await (await reranked).json()).additional_model_calls).toBe(0);
  if (status.mode === 'synthetic') await expect(page.getByTestId('top-pick')).toContainText('Sony a6700');
  await page.getByLabel('Your comparison').evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.screenshot({ path: `${directory}/${prefix}-rerank.png` });
  await page.waitForTimeout(2000);
  await page.getByRole('button', { name: 'Evaluate correction' }).click();
  await expect(page.getByLabel('Correction decision')).toContainText('unsupported', { timeout: 180_000 });
  await page.getByLabel('Propose a correction').evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.screenshot({ path: `${directory}/${prefix}-correction.png` });
  await page.waitForTimeout(2600);
  await page.getByLabel('Search saved guides').fill('camera');
  await page.getByRole('button', { name: 'Search guides', exact: true }).click();
  await expect(page.getByLabel('Saved guide search results').getByRole('link')).not.toHaveCount(0);
  await page.getByText('Use AnswerGraph from Claude or another AI agent', { exact: true }).click();
  await page.locator('.agent-connect').evaluate(element => element.scrollIntoView({ block: 'center' }));
  await page.screenshot({ path: `${directory}/${prefix}-mcp.png` });
  await page.waitForTimeout(2600);
  const guideUrl = page.url();
  const video = page.video()!;
  await context.close();
  const conversion = spawnSync('ffmpeg', ['-y', '-ss', leadIn, '-i', await video.path(), '-vf', 'fps=5,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', `${directory}/${prefix}-demo.gif`], { encoding: 'utf8' });
  if (conversion.status !== 0) throw new Error(conversion.stderr);
  const phone = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  await phone.goto(guideUrl);
  await expect(phone.getByLabel('Ember activity')).toContainText('muse-ember-1.0');
  await phone.getByLabel('Saved guide accountability').evaluate(element => element.scrollIntoView({ block: 'start' }));
  await phone.screenshot({ path: `${directory}/${prefix}-guide-phone.png` });
  await phone.getByLabel('Propose a correction').evaluate(element => element.scrollIntoView({ block: 'start' }));
  await phone.screenshot({ path: `${directory}/${prefix}-correction-phone.png` });
  console.log(`Recorded ${status.mode} research flow: ${directory}/${prefix}-demo.gif`);
} finally { await browser.close(); }
