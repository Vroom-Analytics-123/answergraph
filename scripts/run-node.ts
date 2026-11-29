import { run } from 'node:test';
import { globSync, mkdirSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { inspect } from 'node:util';
import { relative } from 'node:path';

const started = performance.now();
const sha = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
const before = execFileSync('git', ['status', '--porcelain'], { encoding: 'utf8' }).trim();
const files = process.argv.slice(2);
const tests: { file: string; name: string; status: string; error?: string }[] = [];
let success = true;
for await (const event of run({ files: files.length ? files : globSync('scripts/*.test.ts') })) {
  if (event.type === 'test:pass' || event.type === 'test:fail') {
    const { data } = event;
    const status = data.skip ? 'skipped' : data.todo ? 'todo' : event.type === 'test:pass' ? 'passed' : 'failed';
    const error = data.details.error ? inspect(data.details.error, { depth: 8 }) : undefined;
    tests.push({ file: relative(process.cwd(), data.file ?? ''), name: data.name, status, error });
    console.log(`${status}: ${data.name}${error ? `\n${error}` : ''}`);
  }
  if (event.type === 'test:summary') success &&= event.data.success;
}
success &&= tests.length > 0;
const dirty = Boolean(before || execFileSync('git', ['status', '--porcelain'], { encoding: 'utf8' }).trim() || execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim() !== sha);
const report = { suite: 'node', sha, dirty, command: ['node', 'scripts/run-node.ts', ...files].join(' '), exitCode: success ? 0 : 1, durationMs: performance.now() - started, tests };
mkdirSync('.reports/current', { recursive: true });
writeFileSync(`.reports/current/node${files.length ? '-filtered' : ''}.json`, JSON.stringify(report, null, 2));
process.exitCode = report.exitCode;
