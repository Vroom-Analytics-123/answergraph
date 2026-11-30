import { createInterface } from 'node:readline';

// Claude Desktop speaks newline-delimited MCP on stdin/stdout; the app owns every tool.
const base = new URL(process.env.ANSWERGRAPH_URL ?? 'http://127.0.0.1:3000');
if (base.protocol !== 'https:' && !(base.protocol === 'http:' && ['127.0.0.1', 'localhost', '[::1]'].includes(base.hostname))) {
  throw new Error('ANSWERGRAPH_URL must use HTTPS or loopback HTTP.');
}
const endpoint = new URL('/mcp', base);
const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of lines) {
  if (!line.trim()) continue;
  let request;
  try {
    request = JSON.parse(line);
    const headers = { 'content-type': 'application/json', accept: 'application/json, text/event-stream', 'mcp-protocol-version': '2025-11-25' };
    if (process.env.ANSWERGRAPH_TOKEN) headers.authorization = `Bearer ${process.env.ANSWERGRAPH_TOKEN}`;
    const response = await fetch(endpoint, { method: 'POST', headers, body: JSON.stringify(request), signal: AbortSignal.timeout(180_000) });
    if (response.status !== 202) {
      const body = await response.json();
      process.stdout.write(`${JSON.stringify(body)}\n`);
    }
  } catch {
    if (request?.id !== undefined || request === undefined) {
      process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', id: request?.id ?? null, error: { code: -32603, message: 'AnswerGraph is unavailable or returned an invalid response. Check that the local service is running.' } })}\n`);
    }
  }
}
