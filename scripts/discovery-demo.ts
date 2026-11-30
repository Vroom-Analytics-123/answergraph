/**
 * Records the functional discovery demos against a real fake-mode Axum server.
 *
 * It starts the server, performs the authenticated requests shown in the recording, renders the
 * actual responses (no invented output), and converts the slides to a GIF:
 *   node scripts/discovery-demo.ts             -> docs/demos/discovery-api.gif
 *   node scripts/discovery-demo.ts --research  -> docs/demos/discovery-research.gif
 *   node scripts/discovery-demo.ts --local     -> docs/demos/discovery-local.gif
 * Fake mode serves only recorded synthetic fixtures and never calls Ember or the network.
 */
import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { setTimeout as wait } from 'node:timers/promises';

const PORT = 4317;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const TOKEN = 'discovery-demo-operator';
const DIRECTORY = '.amp/in/artifacts/discovery';
const RESEARCH = process.argv.includes('--research');
const LOCAL = process.argv.includes('--local');
const VACUUM = 'cordless vacuum for pet hair under $300';
const NAMED = 'dyson v15 detect vs shark stratos cordless vacuum';
const ROBOT = 'robot vacuum under $400 for pet hair';
const NO_SNIPPET = 'cordless vacuum with no usable snippets';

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

const FOOTER = LOCAL
  ? 'Synthetic fake-mode demo · 0 Ember calls · $0.00 · location sent only in the transient search query · nothing stored'
  : 'Synthetic fake-mode demo · 0 Ember calls · $0.00 · no paid searches · location never sent';

const shell = (title: string, kicker: string, body: string) => `<!doctype html><html lang="en"><meta charset="utf-8"><title>${escape(title)}</title>${STYLE}
<body><header><span>AnswerGraph · discovery API</span><small>${escape(kicker)}</small></header>${body}
<footer>${FOOTER}</footer></body></html>`;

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

