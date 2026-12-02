#!/usr/bin/env node
// Build guides that actually use Ember. For each trending Google search or holiday gift
// subject, read a live Amazon search page, then ask the deployed API to make one Ember
// call that reads the words and verifies the product facts. The API response (trace and
// cost included) is saved verbatim, so opening the guide later makes no model call.
// Run: node scripts/build-ember-guides.mjs [--limit N] [--trending N] [--holiday N]
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const QUERIES = resolve(ROOT, 'scripts/gift-queries.json');
const FILE = resolve(ROOT, 'crates/api/data/ember-guides.json');
const ORIGIN = (process.env.EMBER_BUILD_ORIGIN ?? 'https://answergraph-vroomanalytics.fly.dev').replace(/\/$/, '');
const LIMIT = Number(process.argv.includes('--limit') ? process.argv[process.argv.indexOf('--limit') + 1] : 50);
const TRENDING = Number(process.argv.includes('--trending') ? process.argv[process.argv.indexOf('--trending') + 1] : 10);
const HOLIDAY = Number(process.argv.includes('--holiday') ? process.argv[process.argv.indexOf('--holiday') + 1] : Math.max(0, LIMIT - TRENDING));
const WORKERS = 3;
const USER_AGENT = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';
const SMALL = new Set(['a', 'an', 'and', 'at', 'by', 'for', 'in', 'of', 'on', 'or', 'the', 'to', 'with', 'x']);

const sleep = ms => new Promise(done => setTimeout(done, ms));

/// Google's daily trending searches, read from its public RSS feed.
async function trending() {
  for (let attempt = 0; attempt < 2; attempt += 1) {
    try {
      const response = await fetch('https://trends.google.com/trending/rss?geo=US', {
        headers: { 'user-agent': USER_AGENT },
        signal: AbortSignal.timeout(20_000),
      });
      if (response.ok) {
        const xml = await response.text();
        const titles = [...xml.matchAll(/<item>[\s\S]*?<title>([\s\S]*?)<\/title>/g)]
          .map(match => decode(match[1].replace(/^<!\[CDATA\[|\]\]>$/g, '').trim()))
          .filter(Boolean);
        if (titles.length > 0) return titles;
      }
    } catch {
      // A blocked feed is retried once; the holiday subjects still build.
    }
    await sleep(1500);
  }
  return [];
}

