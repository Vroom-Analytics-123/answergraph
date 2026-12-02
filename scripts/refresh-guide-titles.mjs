#!/usr/bin/env node
// Re-read the product title of gift products whose snapshot name is only a brand.
// The price, rating, review count and URL stay exactly as committed: only #productTitle
// on the linked /dp/ page replaces a brand string. Run:
//   node scripts/refresh-guide-titles.mjs [--limit N] [--dry-run]
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const FILE = resolve(ROOT, 'crates/api/data/live-guides.json');
const LIMIT = Number(process.argv.includes('--limit') ? process.argv[process.argv.indexOf('--limit') + 1] : 1_000);
const DRY = process.argv.includes('--dry-run');
const USER_AGENT = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

const GENERIC = new Set(`hand mini womens women's mens men's girls boys toddler kids adult portable electric rechargeable funny gifts gift cool best new premium large small set pack silicone stainless ceramic wooden bamboo leather cotton plush satin cozy soft warm wireless bluetooth usb led digital smart solar magnetic adjustable foldable compact travel car home kitchen bath pet dog cat baby dad mom personalized custom cute unique vintage classic deluxe professional heavy quick easy multi non seasonal holiday christmas birthday anniversary stocking white black blue red green pink gold silver clear glass metal plastic paper foam memory weight weighted heated cooling massage shower hair skin face body foot back neck shoulder knee eye ear nose oral dental yoga gym fitness running hiking camping fishing golf tennis pickleball soccer basketball football baseball hockey ski snowboard bike motorcycle truck suv rv boat grill bbq pizza coffee tea wine beer whiskey cocktail water food snack candy chocolate hot cold iced brewing espresso air oil salt pepper spice sauce soup pasta rice bread cake cookie muffin donut ice yogurt milk juice soda energy protein vitamin supplement 2 3 4 5 6 8 10 12 16 20 24 30 32 40 48 50 60 100 the my your this that`.split(/\s+/));

/// Titles usually start with the brand; a generic first word is kept with the next one.
function brandOf(name) {
  const words = name.replace(/[^A-Za-z0-9&'’ .-]/g, ' ').split(/\s+/).filter(Boolean);
  if (/^amazon$/i.test(words[0] ?? '') && /^essentials$/i.test(words[1] ?? '')) return 'Amazon Essentials';
  const first = words[0] ?? 'Amazon';
  if (GENERIC.has(first.toLowerCase()) && words[1]) return `${first} ${words[1]}`;
  return first;
}

/// A name with no product noun of its own, only the brand: "Tory Burch", "CeraVe".
function brandOnly(product) {
  return brandOf(product.name).toLowerCase() === product.brand.trim().toLowerCase()
    && product.name.split(/\s+/).filter(Boolean).length <= 3;
}

function clean(title) {
  const text = title.replace(/\s+/g, ' ').trim();
  return text.length >= 5 && text.split(/\s+/).length > 1 ? text.slice(0, 180) : null;
}

async function readTitle(page, url) {
  try {
    const response = await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 60_000 });
    if (!response || !response.ok()) return { error: `http_${response?.status() ?? 'none'}` };
    if (await page.locator('#captchacharacters').count()) return { error: 'captcha' };
    await page.waitForSelector('#productTitle', { timeout: 15_000 });
    const title = await page.locator('#productTitle').first().textContent();
    if (!title) return { error: 'no_title' };
    return { title: clean(title) ?? null };
  } catch (error) {
    return { error: error.message.split('\n')[0].slice(0, 80) };
  }
}

async function main() {
  const snapshot = JSON.parse(readFileSync(FILE, 'utf8'));
  const targets = [];
  for (const guide of snapshot.guides) {
    for (const product of guide.products) {
      if (brandOnly(product)) targets.push({ guide, product });
    }
  }
  console.log(`brand-only products: ${targets.length} in ${new Set(targets.map(target => target.guide.id)).size} guides`);

  const browser = await chromium.launch({ headless: true, args: ['--disable-blink-features=AutomationControlled'] });
  const context = await browser.newContext({ userAgent: USER_AGENT, locale: 'en-US', timezoneId: 'America/Los_Angeles', viewport: { width: 1366, height: 900 } });
  const page = await context.newPage();
  await page.route('**/*', route => {
    const type = route.request().resourceType();
    if (type === 'image' || type === 'media' || type === 'font') return route.abort();
    return route.continue();
  });

  let done = 0;
  let failed = 0;
  for (const { guide, product } of targets.slice(0, LIMIT)) {
    const result = await readTitle(page, product.url);
    if (result.title) {
      console.log(`ok   ${guide.id} ${product.url} ${product.name} -> ${result.title}`);
      product.name = result.title;
      // Save after each title, so a later block still leaves earlier work committed.
      if (!DRY) writeFileSync(FILE, `${JSON.stringify(snapshot, null, 2)}\n`);
      done += 1;
    } else {
      console.log(`fail ${guide.id} ${product.url} ${product.name} (${result.error})`);
      failed += 1;
    }
    await page.waitForTimeout(250 + Math.round(Math.random() * 350));
  }

  await browser.close();
  if (!DRY) {
    writeFileSync(FILE, `${JSON.stringify(snapshot, null, 2)}\n`);
    console.log('snapshot written');
  }
  console.log(`updated ${done}, failed ${failed}, dry ${DRY}`);
}

main().catch(error => {
  console.error(error);
  process.exit(1);
});
