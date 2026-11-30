import { DurableObject } from 'cloudflare:workers';

const IDLE_MS = 5 * 60 * 1000;

export class AnswerGraph extends DurableObject {
  starting;

  constructor(ctx, env) {
    super(ctx, env);
    if (ctx.container.running) {
      void ctx.blockConcurrencyWhile(() => ctx.container.setInactivityTimeout(IDLE_MS));
    }
  }

  async fetch(request) {
    try {
      this.starting ??= this.ready().finally(() => { this.starting = undefined; });
      await this.starting;
      const url = new URL(request.url);
      url.protocol = 'http:';
      url.host = 'container';
      const forwarded = new Request(url, request);
      forwarded.headers.delete('host');
      return await this.ctx.container.getTcpPort(3000).fetch(forwarded);
    } catch {
      return new Response('AnswerGraph is starting or unavailable. Please retry.', {
        status: 503, headers: { 'Retry-After': '5' },
      });
    }
  }

  async ready() {
    const container = this.ctx.container;
    if (!container.running) {
      container.start({
        image: container.images.base,
        instance: 'lite',
        enableInternet: false,
        env: {
          BIND_ADDRESS: '0.0.0.0', PORT: '3000', ANSWERGRAPH_PRODUCTION: '1',
          EMBER_MODE: 'live', ALLOW_LIVE_EMBER: '0', TRACE_DB: '/app/data/trace.db',
          ...(this.env.PUBLIC_ORIGIN ? { PUBLIC_ORIGIN: this.env.PUBLIC_ORIGIN } : {}),
        },
      });
    }
    await container.setInactivityTimeout(IDLE_MS);
    for (let attempt = 0; attempt < 60; attempt++) {
      try {
        const response = await container.getTcpPort(3000).fetch('http://container/api/research/status', {
          signal: AbortSignal.timeout(1000),
        });
        await response.body?.cancel();
        if (response.ok) return;
      } catch { /* The process may not have opened its port yet. */ }
      await scheduler.wait(200);
    }
    throw new Error('Container readiness timed out');
  }
}

export default {
  fetch(request, env) {
    // A fixed name bounds routing to one instance; public input never creates namespaces.
    return env.ANSWERGRAPH.getByName('public-guides').fetch(request);
  },
};
