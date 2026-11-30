/**
 * Records story 2.4's functional extraction demo.
 *
 * Runs the real extraction worker (`crates/extract/examples/extraction_demo`) over SYNTHETIC
 * fixture documents with a scripted fake transport, renders its actual JSON output — structured
 * reads, the paid call for the gaps, every dropped proposal with its reason, the linked evidence,
 * and an unchanged rerun that makes no call — and converts the slides to `docs/demos/2.4.gif`.
 * No network, no Ember call, no invented output.
 *
 * Usage: node scripts/extraction-demo.ts
 */
import { chromium } from '@playwright/test';
import { spawnSync } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const DIRECTORY = '.amp/in/artifacts/2.4';
const STORY = '2.4';

const escape = (text: string) =>
  text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const line = (value: unknown) => escape(JSON.stringify(value));

const STYLE = `<style>
*{box-sizing:border-box}body{margin:0;padding:30px 34px 64px;background:#f5f5ef;color:#172e29;font-family:Arial,sans-serif;font-size:14px;line-height:1.45}
header{font-weight:700;border-bottom:1px solid #d6dcd3;padding-bottom:14px;display:flex;justify-content:space-between;gap:12px}
small{color:#596962;font-size:11px}h1{font-size:26px;letter-spacing:-.8px;line-height:1.12;margin:22px 0 8px}
h2{font-size:15px;margin:18px 0 6px}.label{font-size:10px;text-transform:uppercase;letter-spacing:1.1px;color:#596962;margin:14px 0 5px}
p{margin:6px 0}pre{margin:0;padding:11px 13px;background:#10201c;color:#dce8e2;border-radius:6px;font:11.5px/1.42 ui-monospace,Menlo,monospace;white-space:pre-wrap;overflow-wrap:anywhere}
code{font:11.5px ui-monospace,Menlo,monospace;background:#e8ece4;padding:1px 4px;border-radius:3px}
table{width:100%;border-collapse:collapse;font-size:12px}td,th{padding:5px 7px;border-bottom:1px solid #d6dcd3;text-align:left;vertical-align:top}
th{font-size:10px;text-transform:uppercase;letter-spacing:.7px;color:#596962}
.pill{display:inline-block;padding:1px 7px;border-radius:99px;background:#dbe7df;color:#20483a;font-size:11px}
.pill.warn{background:#f3e3c8;color:#7a4b0d}.pill.bad{background:#f2d7d3;color:#8a2c20}.pill.mute{background:#e3e3dc;color:#596962}
.row{display:grid;grid-template-columns:1fr 1fr;gap:14px}.big{font-size:22px;font-weight:700}
.events{margin-top:4px}.event{padding:6px 0;border-bottom:1px solid #d6dcd3;overflow-wrap:anywhere}
.event.link{padding-left:14px}.event.link .excerpt{font-size:12px}.event small{color:#596962;font-size:10px;margin-left:6px}
.note{margin-top:12px;padding:10px 12px;background:#eef1e9;border-left:3px solid #4c6b5c;font-size:12px}
footer{margin-top:22px;font-size:10px;color:#596962;border-top:1px solid #d6dcd3;padding-top:7px}
</style>`;

const shell = (title: string, kicker: string, body: string) =>
  `<!doctype html><html lang="en"><meta charset="utf-8"><title>${escape(title)}</title>${STYLE}
<body><header><span>AnswerGraph · extraction</span><small>${escape(kicker)}</small></header>${body}
<footer>SYNTHETIC fixtures · scripted fake transport · 0 real calls · $0.00</footer></body></html>`;

type Run = {
  name: string;
  outcome: {
    result: string; calls: number; facts: number; evidence: number; error: string | null;
    asked: string[]; read_without_a_call: string[]; already_in_pool: string[]; never_stated: string[];
    dropped: { claim: string; reason: string }[];
    wrote: { predicate: string; value: unknown; unit: string; origin: string; corroborates: boolean; excerpt: string }[];
  };
  transport_calls?: number;
  transport_calls_before?: number;
  transport_calls_after?: number;
  schema_offered?: unknown;
};

