/**
 * Records the plan-time sources contract against a real fake-mode Axum server.
 *
 * It starts the server, calls the public plan and replay routes, and renders their actual JSON in
 * a browser page. Fake mode serves recorded fixtures and a synthetic search transport only: no
 * Ember call, no paid search, no network beyond the local server.
 *
 * Usage: node scripts/explore-plan-sources-demo.ts
 */
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const PORT = 4319;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const TOKEN = 'plan-sources-demo-operator';
const DIRECTORY = '.amp/in/artifacts/plan-sources';
const CORDLESS = 'cordless vacuum for pet hair under $300';
const DYSON = 'dyson v15 detect vs shark stratos cordless vacuum';
const NO_SNIPPET = 'cordless vacuum with no usable snippets';
const NO_LEADS = 'cordless vacuum with no search leads';

async function ready(): Promise<void> {
  for (let attempt = 0; attempt < 120; attempt++) {
    try {
      if ((await fetch(`${ORIGIN}/api/research/status`)).ok) return;
    } catch {}
    await wait(500);
  }
  throw new Error('the demo server did not start');
}

type Lead = { title: string; url: string; excerpt: string; observed_at: string; kind: string };
type Research = { status: string; search_requests: number; replayed: boolean; sources: Lead[] };
type Plan = {
  exploration_id: string;
  sources: Lead[];
  sources_status: { outcome: string; query: string; returned: number; detail: string | null };
  search_requests: number;
  replayed: boolean;
  plan: { search_queries: string[] };
};

