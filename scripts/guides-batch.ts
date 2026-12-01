/**
 * Creates a batch of saved guides, and has Ember check the claims in each one.
 *
 * This is the "more guides" switch: one approved live run plans an intent with Ember, retrieves its
 * sources, saves the guide, then asks Ember to examine a claim inside it. It refuses to start
 * against fixtures, refuses without the live gates, and stops when the budget ceiling is reached.
 *
 * Usage:
 *   BASE_URL=http://127.0.0.1:8080 OPERATOR_TOKEN=… EMBER_MODE=live ALLOW_LIVE_EMBER=1 \
 *   EMBER_BUCKET=guide EMBER_TOTAL_CEILING=10 EMBER_API_KEY=… \
 *   node scripts/guides-batch.ts
 *
 * Flags:
 *   --dry-run            print the exact request sequence, send nothing
 *   --intents=a;b;c      override the intent list (default: the camera intents below)
 *   --limit=3            stop after N guides
 */
import { setTimeout as wait } from 'node:timers/promises';

// Same .env the dev server reads, so one file configures both halves of a live run.
if (typeof process.loadEnvFile === 'function') {
  try { process.loadEnvFile('.env'); } catch { /* no .env: the shell supplies the variables */ }
}

export type Client = { post: (path: string, body: unknown) => Promise<Response>; get: (path: string) => Promise<Response> };

/** Real intents, not fixture keys: each one is planned, sourced and saved on its own. */
export const DEFAULT_INTENTS = [
  'camera for travel, light and small',
  'camera for photos, image quality',
  'camera for travel video, video quality',
  'camera for low light, stabilization matter',
  'camera under $1000 for photos, image quality',
  'camera under $1500 for video, lightweight',
  'camera for a beginner, photo detail',
  'camera for hiking, light and small',
];

/** One guide: plan, sources, saved guide, then Ember's examination of one of its claims. */
export async function buildOne(client: Client, intent: string, spent: () => Promise<number>, ceiling: number) {
  const planned = await client.post('/api/explore/plan', { query: intent });
  if (!planned.ok) return { intent, stage: 'plan', ok: false, detail: await planned.text() };
  const plan = await planned.json();
  const id = plan.exploration_id ?? plan.exploration?.exploration_id;
  if (!id) return { intent, stage: 'plan', ok: false, detail: 'no exploration id' };

  const researched = await client.post(`/api/explore/${encodeURIComponent(id)}/research`, {});
  const research = researched.ok ? await researched.json() : null;

  const built = await client.post('/api/build_guide', {
    intent,
    answers: [],
    skipped: ['budget'],
    idempotency_key: crypto.randomUUID(),
  });
  if (!built.ok) return { intent, stage: 'build', ok: false, detail: await built.text() };
  const guide = await built.json();
  const guideId = guide.guide?.guide_id;
  if (!guideId) return { intent, stage: 'build', ok: false, detail: JSON.stringify(guide.resolution ?? guide) };

  // Ember examines a claim the guide actually records; no claim is invented for the demo.
  const candidate = guide.view?.ranking?.candidates?.[0]?.subject_id;
  let claim: string | null = null;
  if (candidate) {
    const explained = await client.get(`/api/explain_claim/${encodeURIComponent(guideId)}/${encodeURIComponent(candidate)}`);
    claim = explained.ok ? (await explained.json()).decision ?? 'explained' : 'unavailable';
  }

  return {
    intent,
    stage: 'done',
    ok: true,
    guideId,
    products: plan.plan?.products?.length ?? 0,
    sources: research?.sources?.length ?? 0,
    claim,
    spend: await spent(),
    ceiling,
  };
}

/** Runs the batch in order, stopping the moment spend reaches the ceiling. */
export async function runBatch(options: {
  client: Client;
  intents: string[];
  ceiling: number;
  spent: () => Promise<number>;
  log?: (line: string) => void;
}) {
  const log = options.log ?? ((line: string) => console.log(line));
  const results: Awaited<ReturnType<typeof buildOne>>[] = [];
  for (const intent of options.intents) {
    const before = await options.spent();
    if (before >= options.ceiling) {
      log(`stopped before "${intent}": $${before.toFixed(4)} of $${options.ceiling} spent`);
      break;
    }
    const result = await buildOne(options.client, intent, options.spent, options.ceiling);
    results.push(result);
    log(
      result.ok
        ? `ok   ${result.products} products · ${result.sources} sources · guide ${result.guideId} · claim ${result.claim} · $${(result.spend ?? 0).toFixed(4)}`
        : `fail ${result.stage}: ${String(result.detail).slice(0, 160)} · ${intent}`,
    );
  }
  return results;
}

