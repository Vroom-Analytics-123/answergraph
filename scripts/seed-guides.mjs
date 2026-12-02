#!/usr/bin/env node
// Build the committed gift-guide snapshot from live Amazon search pages.
// Every guide, product name, price, rating, review count and URL is read from the page;
// nothing here is invented. Run: node scripts/seed-guides.mjs [--limit N]
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const QUERIES = resolve(ROOT, 'scripts/gift-queries.json');
const OUT = resolve(ROOT, 'crates/api/data/live-guides.json');
const LIMIT = Number(process.argv.includes('--limit') ? process.argv[process.argv.indexOf('--limit') + 1] : 200);
const WORKERS = 3;
const SMALL = new Set(['a', 'an', 'and', 'at', 'by', 'for', 'in', 'of', 'on', 'or', 'the', 'to', 'with', 'x']);
const GENERIC = new Set(`hand mini womens women's mens men's girls boys toddler kids adult portable electric rechargeable funny gifts gift cool best new premium large small set pack silicone stainless ceramic wooden bamboo leather cotton plush satin cozy soft warm wireless bluetooth usb led digital smart solar magnetic adjustable foldable compact travel car home kitchen bath pet dog cat baby dad mom personalized custom cute unique vintage classic deluxe professional heavy quick easy multi non seasonal holiday christmas birthday anniversary stocking white black blue red green pink gold silver clear glass metal plastic paper foam memory weight weighted heated cooling massage shower hair skin face body foot back neck shoulder knee eye ear nose oral dental yoga gym fitness running hiking camping fishing golf tennis pickleball soccer basketball football baseball hockey ski snowboard bike motorcycle truck suv rv boat grill bbq pizza coffee tea wine beer whiskey cocktail water food snack candy chocolate hot cold iced brewing espresso air oil salt pepper spice sauce soup pasta rice bread cake cookie muffin donut ice yogurt milk juice soda energy protein vitamin supplement 2 3 4 5 6 8 10 12 16 20 24 30 32 40 48 50 60 100 the my your this that`.split(/\s+/));