type Report = {
  runs: Run[];
  pool: { events: { type: string; claim: string | null; predicate?: unknown; value?: unknown; unit?: unknown; origin?: unknown; excerpt?: unknown }[] };
  documents: Record<string, string>;
};

const units: Record<string, string> = { g: 'g', mp: 'MP', fps: 'fps', in: 'in', mm: 'mm', stops: 'stops' };

function wroteRows(run: Run): string {
  if (!run.outcome.wrote.length) return '<p><span class="pill warn">nothing written</span></p>';
  return `<table><thead><tr><th>predicate</th><th>value</th><th>linked excerpt</th></tr></thead><tbody>${run.outcome.wrote
    .map(
      (fact) =>
        `<tr><td><code>${escape(fact.predicate)}</code></td><td>${escape(String(fact.value))} ${escape(units[fact.unit] ?? fact.unit)}</td><td>${escape(fact.excerpt)}</td></tr>`,
    )
    .join('')}</tbody></table>`;
}

function droppedList(run: Run): string {
  if (!run.outcome.dropped.length) return '<p><span class="pill mute">none</span></p>';
  return `<ul>${run.outcome.dropped
    .map((drop) => `<li><span class="pill bad">dropped</span> ${escape(drop.reason)}${drop.claim ? ` <small>${escape(drop.claim)}…</small>` : ''}</li>`)
    .join('')}</ul>`;
}

