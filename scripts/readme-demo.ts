import { chromium } from '@playwright/test';
import { mkdirSync, readdirSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';

// Records the running app for the README. Captions are composited in post, so the
// product frames are the product; the strip names the mode and the lack of spend.
const url = process.env.DEMO_URL;
if (!url) throw new Error('Set DEMO_URL to the running AnswerGraph service URL.');
const token = process.env.DEMO_OPERATOR_TOKEN;
// Committed media lives beside the README; DEMO_OUT records elsewhere.
const directory = process.env.DEMO_OUT ?? 'docs/assets';
mkdirSync(directory, { recursive: true });
// Only clear this script's outputs; docs/assets also holds the architecture diagram.
for (const name of readdirSync(directory)) {
  if (/^(strip-\d+\.png|answergraph-demo\.(gif|mp4)|failure\.png)$/.test(name)) rmSync(`${directory}/${name}`);
}
rmSync(`${directory}/video`, { recursive: true, force: true });

const CAPTIONS = [
  ['01', 'Ask in your own words'],
  ['02', 'Ember plans the search: criteria, products, queries'],
  ['03', 'Sources come back marked unverified'],
  ['04', 'Camera guide: a sourced comparison, not a market claim'],
  ['05', 'Ranked locally: 0 model calls, $0 spend'],
  ['06', 'One extraction, then a versioned guide'],
  ['07', 'Every fact opens its source excerpt'],
  ['08', 'Change priorities without another model call'],
  ['09', 'Corrections: Ember assesses, policy decides'],
] as const;

const browser = await chromium.launch();
const marks: number[] = [];
let filmStart = 0;
try {
  const started = performance.now();
  const context = await browser.newContext({
    viewport: { width: 1100, height: 760 },
    recordVideo: { dir: `${directory}/video`, size: { width: 1100, height: 760 } },
  });
  const page = await context.newPage();

  function mark() {
    if (filmStart === 0) filmStart = performance.now();
    marks.push((performance.now() - filmStart) / 1000);
  }

  await page.goto(url);
  await page.getByRole('button', { name: 'Build my guide' }).waitFor();
  await page.waitForTimeout(900);
  filmStart = performance.now();

  mark();
  await page.getByLabel('What do you want to find?').click();
  await page.getByLabel('What do you want to find?').pressSequentially('cordless vacuum for pet hair under $300', { delay: 28 });
  await page.waitForTimeout(500);
  await page.getByRole('button', { name: 'Build my guide' }).click();
  const tokenField = page.getByLabel('Research token');
  await page.locator('.live-flow').or(tokenField).first().waitFor({ timeout: 30_000 });
  // Signing in reruns the same request, so the recording never clicks twice.
  if (await tokenField.count()) {
    if (!token) throw new Error('The service asked for a token; set DEMO_OPERATOR_TOKEN.');
    await tokenField.fill(token);
    await page.getByRole('button', { name: 'Continue' }).click();
  }

  mark();
  await page.locator('.live-flow').waitFor({ timeout: 30_000 });
  await page.locator('.live-flow').evaluate(element => element.scrollIntoView({ block: 'start', behavior: 'smooth' }));
  await page.waitForTimeout(1600);

  mark();
  await page.locator('.dm-node--source').first().evaluate(element => element.scrollIntoView({ block: 'center' }));
  await page.waitForTimeout(2400);

  mark();
  await page.goto(`${url}/cameras`);
  await page.getByLabel('What are you looking for?').fill('camera for photos, image quality matters');
  await page.getByRole('button', { name: 'Find my camera' }).click();
  const refine = page.getByRole('region', { name: 'Refine your needs' });
  await page.getByTestId('top-pick').or(refine).first().waitFor({ timeout: 30_000 });
  // The resolver asks only the questions the words left open.
  for (const [label, value] of [['Budget', 'skip'], ['Main use', 'hybrid'], ['What matters most?', 'image_quality']] as const) {
    const field = page.getByRole('combobox', { name: label, exact: true });
    if (!(await field.count())) continue;
    await field.selectOption(value);
    await page.waitForTimeout(150);
  }
  if (await refine.count()) await refine.scrollIntoViewIfNeeded();
  await page.waitForTimeout(900);
  if (await refine.count()) await page.getByRole('button', { name: 'Compare cameras' }).click();
  await page.getByTestId('top-pick').waitFor({ timeout: 30_000 }).catch(async error => {
    await page.screenshot({ path: `${directory}/failure.png` });
    console.error('BODY', (await page.locator('body').innerText()).slice(0, 700));
    throw error;
  });

  mark();
  await page.getByRole('region', { name: 'Your comparison' }).evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.waitForTimeout(2600);

  mark();
  const research = page.getByLabel('Research operator token');
  if (await research.count()) {
    if (!token) throw new Error('The service asked for a token; set DEMO_OPERATOR_TOKEN.');
    await research.fill(token);
    await page.getByRole('button', { name: 'Enable research' }).click();
    await page.waitForTimeout(400);
  }
  await page.getByRole('button', { name: 'Build sourced guide' }).click();
  await page.getByText(/Saved guide · version/).waitFor({ timeout: 60_000 });
  await page.getByRole('region', { name: 'Saved guide accountability' }).evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.waitForTimeout(2400);

  mark();
  await page.getByTestId('top-pick').getByText('Inspect evidence').click();
  await page.getByTestId('top-pick').locator('details').evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.evaluate(() => window.scrollBy(0, -140));
  await page.waitForTimeout(2800);

  mark();
  await page.getByRole('region', { name: 'Your comparison' }).evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.getByLabel('Change priority').selectOption('video_quality');
  await page.waitForTimeout(600);
  await page.getByLabel('Change priority').selectOption('image_quality');
  await page.waitForTimeout(2400);

  mark();
  await page.getByRole('region', { name: 'Propose a correction' }).evaluate(element => element.scrollIntoView({ block: 'start' }));
  await page.waitForTimeout(700);
  await page.getByRole('button', { name: 'Evaluate correction' }).click();
  await page.locator('.decision').waitFor({ timeout: 60_000 });
  await page.locator('.decision').evaluate(element => element.scrollIntoView({ block: 'center' }));
  await page.waitForTimeout(2600);

  const video = page.video()!;
  // Closing the context pads the recording, so the timeline ends on the last held frame.
  const end = (performance.now() - filmStart) / 1000;
  await page.waitForTimeout(400);
  await context.close();
  const source = await video.path();
  const leadIn = Math.max(0, (filmStart - started) / 1000 - 0.2);

  // Caption strips are rendered separately so the recording keeps the real product frames.
  const strip = await browser.newPage({ viewport: { width: 1100, height: 64 } });
  const strips: string[] = [];
  for (const [index, text] of CAPTIONS) {
    await strip.setContent(`<style>
      html,body{margin:0;background:transparent}
      .bar{width:1100px;height:64px;box-sizing:border-box;display:flex;align-items:center;gap:18px;padding:0 28px;
        background:#0b0e14;font:600 21px/1.2 -apple-system,'Helvetica Neue',Arial,sans-serif;color:#f8fafc}
      .n{font:600 15px/1 ui-monospace,'SF Mono',Menlo,monospace;letter-spacing:.16em;color:#5eead4}
      .r{margin-left:auto;font:500 12px/1 ui-monospace,'SF Mono',Menlo,monospace;letter-spacing:.14em;color:#94a3b8}
      .r b{color:#fbbf24;font-weight:600}
    </style><div class="bar"><span class="n">${index}</span><span>${text}</span>
      <span class="r"><b>SAMPLE DATA</b> · RECORDED UI · NO PAID CALLS</span></div>`);
    const file = `${directory}/strip-${index}.png`;
    await strip.screenshot({ path: file });
    strips.push(file);
  }
  await strip.close();

  const input = ['-y', '-ss', leadIn.toFixed(2), '-t', (end - leadIn).toFixed(2), '-i', source];
  const overlays: string[] = ['[0:v]setpts=PTS-STARTPTS,pad=1100:824:0:0:color=0x0b0e14[base]'];
  let previous = 'base';
  marks.forEach((start, index) => {
    if (index >= strips.length) return;
    const stop = marks[index + 1] ?? end;
    overlays.push(`[${previous}][${index + 1}:v]overlay=0:760:enable='between(t,${start.toFixed(2)},${stop.toFixed(2)})'[o${index}]`);
    previous = `o${index}`;
  });
  const graph = (tail: string) => `${overlays.join(';')};[${previous}]${tail}`;
  const stripsAsInputs = strips.flatMap(file => ['-i', file]);
  const convert = (args: string[]) => {
    const result = spawnSync('ffmpeg', args, { encoding: 'utf8' });
    if (result.status !== 0) throw new Error(result.stderr.slice(-2000));
  };
  convert([...input, ...stripsAsInputs,
    '-filter_complex', graph('scale=1100:824:flags=lanczos[out]'),
    '-map', '[out]', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-crf', '25', '-movflags', '+faststart',
    `${directory}/answergraph-demo.mp4`]);
  convert([...input, ...stripsAsInputs,
    '-filter_complex', graph('fps=8,scale=1000:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=160:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4'),
    '-loop', '0', `${directory}/answergraph-demo.gif`]);
  console.log(`Recorded ${(end - leadIn).toFixed(1)}s of the real UI into ${directory}`);
} finally {
  await browser.close();
}