function decode(text) {
  return text
    .replace(/&amp;/g, '&')
    .replace(/&#39;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>');
}

function brandOf(name) {
  const words = name.replace(/[^A-Za-z0-9&'’ .-]/g, ' ').split(/\s+/).filter(Boolean);
  if (/^amazon$/i.test(words[0] ?? '') && /^essentials$/i.test(words[1] ?? '')) return 'Amazon Essentials';
  return words[0] ?? 'Amazon';
}

function count(raw) {
  const text = raw.replace(/,/g, '').replace(/[+)]/g, '').replace(/\(/g, '').trim();
  if (/k$/i.test(text)) return Math.round(Number(text.slice(0, -1)) * 1000);
  if (/m$/i.test(text)) return Math.round(Number(text.slice(0, -1)) * 1_000_000);
  return Number(text);
}

function product(card) {
  if (!/^[A-Z0-9]{10}$/.test(card.asin)) return null;
  let name = card.title.replace(/\s+/g, ' ').trim();
  // Sponsored cards often put only the brand in the h2; the image alt carries the full title.
  if (name.split(/\s+/).filter(Boolean).length < 2 && card.alt) {
    name = card.alt.replace(/\s+/g, ' ').replace(/^sponsored\s*/i, '').trim();
  }
  if (name.length < 5 || name.split(/\s+/).filter(Boolean).length < 2 || /^sponsored/i.test(name)) return null;
  const price = card.text.match(/\$([0-9][0-9,]*\.[0-9]{2})/);
  const rating = card.text.match(/([0-9]\.[0-9])\s+out of 5 stars/);
  const reviews = card.text.match(/\(([0-9][0-9,.]*[KM]?)\)/) ?? card.text.match(/([0-9][0-9,.]*[KM]?)\s+(?:ratings|reviews)/);
  const bought = card.text.match(/([0-9][0-9,.]*[KM]?\+?)\s+bought in past month/i);
  if (!price || !rating || !reviews) return null;
  const price_cents = Math.round(Number(price[1].replace(/,/g, '')) * 100);
  const ratingValue = Number(rating[1]);
  const reviewCount = count(reviews[1]);
  if (!(price_cents > 0) || !(ratingValue > 0 && ratingValue <= 5) || !(reviewCount > 0)) return null;
  return {
    name: name.slice(0, 180),
    brand: brandOf(name).slice(0, 40),
    price_cents,
    rating: ratingValue,
    reviews: reviewCount,
    sales: bought ? count(bought[1]) : null,
    url: `https://www.amazon.com/dp/${card.asin}`,
  };
}

async function extract(page) {
  return page.evaluate(() => [...document.querySelectorAll('div[data-component-type="s-search-result"]')].map(card => ({
    asin: card.getAttribute('data-asin') || '',
    title: card.querySelector('h2')?.textContent?.replace(/\s+/g, ' ').trim() ?? '',
    alt: card.querySelector('img.s-image')?.getAttribute('alt')?.replace(/\s+/g, ' ').trim() ?? '',
    text: card.innerText ?? '',
  })));
}

/// One Amazon search page, read twice at most; a blocked or thin page is dropped.
async function evidence(page, subject) {
  const term = encodeURIComponent(subject).replace(/%20/g, '+');
  for (let attempt = 0; attempt < 2; attempt += 1) {
    try {
      await page.goto(`https://www.amazon.com/s?k=${term}`, { waitUntil: 'domcontentloaded', timeout: 60_000 });
      if (await page.locator('#captchacharacters').count()) {
        await sleep(3000);
        continue;
      }
      await page.waitForSelector('div[data-component-type="s-search-result"]', { timeout: 20_000 });
      const cards = await extract(page);
      const products = cards.map(product).filter(Boolean);
      const seen = new Set();
      const unique = [];
      for (const item of products.sort((a, b) => (b.sales ?? 0) - (a.sales ?? 0) || b.reviews - a.reviews)) {
        if (seen.has(item.url)) continue;
        seen.add(item.url);
        unique.push(item);
        if (unique.length >= 8) break;
      }
      if (unique.length >= 3) return unique;
    } catch {
      // A blocked or empty page is retried once, then the subject is skipped.
    }
    await sleep(3000);
  }
  return [];
}

async function build(query, products) {
  const response = await fetch(`${ORIGIN}/api/ember/guide`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ query, products }),
    signal: AbortSignal.timeout(180_000),
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) return { error: data.error ?? `http_${response.status}`, detail: data };
  if (data.parsed?.by !== 'ember' || !Array.isArray(data.products) || data.products.length < 3) {
    return { error: 'invalid_guide' };
  }
  return { map: data };
}

function slug(text) {
  return text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 60);
}

function subjectList(seed, trends) {
  const mixed = [];
  for (let index = 0; index < 60; index += 1) {
    if (seed.occasions[index]) mixed.push(seed.occasions[index]);
    if (seed.holiday100[index]) mixed.push(seed.holiday100[index]);
  }
  const picks = [];
  for (const text of [...trends, ...mixed]) {
    const query = text.trim();
    if (query && !picks.some(pick => pick.toLowerCase() === query.toLowerCase())) picks.push(query);
    if (picks.length >= LIMIT) break;
  }
  return picks.slice(0, LIMIT);
}