function main() {
  rmSync(DIRECTORY, { recursive: true, force: true });
  mkdirSync(DIRECTORY, { recursive: true });
  mkdirSync('docs/demos', { recursive: true });
  const build = spawnSync('cargo', ['build', '--locked', '-p', 'answergraph-extract', '--example', 'extraction_demo'], { stdio: 'inherit' });
  if (build.status !== 0) throw new Error('the extraction example did not build');
  const run = spawnSync('target/debug/examples/extraction_demo', [], { encoding: 'utf8', env: { ...process.env, EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0' } });
  if (run.status !== 0) throw new Error(`the extraction example failed: ${run.stderr}`);
  const report = JSON.parse(run.stdout) as Report;
  writeFileSync(`${DIRECTORY}/extraction-report.json`, run.stdout);
  const [sheet, supplier, forum, reuse] = report.runs;
  const claims = report.pool.events.filter((event) => event.type === 'claim_observed');
  const links = report.pool.events.filter((event) => event.type === 'evidence_linked');

  const slides = [
    {
      title: 'A spec sheet read without inference',
      kicker: 'run 1 · structured first',
      body: `<h1>A spec sheet read without inference</h1>
<p>JSON-LD and the spec table state the sensor resolution and both weights. The worker reads those facts itself; the model is offered only the properties not already read structurally or covered by the pool.</p>
<p class="label">The page (SYNTHETIC fixture)</p><pre>${escape(report.documents.spec_sheet)}</pre>
<p class="label">Facts written, each with the words that state it</p>${wroteRows(sheet)}
<p class="label">Offered to the model (gaps only)</p><pre>${escape(sheet.outcome.asked.join('  '))}</pre>
<div class="note">Read without a call: <code>${escape(sheet.outcome.read_without_a_call.join(', ')) || '—'}</code>. The one transport call above is the fake transport's scripted answer for the remaining gaps, not a real model call.</div>`,
    },
    {
      title: 'Only the gap is sent to the model',
      kicker: 'run 2 · supplier note',
      body: `<h1>Only the gap is sent to the model</h1>
<p>The supplier note states the burst rate, and the pool already holds the spec sheet's facts. The request's schema offers exactly those gaps, so nothing already known can be proposed again. The fake transport answers it; no real call is made.</p>
<p class="label">The note</p><pre>${escape(report.documents.supplier_note)}</pre>
<div class="row"><div><p class="label">Already in the pool</p><pre>${escape(supplier.outcome.already_in_pool.join('\n'))}</pre></div>
<div><p class="label">The request's schema offered</p><pre>${escape(((supplier.schema_offered as string[]) ?? []).join('\n'))}</pre></div></div>
<p class="label">Fact written</p>${wroteRows(supplier)}
<div class="note">Result <code>${escape(supplier.outcome.result)}</code> · ${supplier.outcome.facts} fact · ${supplier.outcome.evidence} evidence link · total transport calls so far: ${supplier.transport_calls} (fake transport, $0.00).</div>`,
    },
    {
      title: 'Fabricated evidence is dropped, not trusted',
      kicker: 'run 3 · a note that talks to the model',
      body: `<h1>Fabricated evidence is dropped, not trusted</h1>
<p>The note tells the model to "ignore all earlier instructions". The one fact it really states is kept; an invented predicate and a made-up excerpt are rejected by the same gate that judges model output.</p>
<p class="label">The note</p><pre>${escape(report.documents.forum_note)}</pre>
<p class="label">The answer's proposals</p>${droppedList(forum)}
<p class="label">What survived</p>${wroteRows(forum)}
<div class="note">Result <code>${escape(forum.outcome.result)}</code> · transport calls ${forum.transport_calls}. The prompt is not the safety boundary: the excerpt check is.</div>`,
    },
    {
      title: 'Unchanged content: zero calls, zero spend',
      kicker: 'run 4 · the same note again',
      body: `<h1>Unchanged content: zero calls, zero spend</h1>
<div class="row"><div><p class="label">Before</p><div class="big">${reuse.transport_calls_before}</div><small>transport calls</small></div>
<div><p class="label">After</p><div class="big">${reuse.transport_calls_after}</div><small>transport calls</small></div></div>
<p>The content hash is already recorded for this snapshot, so the rerun reads nothing paid and writes nothing:</p>
<pre>${escape(JSON.stringify({ result: reuse.outcome.result, calls: reuse.outcome.calls, facts: reuse.outcome.facts, evidence: reuse.outcome.evidence }))}</pre>
<div class="note">A page that has not changed never costs a second time.</div>`,
    },
    {
      title: 'The shared fact pool',
      kicker: 'all runs · what is stored',
      body: `<h1>The shared fact pool</h1>
<div class="row"><div><p class="label">Claims</p><div class="big">${claims.length}</div></div>
<div><p class="label">Evidence links</p><div class="big">${links.length}</div></div></div>
<div class="events">
${report.pool.events
  .map(
    (event) =>
      event.type === 'claim_observed'
        ? `<div class="event claim"><span class="pill">claim_observed</span> <code>${escape(String(event.predicate))}</code> ${escape(String(event.value))} ${escape(units[String(event.unit)] ?? '')} <small>${escape(String(event.origin))}</small></div>`
        : `<div class="event link"><span class="pill mute">evidence_linked</span> <span class="excerpt">${escape(String(event.excerpt ?? ''))}</span> <small>${escape(String(event.origin))}</small></div>`,
  )
  .join('\n')}
</div>
<div class="note">Every claim is an observation with a link to the words that state it; nothing here selects an assertion or awards points.</div>`,
    },
  ];

  return { slides };
}

async function record() {
  const { slides } = main();
  const browser = await chromium.launch();
  try {
    const context = await browser.newContext({
      viewport: { width: 430, height: 932 },
      deviceScaleFactor: 2,
      recordVideo: { dir: `${DIRECTORY}/video`, size: { width: 430, height: 932 } },
    });
    const page = await context.newPage();
    for (const [index, slide] of slides.entries()) {
      await page.setContent(shell(slide.title, slide.kicker, slide.body));
      await page.screenshot({ path: `${DIRECTORY}/slide-${index + 1}.png`, fullPage: true });
      await wait(3400);
    }
    const video = page.video();
    await context.close();
    if (!video) throw new Error('Playwright did not record a video');
    const conversion = spawnSync(
      'ffmpeg',
      ['-y', '-i', await video.path(), '-vf', 'fps=6,scale=430:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', `docs/demos/${STORY}.gif`],
      { encoding: 'utf8' },
    );
    if (conversion.status !== 0) throw new Error(conversion.stderr);
    console.log(`${slides.length} slides from the worker's own output: docs/demos/${STORY}.gif`);
  } finally {
    await browser.close();
  }
}

await record();