async function planSlides() {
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

  return [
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
}

async function researchSlides() {
  const created = await request('POST', '/api/explore/plan', { query: VACUUM, idempotency_key: 'demo-research' });
  const id = created.body.exploration_id;
  const anonymous = await request('POST', `/api/explore/${id}/research`, {}, false);
  const first = await request('POST', `/api/explore/${id}/research`, {});
  const replay = await request('POST', `/api/explore/${id}/research`, {});
  const saved = await request('GET', `/api/explore/${id}/research`);
  const trace = await request('GET', '/api/trace');
  const named = await request('POST', '/api/explore/plan', { query: NAMED });
  const partial = await request('POST', `/api/explore/${named.body.exploration_id}/research`, {});
  const robot = await request('POST', '/api/explore/plan', { query: ROBOT });
  const failed = await request('POST', `/api/explore/${robot.body.exploration_id}/research`, {});
  const missing = await request('GET', `/api/explore/${robot.body.exploration_id}/research`);
  if (created.status !== 200 || first.status !== 200 || replay.status !== 200 || saved.status !== 200) {
    throw new Error(`unexpected research demo response: ${JSON.stringify({ created, first, replay, saved })}`);
  }

  const queryTable = (body: any) => `<table><thead><tr><th>Query</th><th>Kind</th><th>Outcome</th><th>Returned</th></tr></thead><tbody>
${body.queries.map((query: any) => `<tr><td>${escape(query.query)}</td><td>${escape(query.kind)}</td><td><span class="pill ${query.outcome === 'ok' ? '' : 'bad'}">${escape(query.outcome)}</span></td><td>${query.returned}</td></tr>`).join('')}
</tbody></table>`;
  const leadTable = (body: any) => `<table><thead><tr><th>Kind</th><th>Lead</th><th>Receipt time</th><th>Status</th></tr></thead><tbody>
${body.sources.map((source: any) => `<tr><td>${escape(source.kind)}</td><td><strong>${escape(source.title)}</strong><br><small>${escape(source.url.length > 74 ? `${source.url.slice(0, 71)}...` : source.url)}</small></td><td>${escape(source.observed_at)}</td><td><span class="pill">unverified</span></td></tr>`).join('')}
</tbody></table>`;

  return [
    {
      title: 'A saved plan becomes bounded web discovery',
      kicker: 'POST /api/explore/{id}/research · operator authorized',
      body: `<h1>A saved plan becomes bounded web discovery</h1>
<div class="row"><div><p class="label">Request</p><pre>${json({ method: 'POST', path: `/api/explore/${id}/research`, body: {} })}</pre></div>
<div><p class="label">Result</p><pre>${json({ status: first.body.status, synthetic: first.body.synthetic, research_version: first.body.research_version, search_requests: first.body.search_requests, source_leads: first.body.sources.length })}</pre></div></div>
${queryTable(first.body)}
<div class="note">Two free searches: one explicit category query for “${escape(created.body.plan.category.label)} Wikipedia” and one product-evidence query from the plan. No Ember call and no location are used.</div>`,
    },
    {
      title: 'Research inherits the operator gate',
      kicker: 'security',
      body: `<h1>Research inherits the operator gate</h1>
<div class="row"><div><p class="label">No token</p><pre>${json(anonymous)}</pre></div>
<div><p class="label">Authorized</p><pre>${json({ status: first.status, exploration_id: first.body.exploration_id, research_status: first.body.status })}</pre></div></div>
<div class="note">POST and GET research both require the operator credential, as does the MCP <code>research_exploration</code> tool. A production snapshot without a credential refuses them.</div>`,
    },
    {
      title: 'Five leads, each explicitly unverified',
      kicker: 'sources · unverified discovery snippets',
      body: `<h1>Five leads, each explicitly unverified</h1>
${leadTable(first.body)}
<div class="note">Category leads are reserved first, then product leads fill the five-lead budget. Every lead carries its query, URL, receipt time and <code>unverified: true</code>. Nothing here is an accepted specification, price or stock guarantee.</div>`,
    },
    {
      title: 'A lead is a snippet, not a verified fact',
      kicker: 'excerpt · receipt time',
      body: `<h1>A lead is a snippet, not a verified fact</h1>
<p class="label">One category lead as returned</p><pre>${json(first.body.sources[0])}</pre>
<p class="label">One product lead excerpt</p><pre>${json({ title: first.body.sources[2]?.title, excerpt: first.body.sources[2]?.excerpt, observed_at: first.body.sources[2]?.observed_at })}</pre>
<div class="note"><code>observed_at</code> is when the search answered, not the page's own date. A snippet can suggest where to look; it cannot confirm a specification, price or availability.</div>`,
    },
    {
      title: 'Replay persists the acquisition and spends nothing',
      kicker: 'idempotent · no new searches',
      body: `<h1>Replay persists the acquisition and spends nothing</h1>
<div class="row"><div><p class="label">Repeat the same research</p><pre>${json({ status: replay.status, replayed: replay.body.replayed, search_requests: replay.body.search_requests, same_leads: JSON.stringify(replay.body.sources) === JSON.stringify(first.body.sources) })}</pre></div>
<div><p class="label">Read the saved research</p><pre>${json({ status: saved.status, replayed: saved.body.replayed, search_requests: saved.body.search_requests, same_leads: JSON.stringify(saved.body.sources) === JSON.stringify(first.body.sources) })}</pre></div></div>
<p class="label">Operator trace</p><pre>${json({ model_calls: trace.body.calls.length, trace_ids: trace.body.calls.map((call: any) => call.trace_id) })}</pre>
<div class="note">The acquisition is stored once on the exploration stream. Replays and reads run no searches and no model calls; the trace still shows only the plan's single model request.</div>`,
    },
    {
      title: 'Partial failure is visible, not hidden',
      kicker: 'named-model plan · rate-limited product search',
      body: `<h1>Partial failure is visible, not hidden</h1>
${queryTable(partial.body)}
${leadTable(partial.body)}
<div class="note">Status is <code>${escape(partial.body.status)}</code>: the category query succeeded and the product query was rate limited. The failed query is listed with a stable error kind, and the successful category leads are still available and unverified.</div>`,
    },
    {
      title: 'When every search fails, nothing is invented',
      kicker: 'fail closed',
      body: `<h1>When every search fails, nothing is invented</h1>
<div class="row"><div><p class="label">Research response</p><pre>${json(failed)}</pre></div>
<div><p class="label">Saved research afterwards</p><pre>${json({ status: missing.status, body: missing.body })}</pre></div></div>
<div class="note">Both free searches were rate limited, so the endpoint returned <code>502 search_failed</code> and persisted nothing. No empty lead set pretends to be a successful acquisition.</div>`,
    },
  ];
}

async function localSlides() {
  const created = await request('POST', '/api/explore/plan', { query: VACUUM, idempotency_key: 'demo-local' });
  const id = created.body.exploration_id;
  const body = { city: 'Oakland', postcode: '94612', country: 'US', consent: true };
  const first = await request('POST', `/api/explore/${id}/local-offers`, body);
  const second = await request('POST', `/api/explore/${id}/local-offers`, body);
  const read = await request('GET', `/api/explore/${id}/local-offers`);
  const saved = await request('GET', `/api/explore/${id}`);
  const trace = await request('GET', '/api/trace');
  const consent = await request('POST', `/api/explore/${id}/local-offers`, { ...body, consent: false });
  const street = await request('POST', `/api/explore/${id}/local-offers`, { ...body, city: '123 Main Street' });
  const gps = await request('POST', `/api/explore/${id}/local-offers`, { ...body, postcode: '37.8044,-122.2712' });
  const emptyPlan = await request('POST', '/api/explore/plan', { query: NO_SNIPPET });
  const empty = await request('POST', `/api/explore/${emptyPlan.body.exploration_id}/local-offers`, body);
  const robotPlan = await request('POST', '/api/explore/plan', { query: ROBOT });
  const limited = await request('POST', `/api/explore/${robotPlan.body.exploration_id}/local-offers`, body);
  if (
    created.status !== 200 ||
    first.status !== 200 ||
    second.status !== 200 ||
    read.status !== 405 ||
    consent.status !== 422 ||
    street.status !== 422 ||
    gps.status !== 422 ||
    empty.status !== 200 ||
    limited.status !== 502
  ) {
    throw new Error(`unexpected local demo response: ${JSON.stringify({ created, first, second, read, consent, street, gps, empty, limited })}`);
  }

  const leadTable = (reply: any) => `<table><thead><tr><th>Retailer lead</th><th>URL</th><th>Price</th><th>Status</th></tr></thead><tbody>
${reply.body.sources.map((source: any) => `<tr><td><strong>${escape(source.title)}</strong><br><small>${escape(source.excerpt.slice(0, 128))}${source.excerpt.length > 128 ? '...' : ''}</small></td><td>${escape(source.url.length > 46 ? `${source.url.slice(0, 43)}...` : source.url)}</td><td>${source.price_cents != null ? `${(source.price_cents / 100).toFixed(2)} ${escape(source.currency)}` : '<span class="pill warn">price omitted</span>'}</td><td><span class="pill">unverified</span></td></tr>`).join('')}
</tbody></table>`;
  const priceTable = (reply: any) => `<table><thead><tr><th>Retailer lead</th><th>price_cents</th><th>currency</th></tr></thead><tbody>
${reply.body.sources.map((source: any) => `<tr><td>${escape(source.title)}</td><td>${source.price_cents ?? '<span class="pill warn">absent</span>'}</td><td>${source.currency ?? '—'}</td></tr>`).join('')}
</tbody></table>`;
  const sameUrls = JSON.stringify(second.body.sources.map((source: any) => source.url)) === JSON.stringify(first.body.sources.map((source: any) => source.url));
  const freshReceipt = first.body.sources[0]?.observed_at !== second.body.sources[0]?.observed_at;

  return [
    {
      title: 'An explicit local search: one free request',
      kicker: 'POST /api/explore/{id}/local-offers · operator authorized',
      body: `<h1>An explicit local search: one free request</h1>
<div class="row"><div><p class="label">Request</p><pre>${json({ method: 'POST', path: `/api/explore/${id}/local-offers`, body })}</pre></div>
<div><p class="label">Result</p><pre>${json({ status: first.body.status, synthetic: first.body.synthetic, search_requests: first.body.search_requests, source_leads: first.body.sources.length })}</pre></div></div>
${leadTable(first)}
<div class="note">One free search, no Ember call. The location appears only in this transient request and its outbound query; it is not echoed in the response and nothing is stored.</div>`,
    },
    {
      title: 'Consent and coarse location are hard gates',
      kicker: 'consent · city/postcode · country',
      body: `<h1>Consent and coarse location are hard gates</h1>
<div class="row"><div><p class="label">consent: false</p><pre>${json(consent)}</pre></div>
<div><p class="label">street address in city</p><pre>${json(street)}</pre></div></div>
<p class="label">GPS pair in postcode</p><pre>${json(gps)}</pre>
<div class="note">The caller must opt in explicitly. A city may not contain digits and a postcode may not contain GPS separators, so a street address or coordinate pair is refused before any search. Country is a two-letter ISO code.</div>`,
    },
    {
      title: 'A price appears only when the snippet is unambiguous',
      kicker: 'price_cents · currency · never stock',
      body: `<h1>A price appears only when the snippet is unambiguous</h1>
${priceTable(first)}
<div class="note">The first two snippets state explicit USD prices and the last an explicit CAD price, so they carry <code>price_cents</code> and <code>currency</code>. The range and the recurring monthly plan omit the fields instead of guessing. Variants are not inferred, and no field claims stock, availability or a confirmed current price.</div>`,
    },
    {
      title: 'Nothing is stored, traced or replayed',
      kicker: 'no event · no trace row · no GET replay',
      body: `<h1>Nothing is stored, traced or replayed</h1>
<div class="row"><div><p class="label">Repeat the same POST</p><pre>${json({ status: second.status, search_requests: second.body.search_requests, same_urls: sameUrls, fresh_receipt_time: freshReceipt })}</pre></div>
<div><p class="label">GET the same path</p><pre>${json({ status: read.status, body: read.body })}</pre></div></div>
<div class="row"><div><p class="label">Saved plan afterwards</p><pre>${json({ local_offers: saved.body.local_offers })}</pre></div>
<div><p class="label">Operator trace</p><pre>${json({ model_calls: trace.body.calls.length })}</pre></div></div>
<div class="note">A repeat runs another free search rather than replaying a stored one. There is no GET route and no local event. The trace shows only the plan's model call; the local search writes no trace row and logs no location.</div>`,
    },
    {
      title: 'No usable retailer snippet is an empty result',
      kicker: 'empty · nothing invented',
      body: `<h1>No usable retailer snippet is an empty result</h1>
<p class="label">Result</p><pre>${json(empty.body)}</pre>
<div class="note">The search succeeded but returned only unusable snippets, so <code>status</code> is <code>empty</code> with <code>sources: []</code>. No placeholder offer or price is invented.</div>`,
    },
    {
      title: 'Rate limits are visible, not hidden',
      kicker: '502 · stable error kind',
      body: `<h1>Rate limits are visible, not hidden</h1>
<div class="row"><div><p class="label">Result</p><pre>${json(limited)}</pre></div>
<div><p class="label">What the caller gets</p><pre>${json({ status: limited.status, error: limited.body.error, kind: limited.body.kind, synthetic: limited.body.synthetic, search_requests: limited.body.search_requests })}</pre></div></div>
<div class="note">The free search was rate limited, so the endpoint returns <code>502 local_search_failed</code> with a stable kind and no provider text. No lead, price or offer is fabricated to fill the gap.</div>`,
    },
  ];
}

async function main() {
  rmSync(DIRECTORY, { recursive: true, force: true });
  mkdirSync(DIRECTORY, { recursive: true });
  mkdirSync('docs/demos', { recursive: true });
  const output = RESEARCH
    ? 'docs/demos/discovery-research.gif'
    : LOCAL
      ? 'docs/demos/discovery-local.gif'
      : 'docs/demos/discovery-api.gif';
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
    const slides = RESEARCH
      ? await researchSlides()
      : LOCAL
        ? await localSlides()
        : await planSlides();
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
        ['-y', '-i', await video.path(), '-vf', 'fps=5,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', output],
        { encoding: 'utf8' },
      );
      if (conversion.status !== 0) throw new Error(conversion.stderr);
      console.log(`Recorded ${slides.length} slides from real fake-mode responses: ${output}`);
    } finally {
      await browser.close();
    }
  } finally {
    server.kill('SIGINT');
  }
}

await main();