async function main() {
  const seed = JSON.parse(readFileSync(QUERIES, 'utf8'));
  const saved = JSON.parse(readFileSync(FILE, 'utf8'));
  const guides = Array.isArray(saved.guides) ? saved.guides : [];
  const taken = new Set(guides.map(guide => guide.query.toLowerCase()));
  const trends = (await trending()).slice(0, TRENDING);
  if (trends.length === 0) console.log('trending feed unavailable; holiday subjects only');
  else console.log(`trending searches: ${trends.join(' | ')}`);
  const subjects = subjectList({ ...seed, holiday100: seed.holiday100.slice(0, HOLIDAY) }, trends);
  const todo = subjects.filter(query => !taken.has(query.toLowerCase()));
  console.log(`subjects: ${subjects.length}, already built: ${guides.length}, to build: ${todo.length}, origin: ${ORIGIN}`);

  let built = 0;
  let skipped = 0;
  let spend = 0;
  let cursor = 0;
  const ids = new Set(guides.map(guide => guide.id));

  function write() {
    writeFileSync(FILE, `${JSON.stringify({
      built: '2026-12-02',
      source: 'Trending Google searches and Google Holiday 100 2026; live Amazon search pages; Ember read each query and verified the product facts',
      guides,
    }, null, 2)}\n`);
  }

  const browser = await chromium.launch({ headless: true, args: ['--disable-blink-features=AutomationControlled'] });

  async function worker(name) {
    const context = await browser.newContext({ userAgent: USER_AGENT, locale: 'en-US', timezoneId: 'America/Los_Angeles', viewport: { width: 1366, height: 900 } });
    const page = await context.newPage();
    await page.route('**/*', route => {
      const type = route.request().resourceType();
      return ['image', 'media', 'font'].includes(type) ? route.abort() : route.continue();
    });
    while (cursor < todo.length) {
      const index = cursor;
      cursor += 1;
      const query = todo[index];
      const products = await evidence(page, query);
      if (products.length < 3) {
        skipped += 1;
        console.log(`skip [${name}] ${query} (no 3 priced product pages)`);
        await sleep(250);
        continue;
      }
      const result = await build(query, products);
      if (result.error) {
        skipped += 1;
        console.log(`skip [${name}] ${query} (${result.error}) ${JSON.stringify(result.detail?.ember ?? '')}`);
        await sleep(250);
        continue;
      }
      const map = result.map;
      let id = `ember-${slug(query)}`;
      if (ids.has(id)) id = `${id}-${index + 1}`;
      ids.add(id);
      const cost = Number(map.ember?.cost ?? 0);
      spend += Number.isFinite(cost) ? cost : 0;
      guides.push({ id, label: map.title, query, store: 'Amazon search page', map });
      built += 1;
      write();
      console.log(`ok [${name}] ${built}/${todo.length} ${map.title} · ${map.products.length} products · $${map.ember?.cost ?? '?'} · ${map.ember?.trace_id ?? 'no trace'}`);
      await sleep(250);
    }
    await context.close();
  }

  await Promise.all(Array.from({ length: Math.min(WORKERS, todo.length) }, (_, index) => worker(String(index + 1))));
  await browser.close();
  write();

  const products = guides.reduce((sum, guide) => sum + (guide.map.products?.length ?? 0), 0);
  console.log(`\nwrote ${guides.length} guides (${built} new), ${products} products, this run spent $${spend.toFixed(6)}, skipped ${skipped}`);
  let bad = 0;
  for (const guide of guides) {
    const names = guide.map.products?.map(product => product.name) ?? [];
    if (!guide.map.ember?.trace_id || !guide.map.ember?.cost) { console.log(`BAD ${guide.id} no Ember trace/cost`); bad += 1; }
    if (names.some(name => name.split(/\s+/).filter(Boolean).length < 2)) { console.log(`BAD ${guide.id} one-word name`); bad += 1; }
    if (names.some((name, index) => guide.map.products[index].price_cents <= 0)) { console.log(`BAD ${guide.id} no price`); bad += 1; }
  }
  console.log(bad === 0 ? 'validation ok' : `validation problems: ${bad}`);
}

main().catch(error => {
  console.error(error);
  process.exit(1);
});
