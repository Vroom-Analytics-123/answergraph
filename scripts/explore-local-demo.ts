/**
 * Records the optional, consented local-search UI against a fake-mode Axum server.
 *
 * It drives the real page with the operator token and converts the browser recording to
 * `docs/demos/explore-local.gif`. Fake mode serves synthetic retailer fixtures: no Ember call,
 * no paid search, and the location is never stored.
 *
 * Usage: node scripts/explore-local-demo.ts
 */
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const PORT = 4318;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const TOKEN = 'explore-local-demo';
const DIRECTORY = '.amp/in/artifacts/explore-local';
const QUERY = 'cordless vacuum for pet hair under $300';

async function ready(): Promise<void> {
  for (let attempt = 0; attempt < 120; attempt++) {
    try {
      if ((await fetch(`${ORIGIN}/api/research/status`)).ok) return;
    } catch {}
    await wait(500);
  }
  throw new Error('the demo server did not start');
}

async function main() {
  rmSync(DIRECTORY, { recursive: true, force: true });
  mkdirSync(DIRECTORY, { recursive: true });
  mkdirSync('docs/demos', { recursive: true });
  const server = spawn('cargo', ['run', '--locked', '-p', 'answergraph-api'], {
    env: { ...process.env, PORT: String(PORT), EMBER_MODE: 'fake', OPERATOR_TOKEN: TOKEN, TRACE_DB: `${DIRECTORY}/trace.db` },
    stdio: 'ignore',
  });
  try {
    await ready();
    const browser = await chromium.launch();
    try {
      const context = await browser.newContext({
        viewport: { width: 1100, height: 900 },
        recordVideo: { dir: `${DIRECTORY}/video`, size: { width: 1100, height: 900 } },
      });
      const page = await context.newPage();
      const local = page.getByRole('region', { name: 'Local leads' });

      await page.goto(`${ORIGIN}/explore`);
      await wait(1000);
      await page.getByLabel('Research operator token').fill(TOKEN);
      await page.getByRole('button', { name: 'Enable research' }).click();
      await page.getByText('Research enabled · synthetic test mode').waitFor();
      await page.getByLabel('What product are you exploring?').fill(QUERY);
      await page.getByRole('button', { name: 'Plan exploration' }).click();
      await page.getByRole('region', { name: 'Exploration plan' }).waitFor();
      await wait(900);

      // The local action is opt-in and sends nothing until the agreement is checked.
      await local.scrollIntoViewIfNeeded();
      await wait(1200);
      await local.getByLabel('Country').fill('US');
      await local.getByLabel('City').fill('Oakland');
      await local.getByLabel('Postcode').fill('94612');
      await wait(1200);
      await local.getByRole('checkbox', { name: /I agree to send this coarse location/ }).check();
      await wait(900);
      await local.getByRole('button', { name: 'Search local offers' }).click();
      await local.getByTestId('local-lead').first().waitFor();
      await wait(1600);
      await page.mouse.wheel(0, 520);
      await wait(1800);
      await page.mouse.wheel(0, 520);
      await wait(1800);

      const video = page.video();
      await context.close();
      if (!video) throw new Error('Playwright did not record a video');
      const source = await video.path();
      const probe = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', source], { encoding: 'utf8' });
      const seconds = Math.max(1, Number(probe.stdout.trim()) - 3);
      const conversion = spawnSync(
        'ffmpeg',
        ['-y', '-ss', '1', '-t', String(seconds), '-i', source, '-vf', 'fps=5,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', 'docs/demos/explore-local.gif'],
        { encoding: 'utf8' },
      );
      if (conversion.status !== 0) throw new Error(conversion.stderr);
      console.log('Recorded the local-search UI from real fake-mode responses: docs/demos/explore-local.gif');
    } finally {
      await browser.close();
    }
  } finally {
    server.kill('SIGINT');
  }
}

await main();