/// Titles usually start with the brand; a generic first word is kept with the next one.
function brandOf(name) {
  const words = name.replace(/[^A-Za-z0-9&'’ .-]/g, ' ').split(/\s+/).filter(Boolean);
  if (/^amazon$/i.test(words[0] ?? '') && /^essentials$/i.test(words[1] ?? '')) return 'Amazon Essentials';
  const first = words[0] ?? 'Amazon';
  if (GENERIC.has(first.toLowerCase()) && words[1]) return `${first} ${words[1]}`;
  return first;
}

const USER_AGENT = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

const sleep = ms => new Promise(done => setTimeout(done, ms));

function titleCase(text) {
  return text.split(/\s+/).map((word, index, all) => {
    if (/[A-Z]/.test(word)) return word;
    if (index > 0 && index < all.length - 1 && SMALL.has(word)) return word;
    return word.charAt(0).toUpperCase() + word.slice(1);
  }).join(' ');
}

function slug(text) {
  return text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 60);
}

function count(raw) {
  const text = raw.replace(/,/g, '').replace(/[+)]/g, '').replace(/\(/g, '').trim();
  if (/k$/i.test(text)) return Math.round(Number(text.slice(0, -1)) * 1000);
  if (/m$/i.test(text)) return Math.round(Number(text.slice(0, -1)) * 1_000_000);
  return Number(text);
}

async function extract(page) {
  return page.evaluate(() => [...document.querySelectorAll('div[data-component-type="s-search-result"]')].map(card => ({
    asin: card.getAttribute('data-asin') || '',
    title: card.querySelector('h2')?.textContent?.replace(/\s+/g, ' ').trim() ?? '',
    text: card.innerText ?? '',
  })));
}

function product(card) {
  if (!/^[A-Z0-9]{10}$/.test(card.asin)) return null;
  const name = card.title.replace(/\s+/g, ' ').trim();
  if (name.length < 5 || /^sponsored/i.test(name)) return null;
  const price = card.text.match(/\$([0-9][0-9,]*\.[0-9]{2})/);
  const rating = card.text.match(/([0-9]\.[0-9])\s+out of 5 stars/);
  const reviews = card.text.match(/\(([0-9][0-9,.]*[KM]?)\)/)
    ?? card.text.match(/([0-9][0-9,.]*[KM]?)\s+(?:ratings|reviews)/);
  const bought = card.text.match(/([0-9][0-9,.]*[KM]?\+?)\s+bought in past month/i);
  if (!price || !rating || !reviews) return null;
  const price_cents = Math.round(Number(price[1].replace(/,/g, '')) * 100);
  const ratingValue = Number(rating[1]);
  const reviewCount = count(reviews[1]);
  if (!(price_cents > 0) || !(ratingValue > 0 && ratingValue <= 5) || !(reviewCount > 0)) return null;
  return {
    name: name.slice(0, 110),
    brand: brandOf(name).slice(0, 40),
    price_cents,
    rating: ratingValue,
    reviews: reviewCount,
    sales: bought ? count(bought[1]) : null,
    url: `https://www.amazon.com/dp/${card.asin}`,
  };
}

async function guide(page, subject) {
  const term = encodeURIComponent(subject).replace(/%20/g, '+');
  for (let attempt = 0; attempt < 2; attempt += 1) {
    try {
      await page.goto(`https://www.amazon.com/s?k=${term}`, { waitUntil: 'domcontentloaded', timeout: 60_000 });
      await page.waitForSelector('div[data-component-type="s-search-result"]', { timeout: 15_000 });
      const cards = await extract(page);
      const products = cards.map(product).filter(Boolean);
      const seen = new Set();
      const unique = [];
      for (const item of products.sort((a, b) => (b.sales ?? 0) - (a.sales ?? 0) || b.reviews - a.reviews)) {
        // Variants of one product share a brand and a price; keep only the best-ranked one.
        const key = `${item.brand}|${item.price_cents}`;
        if (seen.has(item.url) || seen.has(key)) continue;
        seen.add(item.url);
        seen.add(key);
        unique.push(item);
        if (unique.length >= 6) break;
      }
      if (unique.length >= 3) {
        return {
          id: slug(titleCase(subject)),
          label: titleCase(subject),
          query: subject,
          trend: null,
          products: unique,
        };
      }
    } catch {
      // A blocked or empty page is retried once, then the subject is dropped.
    }
    await sleep(3000);
  }
  return null;
}

function write(guides) {
  mkdirSync(dirname(OUT), { recursive: true });
  writeFileSync(OUT, `${JSON.stringify({
    built: '2026-12-02',
    source: 'Google Holiday 100 2026 and live gift searches; prices, ratings and review counts read from Amazon search pages at build time',
    guides,
  }, null, 2)}\n`);
}

async function main() {
  const seed = JSON.parse(readFileSync(QUERIES, 'utf8'));
  const subjects = [
    ...seed.holiday100.map(text => ({ text, trend: 'Google Holiday 100 2026' })),
    ...seed.occasions.map(text => ({ text, trend: null })),
  ];
  console.log(`subjects: ${subjects.length}, target: ${LIMIT}`);
  const browser = await chromium.launch({ headless: true, args: ['--disable-blink-features=AutomationControlled'] });
  const guides = [];
  const ids = new Set();
  let dropped = 0;
  let cursor = 0;

  async function worker(name) {
    const context = await browser.newContext({ userAgent: USER_AGENT, locale: 'en-US', timezoneId: 'America/Los_Angeles', viewport: { width: 1366, height: 900 } });
    const page = await context.newPage();
    await page.route('**/*', route => {
      const type = route.request().resourceType();
      if (type === 'image' || type === 'media' || type === 'font') return route.abort();
      return route.continue();
    });
    while (guides.length < LIMIT && cursor < subjects.length) {
      const index = cursor;
      cursor += 1;
      const { text, trend } = subjects[index];
      const found = await guide(page, text);
      if (!found) {
        dropped += 1;
        console.log(`skip ${index + 1}/${subjects.length} ${text}`);
      } else {
        if (ids.has(found.id)) found.id = `${found.id}-${index + 1}`;
        found.trend = trend;
        ids.add(found.id);
        guides.push(found);
        console.log(`guide ${guides.length}/${LIMIT} [${name}] ${found.label} · ${found.products.length} products`);
      }
      write(guides);
      await sleep(250 + Math.round(Math.random() * 350));
    }
    await context.close();
  }

  await Promise.all(Array.from({ length: WORKERS }, (_, index) => worker(String(index + 1))));
  await browser.close();
  guides.length = Math.min(guides.length, LIMIT);
  write(guides);

  const products = guides.reduce((sum, guide) => sum + guide.products.length, 0);
  const thin = guides.filter(item => item.products.length < 3).length;
  const holiday = guides.filter(item => item.trend).length;
  console.log(`\nwrote ${guides.length} guides, ${products} products, ${thin} thin, ${holiday} from Holiday 100, ${dropped} dropped`);
  let bad = 0;
  for (const item of guides) {
    const seen = new Set();
    for (const itemProduct of item.products) {
      if (!(itemProduct.price_cents > 0) || !/^https:\/\/www\.amazon\.com\/dp\/[A-Z0-9]{10}$/.test(itemProduct.url)) {
        console.log(`BAD ${item.id} ${itemProduct.name}`);
        bad += 1;
      }
      if (seen.has(itemProduct.url)) {
        console.log(`DUP ${item.id} ${itemProduct.url}`);
        bad += 1;
      }
      seen.add(itemProduct.url);
    }
  }
  console.log(bad === 0 ? 'validation ok' : `validation problems: ${bad}`);
}

main().catch(error => {
  console.error(error);
  process.exit(1);
});