/** The live run needs the same three gates the client enforces, plus a key and a ceiling. */
export function gateProblems(env: Record<string, string | undefined>) {
  const problems: string[] = [];
  if (env.EMBER_MODE !== 'live') problems.push('EMBER_MODE=live is required for a billable run');
  if (env.ALLOW_LIVE_EMBER !== '1') problems.push('ALLOW_LIVE_EMBER=1 is required');
  if (!env.EMBER_BUCKET) problems.push('EMBER_BUCKET is required');
  if (!env.EMBER_API_KEY && !env.MODEL_API_KEY) problems.push('EMBER_API_KEY is required');
  if (!env.EMBER_TOTAL_CEILING) problems.push('EMBER_TOTAL_CEILING is required');
  if (!env.OPERATOR_TOKEN) problems.push('OPERATOR_TOKEN is required to sign in');
  return problems;
}

async function main() {
  const args = process.argv.slice(2);
  const dryRun = args.includes('--dry-run');
  const intentsArg = args.find(arg => arg.startsWith('--intents='));
  const limitArg = args.find(arg => arg.startsWith('--limit='));
  const chosen = intentsArg ? intentsArg.slice('--intents='.length).split(';') : DEFAULT_INTENTS;
  const limit = limitArg ? Number(limitArg.slice('--limit='.length)) : chosen.length;
  const intents = chosen
    .map(intent => intent.trim())
    .filter(Boolean)
    .slice(0, Number.isFinite(limit) ? limit : chosen.length);
  const origin = process.env.BASE_URL ?? 'http://127.0.0.1:8080';

  if (dryRun) {
    console.log(`Dry run against ${origin}: ${intents.length} guides, no request sent.`);
    for (const intent of intents) console.log(`  1 plan "${intent}" → 2 sources → 3 save guide → 4 Ember checks a claim`);
    return;
  }

  const problems = gateProblems(process.env);
  if (problems.length > 0) {
    console.error(`Refusing to run a billable batch:\n  - ${problems.join('\n  - ')}`);
    process.exitCode = 2;
    return;
  }

  let cookie = '';
  const client: Client = {
    post: (path, body) =>
      fetch(`${origin}${path}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', ...(cookie ? { cookie } : {}) },
        body: JSON.stringify(body),
      }),
    get: path => fetch(`${origin}${path}`, { headers: cookie ? { cookie } : {} }),
  };
  const signed = await client.post('/api/operator/sign-in', { token: process.env.OPERATOR_TOKEN });
  if (!signed.ok) throw new Error(`operator sign-in failed: ${signed.status}`);
  cookie = signed.headers.get('set-cookie')?.split(';')[0] ?? '';
  if (!cookie) throw new Error('operator sign-in set no cookie');

  const status = await (await client.get('/api/research/status')).json();
  if (status.mode !== 'live') throw new Error(`this server runs "${status.mode}", not live: refusing to build guides from fixtures`);

  const traceOf = async () => {
    const view = await (await client.get('/trace')).json();
    const spent = Number(view.totals?.spent_usd ?? view.spent_usd ?? 0);
    return Number.isFinite(spent) ? spent : 0;
  };
  const ceiling = Math.min(Number(process.env.EMBER_TOTAL_CEILING), 10);

  console.log(`Live batch: ${intents.length} guides, ceiling $${ceiling}, starting spend $${(await traceOf()).toFixed(4)}`);
  const results = await runBatch({ client, intents, ceiling, spent: traceOf });
  const created = results.filter(result => result.ok).length;
  console.log(`\n${created}/${intents.length} guides saved · spend $${(await traceOf()).toFixed(4)} of $${ceiling}`);
  if (created < intents.length) process.exitCode = 1;
  await wait(0);
}

if (process.argv[1]?.endsWith('guides-batch.ts')) await main();
