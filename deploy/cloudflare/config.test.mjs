import assert from 'node:assert/strict';
import { readFileSync, existsSync, mkdtempSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const config = JSON.parse(read('./wrangler.json'));

test('native Container API config links the image, namespace and SQLite class', () => {
  const [container] = config.containers;
  assert.equal(container.scheduling_policy, 'durable_object');
  assert.equal(container.class_name, config.durable_objects.bindings[0].class_name);
  assert.deepEqual(config.exports[container.class_name], { type: 'durable-object', storage: 'sqlite' });
  assert(!('migrations' in config));
  assert(!('max_instances' in container), 'Unsupported by durable_object scheduling policy');
  assert(existsSync(new URL(container.images.base.dockerfile, new URL('./wrangler.json', import.meta.url))));
  assert.equal(container.images.base.build_context, '../..');
  assert(existsSync(new URL(config.main, import.meta.url)));
});

test('image includes only explicit snapshot, no operational ledger or credentials', () => {
  const docker = read('../../Dockerfile');
  const ignore = read('../../.dockerignore').split('\n').filter(line => line && !line.startsWith('#'));
  assert.equal(ignore[0], '**');
  assert(ignore.includes('!deploy/cloudflare/snapshot/guides.db'));
  assert(!ignore.some(line => line.startsWith('!data')));
  assert.match(docker, /COPY --chown=answergraph:answergraph deploy\/cloudflare\/snapshot\/guides.db \/app\/seed\/guides.db/);
  assert(ignore.includes('!deploy/fly/entrypoint.sh'), 'volume initialization must enter the image');
  assert.match(docker, /ENTRYPOINT \["\/usr\/local\/bin\/entrypoint.sh"\]/);
  const entrypoint = read('../fly/entrypoint.sh');
  assert.match(entrypoint, /if \[ ! -f "\$data\/guides.db" \]/, 'an existing volume must not be reseeded');
  assert.match(entrypoint, /cp \/app\/seed\/guides.db "\$data\/guides.db"/);
  assert.match(entrypoint, /exec setpriv --reuid=10001 --regid=10001 --init-groups/);
  // Without the automatic JSX runtime the built SPA throws "React is not defined" at load.
  assert(ignore.includes('!tsconfig.json'), 'the web stage reads tsconfig.json from the build context');
  assert.match(docker, /^COPY tsconfig\.json tsconfig\.json$/m);
  assert(!/^COPY .*trace\.db/m.test(docker));
  assert(!/OPERATOR_TOKEN|EMBER_API_KEY|MODEL_API_KEY|CLOUDFLARE_API_TOKEN/.test(docker));
  assert.match(docker, /EMBER_MODE=live ALLOW_LIVE_EMBER=0 TRACE_DB=\/app\/data\/trace.db/);
  assert(!/^COPY \. /m.test(docker));
});

test('third-party notices are served by the production build and copied into the image', t => {
  const root = new URL('../../', import.meta.url);
  const source = readFileSync(new URL('web/public/third-party-notices.txt', root));
  const out = mkdtempSync(join(tmpdir(), 'answergraph-notices-'));
  // Clean the build output whether the assertions below pass or fail.
  t.after(() => rmSync(out, { recursive: true, force: true }));
  // Run the real production build: a build that drops the notice must fail here, not only in review.
  const build = spawnSync(process.execPath,
    ['node_modules/vite/bin/vite.js', 'build', 'web', '--outDir', out, '--emptyOutDir', '--logLevel', 'error'],
    { cwd: root, encoding: 'utf8' });
  assert.equal(build.status, 0, build.stderr);
  assert(source.equals(readFileSync(join(out, 'third-party-notices.txt'))),
    'the production build must copy the notice verbatim');

  const docker = read('../../Dockerfile');
  const ignore = read('../../.dockerignore').split('\n').filter(line => line && !line.startsWith('#'));
  assert(ignore.includes('!web/public/third-party-notices.txt'), 'the notice must be in the build context');
  assert.match(docker, /^COPY web\/public web\/public$/m);
  assert.match(docker, /^COPY --from=web \/build\/web\/dist\/third-party-notices\.txt \/app\/THIRD_PARTY_NOTICES\.md$/m);

  const notice = source.toString('utf8');
  assert.match(notice, /^# Third-party notices$/m);
  for (const marker of ['react-dom', 'SQLite', 'alloc-stdlib', 'Unicode-3.0', 'No public container image is published or authorized']) {
    assert(notice.includes(marker), `notice is missing ${marker}`);
  }
});

// This checks our proxy logic, not the Cloudflare runtime or Docker integration.
const source = read('./worker.js').replace("import { DurableObject } from 'cloudflare:workers';",
  'class DurableObject { constructor(ctx, env) { this.ctx = ctx; this.env = env; } }');
const { AnswerGraph, default: worker } = await import(`data:text/javascript;base64,${Buffer.from(source).toString('base64')}`);

test('proxy shares startup, disables egress and never forwards secrets from Worker env', async () => {
  const starts = [], forwarded = [], timeouts = [];
  const container = {
    running: false, images: { base: 'digest-pinned-image' },
    start(options) { starts.push(options); this.running = true; },
    async setInactivityTimeout(ms) { timeouts.push(ms); },
    getTcpPort(port) {
      assert.equal(port, 3000);
      return { async fetch(request) {
        if (typeof request === 'string') return new Response('{}');
        forwarded.push(request);
        return new Response(await request.text());
      } };
    },
  };
  const instance = new AnswerGraph({ container }, { OPERATOR_TOKEN: 'must-not-pass', EMBER_API_KEY: 'must-not-pass' });
  const responses = await Promise.all([1, 2].map(n => instance.fetch(new Request(`https://public.example/mcp?q=${n}`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}',
  }))));
  assert.equal(starts.length, 1);
  assert.equal(starts[0].enableInternet, false);
  assert.equal(starts[0].instance, 'lite');
  assert.equal(starts[0].env.ALLOW_LIVE_EMBER, '0');
  assert.equal(starts[0].env.EMBER_MODE, 'live');
  assert(!('OPERATOR_TOKEN' in starts[0].env));
  assert(!('EMBER_API_KEY' in starts[0].env));
  assert(timeouts.every(ms => ms === 300000));
  assert.equal(forwarded[0].url, 'http://container/mcp?q=1');
  assert.equal(forwarded[0].method, 'POST');
  assert.equal(await responses[0].text(), '{}');
  assert.equal(forwarded.length, 2);
});

test('routing is singleton and a failed startup returns retryable 503', async () => {
  const request = new Request('https://public.example/g/arbitrary-id');
  await worker.fetch(request, { ANSWERGRAPH: { getByName(name) {
    assert.equal(name, 'public-guides');
    return { fetch: async value => { assert.equal(value, request); return new Response('ok'); } };
  } } });
  const instance = new AnswerGraph({ container: { running: false, images: { base: 'image' }, start() { throw new Error('failure'); } } }, {});
  const response = await instance.fetch(request);
  assert.equal(response.status, 503);
  assert.equal(response.headers.get('Retry-After'), '5');
  assert.equal(instance.starting, undefined);
});
