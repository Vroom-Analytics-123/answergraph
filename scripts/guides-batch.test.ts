/**
 * The batch factory is only trusted because a stub proves what it sends: plan, sources, save,
 * then Ember checking a claim — and that it stops at the ceiling.
 */
import assert from 'node:assert/strict';
import test from 'node:test';
import { createServer } from 'node:http';
import { buildOne, gateProblems, runBatch, type Client } from './guides-batch.ts';

type Seen = { method: string; path: string; body: string };

/** A stub that answers like the API and records every request, so the sequence is checkable. */
async function stub(handlers: { plan?: object; research?: object; build?: object; explain?: object; spent?: number }) {
  const seen: Seen[] = [];
  const server = createServer((request, response) => {
    let body = '';
    request.on('data', chunk => { body += chunk; });
    request.on('end', () => {
      const path = request.url ?? '';
      seen.push({ method: request.method ?? '', path, body });
      const answer = (payload: unknown, status = 200) => {
        response.writeHead(status, { 'content-type': 'application/json' });
        response.end(JSON.stringify(payload));
      };
      if (path === '/api/explore/plan') return answer(handlers.plan ?? { exploration_id: 'exp-1', plan: { products: [{ title: 'A' }, { title: 'B' }] } });
      if (path.endsWith('/research')) return answer(handlers.research ?? { sources: [{ url: 'https://example.com/a' }, { url: 'https://example.com/b' }, { url: 'https://example.com/c' }] });
      if (path === '/api/build_guide') return answer(handlers.build ?? { guide: { guide_id: 'camera-live-1' }, view: { ranking: { candidates: [{ subject_id: 'fujifilm-x-t5-body' }] } } });
      if (path.startsWith('/api/explain_claim/')) return answer(handlers.explain ?? { decision: 'supported' });
      if (path === '/trace') return answer({ totals: { spent_usd: handlers.spent ?? 0 } });
      return answer({ error: 'unexpected path' }, 404);
    });
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as { port: number };
  const origin = `http://127.0.0.1:${port}`;
  const client: Client = {
    post: (path, body) => fetch(`${origin}${path}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) }),
    get: path => fetch(`${origin}${path}`),
  };
  return { client, seen, close: () => new Promise<void>(resolve => server.close(() => resolve())) };
}

test('one guide is planned, sourced, saved, then checked by Ember', async () => {
  const server = await stub({});
  try {
    const result = await buildOne(server.client, 'camera for travel, light and small', async () => 0.42, 10);
    assert.equal(result.ok, true);
    assert.equal(result.guideId, 'camera-live-1');
    assert.equal(result.products, 2);
    assert.equal(result.sources, 3);
    assert.equal(result.claim, 'supported');

    // The order is the product's own story: ember plan → exa sources → guide → ember check.
    assert.deepEqual(server.seen.map(entry => `${entry.method} ${entry.path}`), [
      'POST /api/explore/plan',
      'POST /api/explore/exp-1/research',
      'POST /api/build_guide',
      'GET /api/explain_claim/camera-live-1/fujifilm-x-t5-body',
    ]);

    // The intent travels as written, and the build carries the answers it was given, not a script.
    const plan = JSON.parse(server.seen[0].body);
    assert.equal(plan.query, 'camera for travel, light and small');
    const build = JSON.parse(server.seen[2].body);
    assert.equal(build.intent, 'camera for travel, light and small');
    assert.deepEqual(build.answers, []);
    assert.deepEqual(build.skipped, ['budget']);
    assert.equal(typeof build.idempotency_key, 'string');
    assert.ok(build.idempotency_key.length > 10);
  } finally {
    await server.close();
  }
});

test('a failed plan is reported, not retried into invented data', async () => {
  const server = await stub({});
  const failing: Client = {
    post: (path, body) => (path === '/api/explore/plan' ? Promise.resolve(new Response('{"error":"upstream_unavailable"}', { status: 502 })) : server.client.post(path, body)),
    get: path => server.client.get(path),
  };
  try {
    const result = await buildOne(failing, 'camera for travel', async () => 0, 10);
    assert.equal(result.ok, false);
    assert.equal(result.stage, 'plan');
    // Nothing after the refusal: no research, no guide.
    assert.deepEqual(server.seen, []);
  } finally {
    await server.close();
  }
});

test('the batch stops as soon as the ceiling is reached', async () => {
  const server = await stub({});
  const lines: string[] = [];
  let spend = 0;
  try {
    const results = await runBatch({
      client: server.client,
      intents: ['camera one', 'camera two', 'camera three'],
      ceiling: 1,
      spent: async () => spend,
      // The first guide is enough to blow past the ceiling, so the second never starts.
      log: line => { lines.push(line); spend = 1.5; },
    });
    // First guide passes at $0, then the ceiling is hit before the second starts.
    assert.equal(results.length, 1);
    assert.equal(server.seen.filter(entry => entry.path === '/api/explore/plan').length, 1);
    assert.match(lines.at(-1) ?? '', /stopped before "camera two"/);
  } finally {
    await server.close();
  }
});

test('a billable run refuses without the live gates', async () => {
  const missing = gateProblems({});
  assert.equal(missing.length, 6);
  assert.ok(missing.some(problem => problem.includes('EMBER_MODE')));
  assert.ok(missing.some(problem => problem.includes('OPERATOR_TOKEN')));

  assert.deepEqual(
    gateProblems({
      EMBER_MODE: 'live',
      ALLOW_LIVE_EMBER: '1',
      EMBER_BUCKET: 'guide',
      EMBER_API_KEY: 'k',
      EMBER_TOTAL_CEILING: '10',
      OPERATOR_TOKEN: 't',
    }),
    [],
  );
  // A fixture run is never billable, even with every other gate set.
  assert.ok(gateProblems({ EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '1', EMBER_BUCKET: 'guide', EMBER_API_KEY: 'k', EMBER_TOTAL_CEILING: '10', OPERATOR_TOKEN: 't' }).some(problem => problem.includes('EMBER_MODE')));
});
