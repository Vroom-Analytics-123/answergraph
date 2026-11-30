/**
 * Records the plan-leads UI against a fake-mode Axum server: the leads a plan's one search found,
 * each status outcome, and research that does not repeat a plan lead.
 *
 * Usage: node scripts/plan-sources-demo.ts
 */
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const PORT = 4318;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const TOKEN = 'plan-sources-demo';
const DIRECTORY = '.amp/in/artifacts/plan-sources';
const CORDLESS = 'cordless vacuum for pet hair under $300';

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
      const context = await browser.newContext({ viewport: { width: 390, height: 844 }, recordVideo: { dir: `${DIRECTORY}/video`, size: { width: 390, height: 844 } } });
      const page = await context.newPage();
      const enabled = page.getByText('Research enabled · synthetic test mode');
      const enter = async (query: string) => {
        await page.goto(`${ORIGIN}/explore`);
        // The operator cookie survives navigation, so the form only appears on the first visit.
        if (!(await enabled.isVisible())) {
          await page.getByLabel('Research operator token').fill(TOKEN);
          await page.getByRole('button', { name: 'Enable research' }).click();
        }
        await enabled.waitFor();
        await page.getByLabel('What product are you exploring?').fill(query);
        await page.getByRole('button', { name: 'Plan exploration' }).click();
        await page.getByRole('region', { name: 'Exploration plan' }).waitFor();
      };

      await enter(CORDLESS);
      await page.getByRole('region', { name: 'Plan leads' }).scrollIntoViewIfNeeded();
      await wait(2200);
      await page.mouse.wheel(0, 420);
      await wait(1800);
      await page.getByRole('button', { name: 'Research these leads' }).click();
      await page.getByRole('region', { name: 'Research leads' }).waitFor();
      await wait(2000);

      await enter('dyson v15 detect vs shark stratos cordless vacuum');
      await page.getByRole('region', { name: 'Plan leads' }).scrollIntoViewIfNeeded();
      await wait(2400);

      const video = page.video();
      await context.close();
      if (!video) throw new Error('Playwright did not record a video');
      const source = await video.path();
      const probe = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', source], { encoding: 'utf8' });
      const seconds = Math.max(1, Number(probe.stdout.trim()) - 3);
      const conversion = spawnSync('ffmpeg', ['-y', '-ss', '1', '-t', String(seconds), '-i', source, '-vf', 'fps=5,scale=390:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', 'docs/demos/plan-sources-ui.gif'], { encoding: 'utf8' });
      if (conversion.status !== 0) throw new Error(conversion.stderr);
      console.log('Recorded the plan-leads UI: docs/demos/plan-sources-ui.gif');
    } finally { await browser.close(); }
  } finally { server.kill('SIGINT'); }
}

await main();
