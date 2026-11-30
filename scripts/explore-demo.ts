/**
 * Records the exploration UI against a real fake-mode Axum server.
 *
 * It starts the server, drives the actual page with the operator token, and converts the browser
 * recording to `docs/demos/explore-ui.gif`. Fake mode serves recorded synthetic fixtures only:
 * no Ember call, no paid search and no location.
 *
 * Usage: node scripts/explore-demo.ts
 */
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const PORT = 4318;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const TOKEN = 'explore-demo-operator';
const DIRECTORY = '.amp/in/artifacts/explore';
const CORDLESS = 'cordless vacuum for pet hair under $300';
const DYSON = 'dyson v15 detect vs shark stratos cordless vacuum';
const ROBOT = 'robot vacuum under $400 for pet hair';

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
      const planRegion = page.getByRole('region', { name: 'Exploration plan' });
      const leads = page.getByRole('region', { name: 'Research leads' });

      const enabled = page.getByText('Research enabled · synthetic test mode');
      const signIn = async () => {
        // The operator cookie survives navigation, so the form is only shown on the first visit.
        if (await enabled.isVisible()) return;
        await page.getByLabel('Research operator token').fill(TOKEN);
        await page.getByRole('button', { name: 'Enable research' }).click();
        await enabled.waitFor();
      };
      const enter = async (query: string) => {
        await page.goto(`${ORIGIN}/explore`);
        await wait(700);
        await signIn();
        await page.getByLabel('What product are you exploring?').fill(query);
        await page.getByRole('button', { name: 'Plan exploration' }).click();
      };

      // The home page is still the camera flow; its header links into exploration.
      await page.goto(`${ORIGIN}/`);
      await wait(1800);
      await page.getByRole('link', { name: 'Explore a product' }).click();
      await wait(1200);

      // A query becomes a typed plan; criteria and candidates stay unverified.
      await signIn();
      await wait(700);
      await page.getByLabel('What product are you exploring?').fill(CORDLESS);
      await wait(600);
      await page.getByRole('button', { name: 'Plan exploration' }).click();
      await planRegion.waitFor();
      await wait(1600);
      await page.mouse.wheel(0, 520);
      await wait(1500);
      await page.mouse.wheel(0, 620);
      await wait(1400);

      // Retrieval is explicit; the leads appear on a graph and a readable list.
      await page.getByRole('button', { name: 'Research these leads' }).click();
      await leads.waitFor();
      await wait(1500);
      await page.mouse.wheel(0, 620);
      await wait(1500);
      await page.getByText('Read the leads as a list').click();
      await wait(1500);
      await page.mouse.wheel(0, 480);
      await wait(1600);

      // A reload replays the saved leads without searching again.
      await page.reload();
      await wait(1400);
      await page.mouse.wheel(0, 1300);
      await wait(2000);

      // A partial retrieval keeps the category leads and names the failed query.
      await enter(DYSON);
      await planRegion.waitFor();
      await wait(1400);
      await page.getByRole('button', { name: 'Research these leads' }).click();
      await leads.waitFor();
      await page.mouse.wheel(0, 620);
      await wait(2200);

      // A total failure saves nothing and says so.
      await enter(ROBOT);
      await planRegion.waitFor();
      await wait(1400);
      await page.getByRole('button', { name: 'Research these leads' }).click();
      await leads.waitFor();
      await page.mouse.wheel(0, 520);
      await wait(2200);

      // An unrecorded fake query is refused instead of invented.
      await enter('espresso machine under $500');
      await page.getByRole('alert').waitFor();
      await wait(1600);
      await wait(2200);

      const video = page.video();
      await context.close();
      if (!video) throw new Error('Playwright did not record a video');
      // The recording opens before first paint and flushes black frames after the page closes, so
      // the clip is trimmed at both ends.
      const source = await video.path();
      const probe = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', source], { encoding: 'utf8' });
      const seconds = Math.max(1, Number(probe.stdout.trim()) - 3);
      const conversion = spawnSync(
        'ffmpeg',
        ['-y', '-ss', '1', '-t', String(seconds), '-i', source, '-vf', 'fps=5,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', 'docs/demos/explore-ui.gif'],
        { encoding: 'utf8' },
      );
      if (conversion.status !== 0) throw new Error(conversion.stderr);
      console.log('Recorded the exploration UI from real fake-mode responses: docs/demos/explore-ui.gif');
    } finally {
      await browser.close();
    }
  } finally {
    server.kill('SIGINT');
  }
}

await main();
