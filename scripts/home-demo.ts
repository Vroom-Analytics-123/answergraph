/**
 * Records the AI-native home entry against a fake-mode Axum server.
 *
 * It drives the real page from the intent hero into the exploration plan and converts the browser
 * recording to `docs/demos/home-intent.gif`. Fake mode serves synthetic fixtures: no Ember call
 * beyond the recorded plan and no paid search.
 *
 * Usage: node scripts/home-demo.ts
 */
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const PORT = 4318;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const TOKEN = 'home-demo-operator';
const DIRECTORY = '.amp/in/artifacts/home';

async function ready(): Promise<void> {
  for (let attempt = 0; attempt < 120; attempt++) {
    try { if ((await fetch(`${ORIGIN}/api/research/status`)).ok) return; } catch {}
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
        viewport: { width: 390, height: 844 },
        recordVideo: { dir: `${DIRECTORY}/video`, size: { width: 390, height: 844 } },
      });
      const page = await context.newPage();

      await page.goto(`${ORIGIN}/`);
      await wait(1800);
      await page.getByRole('button', { name: 'cordless vacuum for pet hair under $300' }).click();
      await wait(1200);
      await page.getByRole('button', { name: 'Explore this' }).click();
      await page.getByLabel('Research operator token').waitFor();
      await wait(1200);

      await page.getByLabel('Research operator token').fill(TOKEN);
      await page.getByRole('button', { name: 'Enable research' }).click();
      await page.getByText('Research enabled · synthetic test mode').waitFor();
      await wait(900);
      await page.getByRole('button', { name: 'Plan exploration' }).click();
      await page.getByRole('region', { name: 'Exploration plan' }).waitFor();
      await wait(1800);
      await page.mouse.wheel(0, 420);
      await wait(1800);

      const video = page.video();
      await context.close();
      if (!video) throw new Error('Playwright did not record a video');
      const source = await video.path();
      const probe = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', source], { encoding: 'utf8' });
      const seconds = Math.max(1, Number(probe.stdout.trim()) - 3);
      const conversion = spawnSync(
        'ffmpeg',
        ['-y', '-ss', '1', '-t', String(seconds), '-i', source, '-vf', 'fps=5,scale=390:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', 'docs/demos/home-intent.gif'],
        { encoding: 'utf8' },
      );
      if (conversion.status !== 0) throw new Error(conversion.stderr);
      console.log('Recorded the AI-native home entry from real fake-mode responses: docs/demos/home-intent.gif');
    } finally {
      await browser.close();
    }
  } finally {
    server.kill('SIGINT');
  }
}

await main();
