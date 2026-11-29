import { spawnSync } from 'node:child_process';
import { globSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { cargoFilters, git, parseCargo, parsePlaywright } from './reports.ts';
import type { Diagnostic, TestCase } from './reports.ts';

const mode = process.argv[2];
// Cargo drops a bare trailing `cargo` mode; only name filters narrow the run.
const filters = cargoFilters(['node', 'scripts/run-suite.ts', ...process.argv.slice(2)]);
if (filters.length && mode !== 'cargo') throw new Error('Test filters apply to the cargo runner.');
if (!['test', 'cargo', 'e2e'].includes(mode)) throw new Error('Usage: node scripts/run-suite.ts test|cargo|e2e');
mkdirSync('.reports/current', { recursive: true });
let exitCode = 0;
if (mode === 'test' || mode === 'cargo') {
  const started = performance.now();
  const sha = git('rev-parse', 'HEAD');
  const before = git('status', '--porcelain');
  const command = ['test', '--workspace', '--locked', '--message-format=json', '--', '--test-threads=1', ...filters];
  const result = spawnSync('cargo', command, { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024, env: { ...process.env, EMBER_MODE: 'fake' } });
  const output = result.stdout + result.stderr;
  process.stdout.write(output.split('\n').filter(line => !line.startsWith('{')).join('\n'));
  writeFileSync('.reports/current/cargo.txt', output);
  let tests: TestCase[] = [];
  const diagnostics: Diagnostic[] = (result.stdout ?? '').split('\n').flatMap(line => {
    try {
      const item = JSON.parse(line);
      if (item.reason !== 'compiler-message' || item.message.level !== 'error') return [];
      const spans = item.message.spans.filter((span: any) => span.is_primary);
      return (spans.length ? spans : [{ file_name: '' }]).map((span: any) => ({ file: span.file_name, code: item.message.code?.code ?? null, message: item.message.message }));
    } catch { return []; }
  });
  let code = result.status ?? 1;
  try {
    if (!diagnostics.length) tests = parseCargo(result.stdout ?? '', globSync('crates/**/*.rs').map(file => ({ file, source: readFileSync(file, 'utf8') })));
  } catch (error) {
    console.error(error);
    code = 1;
  }
  writeFileSync(`.reports/current/cargo${filters.length ? '-filtered' : ''}.json`, JSON.stringify({ suite: 'cargo', sha, dirty: Boolean(before || git('status', '--porcelain') || git('rev-parse', 'HEAD') !== sha), command: `cargo ${command.join(' ')}`, exitCode: code, durationMs: performance.now() - started, tests, diagnostics }, null, 2));
  exitCode ||= code;
}
if (mode === 'test' && !filters.length) {
  const result = spawnSync(process.execPath, ['scripts/run-node.ts'], { stdio: 'inherit', env: { ...process.env, EMBER_MODE: 'fake' } });
  exitCode ||= result.status ?? 1;
}
if (mode === 'e2e' && !filters.length) {
  const started = performance.now();
  const sha = git('rev-parse', 'HEAD');
  const before = git('status', '--porcelain');
  rmSync('.reports/current/playwright.json', { force: true });
  const result = spawnSync(process.execPath, ['node_modules/@playwright/test/cli.js', 'test'], {
    stdio: 'inherit', env: { ...process.env, EMBER_MODE: 'fake', PLAYWRIGHT_JSON_OUTPUT_NAME: '.reports/current/playwright.json' },
  });
  let code = result.status ?? 1;
  let tests: TestCase[] = [];
  try { tests = parsePlaywright(JSON.parse(readFileSync('.reports/current/playwright.json', 'utf8'))); }
  catch (error) { console.error(error); code = 1; }
  if (!tests.length) code = 1;
  writeFileSync('.reports/current/e2e.json', JSON.stringify({ suite: 'e2e', sha, dirty: Boolean(before || git('status', '--porcelain') || git('rev-parse', 'HEAD') !== sha), command: 'pnpm exec playwright test', exitCode: code, durationMs: performance.now() - started, tests }, null, 2));
  exitCode ||= code;
}
process.exitCode = exitCode;