async function main() {
  rmSync(DIRECTORY, { recursive: true, force: true });
  mkdirSync(DIRECTORY, { recursive: true });
  mkdirSync('docs/demos', { recursive: true });
  const server = spawn('cargo', ['run', '--locked', '-p', 'answergraph-api'], {
    env: { ...process.env, PORT: String(PORT), EMBER_MODE: 'fake', OPERATOR_TOKEN: TOKEN },
    stdio: 'ignore',
  });
  try {
    await ready();
    const browser = await chromium.launch();
    try {
      const context = await browser.newContext({
        viewport: { width: 1080, height: 900 },
        recordVideo: { dir: `${DIRECTORY}/video`, size: { width: 1080, height: 900 } },
      });
      const page = await context.newPage();
      await page.goto(`${ORIGIN}/explore`);
      await page.evaluate(() => document.body.replaceChildren());
      await page.evaluate(() => {
        document.body.style.cssText =
          'margin:0;padding:48px 56px;font:15px/1.5 ui-sans-serif,system-ui,-apple-system,sans-serif;color:#1c2530;background:#f6f7f9';
        document.body.innerHTML =
          '<h1 style="font-size:26px;margin:0 0 4px">Plan-time sources</h1>' +
          '<p style="margin:0 0 28px;color:#5a6673">One bounded free search runs after the plan is validated. Leads are unverified snippets, never stock or price.</p>' +
          '<div id="app"></div>';
      });

      const plan = (query: string): Promise<Plan> =>
        page.evaluate(
          async ({ origin, token, query }) => {
            const response = await fetch(`${origin}/api/explore/plan`, {
              method: 'POST',
              headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
              body: JSON.stringify({ query }),
            });
            return response.json();
          },
          { origin: ORIGIN, token: TOKEN, query },
        );
      const replay = (id: string): Promise<Plan> =>
        page.evaluate(
          async ({ origin, token, id }) => {
            const response = await fetch(`${origin}/api/explore/${id}`, {
              headers: { authorization: `Bearer ${token}` },
            });
            return response.json();
          },
          { origin: ORIGIN, token: TOKEN, id },
        );

      const chip = (outcome: string) => {
        const colour = ['ok', 'complete'].includes(outcome)
          ? '#1f6b3a'
          : ['empty', 'partial'].includes(outcome)
            ? '#7a5a12'
            : '#a4342b';
        return `<code style="background:${colour}14;color:${colour};border:1px solid ${colour}33;border-radius:999px;padding:2px 10px">${outcome}</code>`;
      };
      const leads = (sources: Lead[]) =>
        sources
          .map(
            (source, index) =>
              `<li style="margin:10px 0;padding-left:2px"><strong>${index + 1}. ${source.title}</strong><br>` +
              `<a href="${source.url}" style="color:#2457a6">${source.url}</a><br>` +
              `<span style="color:#5a6673;font-size:13px">${source.kind} · unverified · observed ${source.observed_at}</span></li>`,
          )
          .join('');
      // Build the same markup in Node and hand it to the page, so helpers stay typed.
      const cardHtml = (title: string, view: Plan) => {
        const status = view.sources_status;
        const detail = status.detail ? ` · detail ${status.detail}` : '';
        return (
          `<section style="background:#fff;border:1px solid #dde2e8;border-radius:12px;padding:20px 22px;margin:0 0 18px">` +
          `<h2 style="font-size:17px;margin:0 0 8px">${title}</h2>` +
          `<p style="margin:0 0 6px">${chip(status.outcome)} <code style="font-size:13px">${status.query}</code></p>` +
          `<p style="margin:0 0 6px;color:#5a6673;font-size:13px">search_requests ${view.search_requests} · returned ${status.returned} · replayed ${view.replayed}${detail}</p>` +
          (view.sources.length
            ? `<ul style="margin:8px 0 0;padding-left:0;list-style:none">${leads(view.sources)}</ul>`
            : '<p style="margin:6px 0 0;color:#5a6673">sources: [] — the plan is still saved and usable.</p>') +
          `</section>`
        );
      };
      const append = async (html: string) => {
        await page.evaluate((html) => document.querySelector('#app')!.insertAdjacentHTML('beforeend', html), html);
      };

      await wait(600);
      const created = await plan(CORDLESS);
      await append(cardHtml(`POST /api/explore/plan · ${CORDLESS}`, created));
      await wait(1800);
      await page.mouse.wheel(0, 380);
      await wait(1600);

      const replayed = await replay(created.exploration_id);
      await append(cardHtml('GET /api/explore/{id} · saved replay', replayed));
      await wait(2000);
      await page.mouse.wheel(0, 420);
      await wait(1600);

      const researched = await page.evaluate(
        async ({ origin, token, id }) => {
          const response = await fetch(`${origin}/api/explore/${id}/research`, {
            method: 'POST',
            headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
            body: '{}',
          });
          return response.json();
        },
        { origin: ORIGIN, token: TOKEN, id: created.exploration_id },
      );
      const researchCard = (title: string, view: Research) =>
        `<section style="background:#fff;border:1px solid #dde2e8;border-radius:12px;padding:20px 22px;margin:0 0 18px">` +
        `<h2 style="font-size:17px;margin:0 0 8px">${title}</h2>` +
        `<p style="margin:0 0 6px">${chip(view.status)} <span style="color:#5a6673;font-size:13px">search_requests ${view.search_requests} · replayed ${view.replayed} · ${view.sources.length} leads · saved plan leads included</span></p>` +
        `<ul style="margin:8px 0 0;padding-left:0;list-style:none">${leads(view.sources)}</ul>` +
        `</section>`;
      await append(researchCard('POST /api/explore/{id}/research · canonical view for the current UI', researched));
      await wait(2000);
      await page.mouse.wheel(0, 420);
      await wait(1600);

      const researchReplay = await page.evaluate(
        async ({ origin, token, id }) => {
          const response = await fetch(`${origin}/api/explore/${id}/research`, {
            headers: { authorization: `Bearer ${token}` },
          });
          return response.json();
        },
        { origin: ORIGIN, token: TOKEN, id: created.exploration_id },
      );
      await append(researchCard('GET /api/explore/{id}/research · replay', researchReplay));
      await wait(1800);
      await page.mouse.wheel(0, 380);
      await wait(1500);

      for (const [query, title] of [
        [DYSON, 'rate-limited search'],
        [NO_SNIPPET, 'records that cannot be shown'],
        [NO_LEADS, 'a valid empty result'],
      ] as const) {
        const view = await plan(query);
        await append(cardHtml(`POST /api/explore/plan · ${title}`, view));
        await wait(1500);
        await page.mouse.wheel(0, 260);
        await wait(1200);
      }
      // Hold on the last card so the valid empty result stays readable.
      await page.evaluate(() => document.querySelector('#app section:last-child')?.scrollIntoView({ block: 'center' }));
      await wait(2200);

      const video = page.video();
      await context.close();
      if (!video) throw new Error('Playwright did not record a video');
      const source = await video.path();
      const probe = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', source], { encoding: 'utf8' });
      const seconds = Math.max(1, Number(probe.stdout.trim()) - 3);
      const conversion = spawnSync(
        'ffmpeg',
        ['-y', '-ss', '1', '-t', String(seconds), '-i', source, '-vf', 'fps=5,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', 'docs/demos/explore-plan-sources.gif'],
        { encoding: 'utf8' },
      );
      if (conversion.status !== 0) throw new Error(conversion.stderr);
      console.log('Recorded the plan-time sources contract from real fake-mode responses: docs/demos/explore-plan-sources.gif');
    } finally {
      await browser.close();
    }
  } finally {
    server.kill('SIGINT');
  }
}

await main();
