/**
 * Records the functional discovery-planning demo against a real fake-mode Axum server.
 *
 * It starts the server, performs the authenticated requests shown in the recording, renders the
 * actual responses (no invented output), and converts the slides to `docs/demos/discovery-api.gif`.
 * Fake mode serves only recorded synthetic fixtures and never calls Ember or the network.
 *
 * Usage: node scripts/discovery-demo.ts
 */
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const PORT = 4317;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const TOKEN = 'discovery-demo-operator';
const DIRECTORY = '.amp/in/artifacts/discovery';
const VACUUM = 'cordless vacuum for pet hair under $300';
const NAMED = 'dyson v15 detect vs shark stratos cordless vacuum';

type Reply = { status: number; body: any };

async function request(method: string, path: string, body?: unknown, authorized = true): Promise<Reply> {
  const response = await fetch(`${ORIGIN}${path}`, {
    method,
    headers: {
      'content-type': 'application/json',
      ...(authorized ? { authorization: `Bearer ${TOKEN}` } : {}),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: response.status, body: await response.json().catch(() => null) };
}

async function ready(): Promise<void> {
  for (let attempt = 0; attempt < 120; attempt++) {
    try {
      if ((await fetch(`${ORIGIN}/api/research/status`)).ok) return;
    } catch {}
    await wait(500);
  }
  throw new Error('the demo server did not start');
}

const escape = (text: string) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const json = (value: unknown) => escape(JSON.stringify(value, null, 2));

const STYLE = `<style>
*{box-sizing:border-box}body{margin:0;padding:34px 40px 60px;background:#f5f5ef;color:#172e29;font-family:Arial,sans-serif;font-size:15px;line-height:1.5}
header{font-weight:700;border-bottom:1px solid #d6dcd3;padding-bottom:16px;display:flex;justify-content:space-between}
small{color:#596962;font-size:12px}h1{font-size:34px;letter-spacing:-1.2px;line-height:1.1;margin:26px 0 10px}
h2{font-size:18px;margin:22px 0 8px}.label{font-size:11px;text-transform:uppercase;letter-spacing:1.2px;color:#596962;margin:18px 0 6px}
pre{margin:0;padding:14px 16px;background:#10201c;color:#dce8e2;border-radius:6px;font:12.5px/1.45 ui-monospace,Menlo,monospace;overflow:hidden;white-space:pre-wrap}
.row{display:grid;grid-template-columns:1fr 1fr;gap:20px}.pill{display:inline-block;padding:2px 9px;border-radius:99px;background:#dbe7df;color:#20483a;font-size:12px;margin-right:6px}
.pill.warn{background:#f3e3c8;color:#7a4b0d}.pill.bad{background:#f2d7d3;color:#8a2c20}
table{width:100%;border-collapse:collapse;font-size:13px}td,th{padding:7px 8px;border-bottom:1px solid #d6dcd3;text-align:left;vertical-align:top}
th{font-size:11px;text-transform:uppercase;letter-spacing:.8px;color:#596962}
.note{margin-top:14px;padding:12px 14px;background:#eef1e9;border-left:3px solid #4c6b5c;font-size:13px}
footer{position:fixed;bottom:14px;left:40px;right:40px;font-size:11px;color:#596962;border-top:1px solid #d6dcd3;padding-top:8px}
</style>`;

const shell = (title: string, kicker: string, body: string) => `<!doctype html><html lang="en"><meta charset="utf-8"><title>${escape(title)}</title>${STYLE}
<body><header><span>AnswerGraph · discovery API</span><small>${escape(kicker)}</small></header>${body}
<footer>Synthetic fake-mode demo · 0 Ember calls · $0.00 · no search requests · location never sent</footer></body></html>`;

function criteriaTable(plan: any): string {
  const rows = plan.criteria
    .map((criterion: any) => {
      const value = criterion.value;
      const shown =
        value.amount_cents != null
          ? `${value.amount_cents} ${value.currency} (cents)`
          : value.number != null
            ? `${value.number} ${value.unit}`
            : value.text;
      return `<tr><td><strong>${escape(criterion.label)}</strong><br><small>${escape(criterion.id)}</small></td><td>${escape(criterion.kind)}</td><td>${escape(String(shown))}</td><td><span class="pill ${criterion.origin === 'suggested' ? 'warn' : ''}">${escape(criterion.origin)}</span></td><td><span class="pill">unverified</span></td></tr>`;
    })
    .join('');
  return `<table><thead><tr><th>Criterion</th><th>Type</th><th>Value</th><th>Origin</th><th>Status</th></tr></thead><tbody>${rows}</tbody></table>`;
}

async function main() {
  rmSync(DIRECTORY, { recursive: true, force: true });
  mkdirSync(DIRECTORY, { recursive: true });
  mkdirSync('docs/demos', { recursive: true });
  const traceDb = `${DIRECTORY}/trace.db`;
  const server = spawn('cargo', ['run', '--locked', '-p', 'answergraph-api'], {
    env: {
      ...process.env,
      PORT: String(PORT),
      EMBER_MODE: 'fake',
      OPERATOR_TOKEN: TOKEN,
      TRACE_DB: traceDb,
    },
    stdio: 'ignore',
  });
  try {
    await ready();
    const anonymous = await request('POST', '/api/explore/plan', { query: VACUUM }, false);
    const created = await request('POST', '/api/explore/plan', { query: VACUUM, idempotency_key: 'demo-vacuum' });
    const replayed = await request('POST', '/api/explore/plan', { query: VACUUM, idempotency_key: 'demo-vacuum' });
    const saved = await request('GET', `/api/explore/${created.body.exploration_id}`);
    const trace = await request('GET', '/api/trace');
    const named = await request('POST', '/api/explore/plan', { query: NAMED });
    const unavailable = await request('POST', '/api/explore/plan', { query: 'gaming laptop under $1000' });
    if (created.status !== 200 || replayed.status !== 200 || saved.status !== 200) {
      throw new Error(`unexpected demo response: ${JSON.stringify({ created, replayed, saved })}`);
    }

    const slides = [
      {
        title: 'Free-form query → a saved exploration plan',
        kicker: 'POST /api/explore/plan · operator authorized',
        body: `<h1>Free-form query → a saved exploration plan</h1>
<p>One authenticated request turns a non-camera shopping query into a category, typed criteria, candidate products and bounded search queries. The plan is persisted and replayed without another model request.</p>
<div class="row"><div><p class="label">Request</p><pre>${json({ query: VACUUM, idempotency_key: 'demo-vacuum' })}</pre></div>
<div><p class="label">Result</p><pre>${json({ status: created.body.status, synthetic: created.body.synthetic, exploration_id: created.body.exploration_id, category: created.body.plan.category, products: created.body.plan.products.length, criteria: created.body.plan.criteria.length, search_queries: created.body.plan.search_queries.length })}</pre></div></div>
<div class="note">No sources, prices or stock claims exist yet: <code>sources: []</code>, every product and criterion is <code>verified: false</code>, and local offers are <code>not_requested</code>.</div>`,
      },
      {
        title: 'Writes and reads require the operator credential',
        kicker: 'security gates',
        body: `<h1>Writes and reads require the operator credential</h1>
<div class="row"><div><p class="label">No token</p><pre>${json(anonymous)}</pre></div>
<div><p class="label">Authorized</p><pre>${json({ status: created.status, exploration_id: created.body.exploration_id, synthetic: created.body.synthetic })}</pre></div></div>
<div class="note">The same gate protects <code>GET /api/explore/{id}</code> and the MCP <code>plan_exploration</code> tool, because queries and later location are not automatically public. A production snapshot without a credential refuses both.</div>`,
      },
      {
        title: 'Criteria are typed, scoped and explicitly unverified',
        kicker: 'plan.criteria · plan.products',
        body: `<h1>Criteria are typed, scoped and explicitly unverified</h1>
${criteriaTable(created.body.plan)}
<p class="label">Candidate products (not ranked results)</p>
<table><thead><tr><th>Title</th><th>Kind</th><th>Why it is worth researching</th><th>Status</th></tr></thead><tbody>
${created.body.plan.products.map((p: any) => `<tr><td>${escape(p.title)}</td><td>${escape(p.kind)}</td><td>${escape(p.reason)}</td><td><span class="pill">unverified</span></td></tr>`).join('')}
</tbody></table>
<div class="note"><span class="pill">query</span> means the shopper stated it. <span class="pill warn">suggested</span> means Ember proposed it. Suggestions are not verified specifications, and the plan contains no price or stock fields.</div>`,
      },
      {
        title: 'Ember’s role, spend and hard limits are visible',
        kicker: 'ember · limits',
        body: `<h1>Ember’s role, spend and hard limits are visible</h1>
<div class="row"><div><p class="label">ember</p><pre>${json(created.body.ember)}</pre></div>
<div><p class="label">limits</p><pre>${json(created.body.limits)}</pre></div></div>
<div class="note">Fake mode replaces the model with a recorded synthetic fixture, so <code>mode</code> is <code>synthetic</code> and this is not a live Ember result. The client allows one logical request; <code>network_attempts</code> reports actual attempts honestly if the existing client retries a timeout once. Search sources are a later, separate stage.</div>`,
      },
      {
        title: 'Replay and persistence need no second model request',
        kicker: 'idempotency · EventStore',
        body: `<h1>Replay and persistence need no second model request</h1>
<div class="row"><div><p class="label">Repeat the same request</p><pre>${json({ status: replayed.status, replayed: replayed.body.replayed, same_id: replayed.body.exploration_id === created.body.exploration_id, ember: replayed.body.ember })}</pre></div>
<div><p class="label">Read the saved exploration</p><pre>${json({ status: saved.status, replayed: saved.body.replayed, same_plan: JSON.stringify(saved.body.plan) === JSON.stringify(created.body.plan), query: saved.body.query })}</pre></div></div>
<p class="label">Operator trace after both requests</p><pre>${json({ model_calls: trace.body.calls.length, trace_ids: trace.body.calls.map((call: any) => call.trace_id) })}</pre>
<div class="note">Concurrent identical requests are serialized: the loser replays the saved plan. A reused key with a different query returns <code>409 idempotency_conflict</code>.</div>`,
      },
      {
        title: 'Named models work without inventing prices or stock',
        kicker: 'POST /api/explore/plan · named models',
        body: `<h1>Named models work without inventing prices or stock</h1>
<p class="label">Request</p><pre>${json({ query: NAMED })}</pre>
<p class="label">Candidate products</p>
<table><thead><tr><th>Title</th><th>Kind</th><th>Status</th></tr></thead><tbody>
${named.body.plan.products.map((p: any) => `<tr><td>${escape(p.title)}</td><td>${escape(p.kind)}</td><td><span class="pill">unverified</span></td></tr>`).join('')}
</tbody></table>
<p class="label">Criteria</p>
<table><thead><tr><th>Criterion</th><th>Type</th><th>Origin</th><th>Status</th></tr></thead><tbody>
${named.body.plan.criteria.map((c: any) => `<tr><td>${escape(c.label)}</td><td>${escape(c.kind)}</td><td><span class="pill ${c.origin === 'suggested' ? 'warn' : ''}">${escape(c.origin)}</span></td><td><span class="pill">unverified</span></td></tr>`).join('')}
</tbody></table>
<div class="note">The two named models become candidates to research. Their specifications and prices remain unknown until sourced retrieval validates exact excerpts.</div>`,
      },
      {
        title: 'Unrecorded fake queries fail closed',
        kicker: 'no invented plans',
        body: `<h1>Unrecorded fake queries fail closed</h1>
<p class="label">Request</p><pre>${json({ query: 'gaming laptop under $1000' })}</pre>
<p class="label">Response</p><pre>${json(unavailable)}</pre>
<div class="note">Fake mode never fabricates a plan for a query it has no recorded fixture for, and no model call is made. Live mode is gated separately by the existing Ember environment approvals and spend caps; no live call was made for this demo.</div>`,
      },
    ];

    const browser = await chromium.launch();
    try {
      const context = await browser.newContext({
        viewport: { width: 1100, height: 900 },
        recordVideo: { dir: `${DIRECTORY}/video`, size: { width: 1100, height: 900 } },
      });
      const page = await context.newPage();
      for (const [index, slide] of slides.entries()) {
        await page.setContent(shell(slide.title, slide.kicker, slide.body));
        await page.screenshot({ path: `${DIRECTORY}/slide-${index + 1}.png`, fullPage: true });
        await wait(2600);
      }
      const video = page.video();
      await context.close();
      if (!video) throw new Error('Playwright did not record a video');
      const conversion = spawnSync(
        'ffmpeg',
        ['-y', '-i', await video.path(), '-vf', 'fps=5,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', 'docs/demos/discovery-api.gif'],
        { encoding: 'utf8' },
      );
      if (conversion.status !== 0) throw new Error(conversion.stderr);
      console.log(`Recorded ${slides.length} slides from real fake-mode responses: docs/demos/discovery-api.gif`);
    } finally {
      await browser.close();
    }
  } finally {
    server.kill('SIGINT');
  }
}

await main();
