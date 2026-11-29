import { chromium } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, statSync, writeFileSync } from 'node:fs';
import { once } from 'node:events';
import { setTimeout as wait } from 'node:timers/promises';
import { currentReports, counts, git, readJson } from './reports.ts';

const story = process.argv[2];
if (!/^\d+\.\d+$/.test(story ?? '')) throw new Error('Usage: pnpm demo <story> [--check]');
const reports = currentReports();
const sha = git('rev-parse', 'HEAD');
const proof = readJson(`.reports/${story}/red.json`);
if (proof.head !== sha) throw new Error('Run red-check at the candidate SHA before recording.');
const directory = `.reports/${story}`;
mkdirSync(directory, { recursive: true });
mkdirSync('docs/demos', { recursive: true });
const webBuild = spawnSync(process.execPath, ['node_modules/vite/bin/vite.js', 'build', 'web'], { stdio: 'inherit' });
if (webBuild.status !== 0) throw new Error('Vite build failed.');
const build = spawnSync('cargo', ['build', '--locked', '-p', 'answergraph-api'], { stdio: 'inherit' });
if (build.status !== 0) throw new Error('Axum build failed.');
const browser = await chromium.launch();
const server = spawn('target/debug/answergraph-api', [], { stdio: 'inherit', env: { ...process.env, PORT: '4174', EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0' } });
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
  const desktop = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  await desktop.goto('http://127.0.0.1:4174');
  await desktop.getByRole('heading', { name: 'AnswerGraph', exact: true }).waitFor();
  await desktop.screenshot({ path: `${directory}/home-desktop.png` });
  await desktop.close();
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, recordVideo: { dir: `${directory}/video`, size: { width: 390, height: 844 } } });
  const recordingStarted = performance.now();
  const page = await context.newPage();
  const video = page.video()!;
  await page.goto('http://127.0.0.1:4174');
  await page.getByRole('heading', { name: 'AnswerGraph', exact: true }).waitFor();
  await page.screenshot({ path: `${directory}/home-phone.png` });
  const leadInSeconds = ((performance.now() - recordingStarted) / 1000 + 0.2).toFixed(3);
  await wait(5000);
  const escape = (text: string) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
  for (const report of [...reports, undefined]) {
    const tests = report?.tests ?? reports.flatMap(report => report.tests);
    const title = report ? { cargo: 'Rust workspace', node: 'Tooling contracts', e2e: 'Browser contracts' }[report.suite] : 'Foundation verified';
    await page.setContent(`<!doctype html><html lang="en"><meta charset="utf-8"><style>
      *{box-sizing:border-box}body{margin:0;padding:28px 26px;background:#f5f5ef;color:#172e29;font-family:Arial,sans-serif;font-size:14px;line-height:1.5}header{font-weight:700;border-bottom:1px solid #d6dcd3;padding-bottom:18px}small{display:block;color:#596962;font-size:11px}h1{font-size:32px;line-height:1.1;letter-spacing:-1px;margin:32px 0 16px}h2{font-size:17px;margin-top:28px}ul{padding:0;list-style:none}li{padding:10px 0;border-bottom:1px solid #d6dcd3;overflow-wrap:anywhere;font-size:13px}.label{margin-top:30px;font-size:10px;text-transform:uppercase;letter-spacing:1px;color:#596962}.total{font-size:40px;font-weight:600;margin:14px 0 0}p{margin:8px 0 16px}.pass{color:#326a52}footer{margin-top:28px;font-size:11px;color:#596962}
      </style><header>AnswerGraph <small>Story ${story} · Executed offline checks</small></header><p class="label">${report ? escape(report.command) : 'Full offline suite + verified red proof'}</p><h1>${title}</h1><div class="total">${tests.filter(test => test.status === 'passed').length} passed</div><small>${counts(tests)}${report ? ` · exit ${report.exitCode}` : ''}</small>${report?.suite === 'cargo' ? '<p>Workspace builds successfully.<br>0 domain tests at scaffold stage.</p>' : ''}<h2>${report ? 'Executed cases' : 'What was verified'}</h2><ul>${report ? tests.slice(0, 4).map(test => `<li><span class="pass">${escape(test.status)}</span> · ${escape(test.name)}${test.variant ? ` [${escape(test.variant)}]` : ''}</li>`).join('') : '<li>Real Axum + React, desktop and phone</li><li>Already-passing red tests rejected</li><li>Infrastructure errors rejected as red proof</li><li>Every declared red case passes at head</li>'}</ul>${report && tests.length > 4 ? `<small>${tests.length} cases total. Complete names and results in PR evidence.</small>` : ''}<footer>Tested SHA ${sha.slice(0, 12)}<br>No live provider calls · $0.00<br>This report is test evidence, not product data.</footer></html>`);
    if (!report) await page.screenshot({ path: `${directory}/report-summary.png` });
    await wait(5000);
  }
  await context.close();
  const output = process.argv.includes('--check') ? `${directory}/demo.gif` : `docs/demos/${story}.gif`;
  const conversion = spawnSync('ffmpeg', ['-y', '-ss', leadInSeconds, '-i', await video.path(), '-t', '25', '-vf', 'tpad=stop_mode=clone:stop_duration=2,fps=8,scale=390:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96[p];[b][p]paletteuse=dither=bayer:bayer_scale=5', '-loop', '0', output], { encoding: 'utf8' });
  if (conversion.status !== 0) throw new Error(`ffmpeg failed: ${conversion.stderr}`);
  const bytes = statSync(output).size;
  if (bytes >= 8_000_000) throw new Error(`GIF exceeds 8 MB: ${bytes} bytes.`);
  writeFileSync(`${directory}/demo.json`, JSON.stringify({ sha, output, bytes, viewport: '390x844', durationSeconds: 25, inspection: 'Required; not inferred by automation.' }, null, 2));
  console.log(`Demo: ${output} (${bytes} bytes). Inspect it before attaching to a PR.`);
} finally {
  await browser.close();
  if (server.exitCode === null) server.kill('SIGINT');
  await serverClosed;
}
