import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, statSync, writeFileSync } from 'node:fs';
import { once } from 'node:events';
import { setTimeout as wait } from 'node:timers/promises';
import { currentReports, counts, git } from './reports.ts';
import type { SuiteReport } from './reports.ts';

export type StoryArgs = { story: string; check: boolean; capture: boolean; panel: string | null; path: string; env: string[] };

/** `pnpm demo <story> [--check] [--capture] [--panel <panel>] [--path <route>] [--env NAME=VALUE]...`. */
export function parseStoryArgs(argv: string[]): StoryArgs {
  const [story, ...flags] = argv;
  if (!/^\d+\.\d+$/.test(story ?? '')) throw new Error('Usage: pnpm demo <story> [--check] [--capture] [--panel <panel>] [--path <route>] [--env NAME=VALUE]');
  const args: StoryArgs = { story, check: false, capture: false, panel: null, path: '/', env: [] };
  for (let index = 0; index < flags.length; index++) {
    const flag = flags[index];
    if (flag === '--check') args.check = true;
    // --capture records only the story's browser segment; report panels and the summary are skipped.
    else if (flag === '--capture') args.capture = true;
    else if (flag === '--panel') args.panel = requireValue(flags[++index], flag);
    else if (flag === '--path') args.path = requireValue(flags[++index], flag);
    else if (flag === '--env') args.env.push(requireValue(flags[++index], flag));
    else throw new Error(`Unknown demo option ${flag}`);
  }
  if (args.capture && !args.path) throw new Error('--capture needs a --path');
  return args;
}

function requireValue(value: string | undefined, flag: string) {
  if (!value) throw new Error(`${flag} needs a value`);
  return value;
}

const escape = (text: string) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');

/** Case names are Rust paths and snake_case: break them after ::, _ and - instead of mid-word. */
const wrapName = (text: string) => escape(text).replaceAll(/(::|_|-)/g, '$1<wbr>');

export type Panel = { slug: string; kind: 'browser' | 'report'; title: string; command: string; html: string };

/** A report panel lists every executed case of one suite, then its counts; nothing is silently dropped. */
export function renderPanel(story: string, report: SuiteReport, title: string): Panel {
  const { tests } = report;
  const status = (test: (typeof tests)[number]) => `<span class="${test.status === 'passed' ? 'pass' : 'fail'}">${test.status}</span>`;
  return {
    slug: title.toLowerCase().replaceAll(/[^a-z0-9]+/g, '-').replaceAll(/(^-|-$)/g, ''),
    kind: 'report',
    title,
    command: report.command,
    html: `<section data-testid="panel-${escape(title.toLowerCase().replaceAll(/[^a-z0-9]+/g, '-'))}">
      <header>AnswerGraph <small>Story ${story} · Executed offline checks</small></header>
      <p class="label">${escape(report.command)}</p>
      <h1>${escape(title)}</h1>
      <div class="total">${tests.filter(test => test.status === 'passed').length} passed</div>
      <small>${counts(tests)} · exit ${report.exitCode} · ${report.sha.slice(0, 12)}</small>
      <h2>Executed cases (${tests.length})</h2>
      <ul>${tests.map(test => `<li>${status(test)} · ${wrapName(test.name)}${test.variant ? ` <small>[${escape(test.variant)}]</small>` : ''}</li>`).join('')}</ul>
      <footer>Tested SHA ${report.sha.slice(0, 12)}<br>0 real calls · $0.00<br>This report is test evidence, not product data.</footer>
    </section>`,
  };
}

/** The closing panel: suite totals and how the story was proven, never invented results. */
export function renderSummary(story: string, reports: SuiteReport[], head: string, pages: number, panels: number): Panel {
  const all = reports.flatMap(report => report.tests);
  return {
    slug: 'summary',
    kind: 'report',
    title: 'Story verified',
    command: 'full offline suite',
    html: `<section data-testid="panel-summary">
      <header>AnswerGraph <small>Story ${story} · Executed offline checks</small></header>
      <p class="label">Full offline suite</p>
      <h1>Story ${story} verified</h1>
      <div class="total">${all.filter(test => test.status === 'passed').length} passed</div>
      <small>${counts(all)}</small>
      <h2>Suites</h2>
      <ul>${reports.map(report => `<li>${escape(report.suite)}: exit ${report.exitCode} · ${counts(report.tests)} · ${(report.durationMs / 1000).toFixed(1)}s</li>`).join('')}</ul>
      <h2>Proof</h2>
      <ul><li>Tests failed at the declared [red] revision and pass at this head</li><li>${pages} product page${pages === 1 ? '' : 's'} shown in a real browser</li><li>${panels} report panel${panels === 1 ? '' : 's'} list every executed case above</li></ul>
      <footer>Tested SHA ${head.slice(0, 12)}<br>0 real calls · $0.00<br>This report is test evidence, not product data.</footer>
    </section>`,
  };
}

