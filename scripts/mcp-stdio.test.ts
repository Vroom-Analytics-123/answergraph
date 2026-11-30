import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';

test('stdio bridge preserves RPC ids and suppresses accepted notification responses', async () => {
  const server = createServer(async (request, response) => {
    let input = '';
    for await (const chunk of request) input += chunk;
    const message = JSON.parse(input);
    if (message.method === 'notifications/initialized') {
      response.writeHead(202).end();
    } else {
      response.setHeader('content-type', 'application/json');
      response.end(JSON.stringify({ jsonrpc: '2.0', id: message.id, result: { tools: [] } }));
    }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  try {
    const address = server.address();
    assert(address && typeof address !== 'string');
    const child = spawn(process.execPath, ['scripts/mcp-stdio.mjs'], {
      env: { ...process.env, ANSWERGRAPH_URL: `http://127.0.0.1:${address.port}` },
    });
    let output = '';
    child.stdout.on('data', chunk => { output += chunk; });
    child.stdin.end([
      { jsonrpc: '2.0', method: 'notifications/initialized' },
      { jsonrpc: '2.0', id: 'client-42', method: 'tools/list' },
    ].map(message => JSON.stringify(message)).join('\n') + '\n');
    const code = await new Promise<number | null>((resolve, reject) => { child.on('exit', resolve); child.on('error', reject); });
    assert.equal(code, 0);
    assert.deepEqual(output.trim().split('\n').map(line => JSON.parse(line)), [
      { jsonrpc: '2.0', id: 'client-42', result: { tools: [] } },
    ]);
  } finally {
    server.closeAllConnections();
    await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
  }
});