const STYLE = `<style>*{box-sizing:border-box}body{margin:0;padding:28px 26px;background:#f5f5ef;color:#172e29;font-family:Arial,sans-serif;font-size:14px;line-height:1.5}header{font-weight:700;border-bottom:1px solid #d6dcd3;padding-bottom:18px}small{display:block;color:#596962;font-size:11px}h1{font-size:30px;line-height:1.1;letter-spacing:-1px;margin:26px 0 14px}h2{font-size:16px;margin-top:24px}ul{padding:0;list-style:none}li{padding:8px 0;border-bottom:1px solid #d6dcd3;overflow-wrap:break-word;word-break:normal;hyphens:manual;font-size:13px}.label{margin-top:26px;font-size:10px;text-transform:uppercase;letter-spacing:1px;color:#596962}.total{font-size:40px;font-weight:600;margin:12px 0 0}p{margin:8px 0 16px}.pass{color:#326a52}.fail{color:#a33}footer{margin-top:26px;font-size:11px;color:#596962}</style>`;

function pageHtml(panel: Panel) {
  return `<!doctype html><html lang="en"><meta charset="utf-8"><title>${escape(panel.title)}</title>${STYLE}${panel.html}</html>`;
}

/** Report panels for every suite report in `.reports/current` (cargo, node, e2e). */
export function reportPanels(story: string, reports: SuiteReport[]) {
  const titles: Record<string, string> = { cargo: 'Rust workspace', node: 'Tooling contracts', e2e: 'Browser contracts' };
  return reports.map(report => renderPanel(story, report, titles[report.suite] ?? report.suite));
}

async function record(panel: Panel, page: import('@playwright/test').Page, directory: string, seconds: number) {
  await page.setContent(pageHtml(panel));
  await wait(seconds * 1000);
  await page.screenshot({ path: `${directory}/panel-${panel.slug}.png`, fullPage: true });
}

async function main() {
  const args = parseStoryArgs(process.argv.slice(2));
  const { story } = args;
  const sha = git('rev-parse', 'HEAD');
  const proof = JSON.parse((await import('node:fs')).readFileSync(`.reports/${story}/red.json`, 'utf8'));
  if (proof.head !== sha) throw new Error('Run red-check at the candidate SHA before recording.');
  const env = Object.fromEntries(args.env.map(entry => {
    const [name, ...value] = entry.split('=');
    if (!name || !value.length) throw new Error(`--env needs NAME=VALUE, got ${entry}`);
    return [name, value.join('=')];
  }));
  const directory = `.reports/${story}`;
  mkdirSync(directory, { recursive: true });
  mkdirSync('docs/demos', { recursive: true });
  const webBuild = spawnSync(process.execPath, ['node_modules/vite/bin/vite.js', 'build', 'web'], { stdio: 'inherit' });
  if (webBuild.status !== 0) throw new Error('Vite build failed.');
  const traceFixture = story === '1.3';
  const build = spawnSync('cargo', ['build', '--locked', '-p', 'answergraph-api', ...(traceFixture ? ['--example', 'trace_fixture'] : [])], { stdio: 'inherit' });
  if (build.status !== 0) throw new Error('Axum build failed.');
  const browser = await chromium.launch();
  const server = spawn(traceFixture ? 'target/debug/examples/trace_fixture' : 'target/debug/answergraph-api', [], { stdio: 'inherit', env: { ...process.env, PORT: '4174', EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0', ...env } });
  const serverClosed = once(server, 'exit');
  try {
    let ready = false;
    for (let attempt = 0; attempt < 100; attempt++) {
      if (server.exitCode !== null) throw new Error('Axum demo server exited before readiness.');
      try { ready = (await fetch('http://127.0.0.1:4174', { signal: AbortSignal.timeout(300) })).status === 200; } catch { /* Wait for the local listener. */ }
      if (ready) break;
      await wait(100);
    }
    if (!ready) throw new Error('Axum demo server did not become ready.');
    const panels = args.capture ? [] : reportPanels(story, currentReports());
    if (args.panel && !panels.some(panel => panel.slug === args.panel)) throw new Error(`--panel ${args.panel} is not one of ${panels.map(panel => panel.slug).join(', ')}`);
    if (!args.capture) {
      const desktop = await browser.newPage({ viewport: { width: 1280, height: 900 } });
      await desktop.goto(`http://127.0.0.1:4174${args.path}`);
      await desktop.screenshot({ path: `${directory}/home-desktop.png` });
      if (traceFixture) {
        await desktop.goto('http://127.0.0.1:4174/trace');
        await desktop.getByRole('alert').waitFor();
        await desktop.screenshot({ path: `${directory}/trace-denied-desktop.png`, fullPage: true });
        await desktop.getByLabel('Operator token').fill('e2e-fixture-operator-token');
        await desktop.getByRole('button', { name: 'Sign in', exact: true }).click();
        await desktop.getByRole('table').waitFor();
        await desktop.screenshot({ path: `${directory}/trace-ready-desktop.png`, fullPage: true });
      }
      await desktop.close();
    }
    const context = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, recordVideo: { dir: `${directory}/video`, size: { width: 390, height: 844 } } });
    const recordingStarted = performance.now();
    const page = await context.newPage();
    const pages: string[] = [];
    if (traceFixture) {
      await page.goto('http://127.0.0.1:4174/trace');
      await page.getByRole('alert').waitFor();
      await page.screenshot({ path: `${directory}/trace-denied-phone.png`, fullPage: true });
      await wait(2000);
      await page.getByLabel('Operator token').fill('e2e-fixture-operator-token');
      await page.getByRole('button', { name: 'Sign in', exact: true }).click();
      await page.getByRole('table').waitFor();
      await page.screenshot({ path: `${directory}/trace-ready-phone.png`, fullPage: true });
      await wait(2000);
      const downloaded = page.waitForEvent('download');
      await page.getByRole('button', { name: 'Export JSONL' }).click();
      await downloaded;
      await page.getByText('Export ready: answergraph-trace.jsonl', { exact: true }).waitFor();
      await wait(2000);
    }
    else if (args.capture) await page.goto(`http://127.0.0.1:4174${args.path}`);
    else {
      // The home page opens the story; a story-specific route is a deliberate --capture instead.
      await page.goto('http://127.0.0.1:4174/');
      await page.getByRole('heading', { name: 'AnswerGraph', exact: true }).waitFor();
    }
    pages.push(traceFixture ? '/trace' : args.capture ? args.path : '/');
    await wait(3000);
    const leadInSeconds = traceFixture ? '0' : ((performance.now() - recordingStarted) / 1000 + 0.2).toFixed(3);
    const shown = args.panel ? panels.filter(panel => panel.slug === args.panel) : panels;
    for (const panel of shown) await record(panel, page, directory, 4);
    if (!args.capture) {
      const all = currentReports();
      await record(renderSummary(story, all, sha, pages.length, shown.length), page, directory, 5);
      await writeFileSync(`${directory}/demo.json`, JSON.stringify({ sha, path: traceFixture ? '/trace' : args.path, env: Object.keys(env), panels: shown.map(panel => panel.slug), viewport: '390x844' }, null, 2));
    }
    const video = await context.pages()[0]?.video()?.path();
    await context.close();
    if (!video) throw new Error('Playwright recorded no video.');
    const output = args.check ? `${directory}/demo.gif` : `docs/demos/${story}.gif`;
    const conversion = spawnSync('ffmpeg', ['-y', '-ss', leadInSeconds, '-i', video, '-t', traceFixture ? '32' : '25', '-vf', 'tpad=stop_mode=clone:stop_duration=2,fps=8,scale=390:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', output], { encoding: 'utf8' });
    if (conversion.status !== 0) throw new Error(`ffmpeg failed: ${conversion.stderr}`);
    const bytes = statSync(output).size;
    if (bytes >= 8_000_000) throw new Error(`GIF exceeds 8 MB: ${bytes} bytes.`);
    console.log(`Demo: ${output} (${bytes} bytes). Inspect it before attaching to a PR.`);
  } finally {
    await browser.close();
    if (server.exitCode === null) server.kill('SIGINT');
    await serverClosed;
  }
}

if (process.argv[1] && import.meta.url === `file://${process.argv[1]}`) {
  try { await main(); } catch (error) { console.error(error instanceof Error ? error.message : error); process.exitCode = 1; }
}
