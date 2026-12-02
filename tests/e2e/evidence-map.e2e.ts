import { test, expect } from '@playwright/test';

type Camera = {
  label?: string; name?: string; weight_g: number | null; megapixels: number | null; fps_4k: number | null;
  ibis_stops: number | null; price_cents: number | null; price_source: string | null; spec_source: string;
  evidence: { predicate: string; summary: string; source_url?: string }[];
};
type GuideView = {
  resolution: { constraints: { priority: string | null; budget_max_usd_cents: number | null } | null; assumptions: { note: string }[] };
  ranking: {
    candidates: { subject_id: string; score: number; coverage_percent: number; uncertain: string[] }[];
    excluded: { subject_id: string; reason: string }[];
    weights: { criterion: string; weight_percent: number }[];
  };
  catalog: Record<string, Camera>;
  sources: { url: string; publisher?: string; subject_id?: string }[];
  coverage?: { unknowns: string[] };
};

async function buildSavedGuide(page: import('@playwright/test').Page, intent: string) {
  await page.goto('/cameras');
  await page.getByLabel('Research operator token').fill('e2e-fixture-operator-token');
  await page.getByRole('button', { name: 'Enable research' }).click();
  await expect(page.getByText('Research enabled · test mode')).toBeVisible();
  await page.getByLabel('What are you looking for?').fill(intent);
  await page.getByRole('button', { name: 'Find my camera' }).click();
  await page.getByRole('combobox', { name: 'Budget', exact: true }).selectOption('skip');
  await page.getByRole('button', { name: 'Compare cameras' }).click();
  await page.getByRole('button', { name: 'Build sourced guide' }).click();
  await expect(page).toHaveURL(/\/g\/[a-z0-9-]+$/);
  const id = new URL(page.url()).pathname.split('/').pop()!;
  const view = await page.evaluate(async guideId => (await (await fetch(`/api/get_guide/${guideId}`)).json()).view as GuideView, id);
  return { id, view };
}

const escapeRegExp = (text: string) => text.replaceAll(/[.*+?^${}()|[\]\\]/g, '\\$&');

test('evidence map draws intent, criteria, products, sources and honest gaps from the saved guide', async ({ page }) => {
  const { view } = await buildSavedGuide(page, 'camera for photos, image quality');
  const map = page.getByLabel('Evidence map', { exact: true });
  await expect(map.getByRole('heading', { level: 2 })).toBeVisible();

  const products = view.ranking.candidates.length + view.ranking.excluded.length;
  const evidence = Object.values(view.catalog).flatMap(camera => camera.evidence);
  await expect(map.locator('[data-node-kind="intent"]')).toHaveCount(1);
  await expect(map.locator('[data-node-kind="criterion"]')).toHaveCount(view.ranking.weights.length);
  await expect(map.locator('[data-node-kind="product"]')).toHaveCount(products);
  await expect(map.locator('[data-node-kind="evidence"]')).toHaveCount(evidence.length);
  await expect(map.locator('[data-node-kind="source"]')).toHaveCount(view.sources.length);

  // Every connection is a real drawn path that ends in an arrowhead.
  const edges = map.locator('path[data-testid="evidence-map-edge"]');
  await expect(edges).not.toHaveCount(0);
  const geometry = await edges.evaluateAll(paths => paths.map(path => ({
    d: path.getAttribute('d') ?? '',
    marker: path.getAttribute('marker-end') ?? '',
    state: path.getAttribute('data-state'),
    length: (path as SVGPathElement).getTotalLength(),
  })));
  for (const edge of geometry) {
    expect(edge.marker).toMatch(/^url\(#map-arrow/);
    expect(edge.d).toMatch(/^M[\d.-]+,[\d.-]+ C/);
    expect(edge.length).toBeGreaterThan(8);
  }
  // A criterion with no accepted evidence is a dashed, still-directed edge — not a hidden gap.
  const uncertain = view.ranking.candidates.flatMap(candidate => candidate.uncertain).length;
  expect(geometry.filter(edge => edge.state === 'unknown')).toHaveLength(uncertain);

  // Missing specs and offers stay visible as gaps; nothing invents a value.
  const missingIbis = Object.values(view.catalog).filter(camera => camera.ibis_stops === null).length;
  await expect(map.locator('[data-node-kind="gap"][data-gap="ibis"]')).toHaveCount(missingIbis);
  await expect(map.getByRole('button', { name: /^Still missing IBIS stops/ }).first()).toContainText('No comparable rating');
  const missingOffer = Object.values(view.catalog).filter(camera => camera.price_cents === null || camera.price_source === null).length;
  await expect(map.locator('[data-node-kind="gap"][data-gap="offer"]')).toHaveCount(missingOffer);
  await expect(map.getByText(/\$\d/)).toHaveCount(0);
  await expect(map).toContainText('Coverage is not confidence');
  // A source licence is its short name, not the long URL that used to spill out of the card.
  await expect(map.locator('[data-node-kind="source"]').first()).not.toContainText('https://');
  await expect(map).toContainText('a page saying something is not proof');

  // The top-ranked candidate is the initial selection, with its coverage stated as coverage.
  const detail = map.getByRole('region', { name: 'Node detail' });
  const top = view.ranking.candidates[0];
  await expect(detail).toContainText(view.catalog[top.subject_id].label!);
  await expect(detail).toContainText(`${top.coverage_percent}% known`);

  // Keyboard selection: Enter and Space both activate a focused node.
  const sony = map.getByRole('button', { name: /^Product Sony a6700/ });
  await sony.focus();
  await page.keyboard.press('Enter');
  await expect(sony).toHaveAttribute('aria-pressed', 'true');
  await expect(detail).toContainText('Sony a6700');
  const canon = map.getByRole('button', { name: /^Product Canon EOS R50/ });
  await canon.focus();
  await page.keyboard.press(' ');
  await expect(canon).toHaveAttribute('aria-pressed', 'true');
  await expect(detail).toContainText('Canon EOS R50');

  // Selecting evidence shows the recorded excerpt and its original source link.
  const fact = view.catalog['sony-a6700-body'].evidence[0];
  const factNode = map.getByRole('button', { name: /^Fact Weight Sony a6700/ });
  await factNode.focus();
  await page.keyboard.press('Enter');
  await expect(detail).toContainText(fact.summary);
  await expect(detail.getByRole('link', { name: /Open source/ })).toHaveAttribute('href', fact.source_url!);

  const source = view.sources.find(entry => entry.url === fact.source_url)!;
  const article = view.catalog[source.subject_id!]!.label!;
  const sourceNode = map.getByRole('button', { name: new RegExp(`^Source ${escapeRegExp(article)} article`) });
  await sourceNode.focus();
  await page.keyboard.press('Enter');
  await expect(detail.getByRole('link', { name: /Open source/ })).toHaveAttribute('href', source.url);

  // The intent's limitations are one click away, so selecting it never opens a wall of prose.
  const intentNode = map.getByRole('button', { name: /^You asked What you asked for/ });
  await intentNode.focus();
  await page.keyboard.press('Enter');
  const more = detail.locator('details.map-detail-more');
  await expect(more.getByText('What this run cannot promise')).toBeVisible();
  expect(await more.evaluate(element => (element as HTMLDetailsElement).open)).toBe(false);

  // The readable list is an equivalent of the drawn map, including every excerpt and source.
  const details = map.locator('details.map-list');
  if (!(await details.evaluate(element => element.hasAttribute('open')))) await map.getByText('Read the map as a list').click();
  const list = map.getByLabel('Evidence map as a list');
  await expect(list).toBeVisible();
  for (const item of evidence) await expect(list).toContainText(item.summary.slice(0, 48));
  for (const entry of view.sources) await expect(list.locator(`a[href="${entry.url}"]`)).toHaveCount(1);
  await expect(list).toContainText('No comparable rating');
  await expect(list).toContainText('No retailer offer acquired');
});

test('evidence map stays inside a 390px phone and keeps nodes keyboard-selectable', async ({ page }) => {
  const { id } = await buildSavedGuide(page, 'camera for travel video, video quality');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`/g/${id}`);
  const map = page.getByLabel('Evidence map', { exact: true });
  await expect(map).toBeVisible();
  // The readable list is the phone-first view, so it starts open.
  const list = map.getByLabel('Evidence map as a list');
  await expect(list).toBeVisible();
  await expect(list.getByRole('listitem').first()).toBeVisible();

  // The sideways scroll is announced, so a cut-off column never looks like a lost one.
  await expect(map.getByText(/Swipe the map sideways/)).toBeVisible();

  const layout = await page.evaluate(() => {
    const box = document.querySelector<HTMLElement>('[data-testid="evidence-map-scroll"]');
    return {
      documentWidth: document.documentElement.scrollWidth,
      viewportWidth: window.innerWidth,
      box: box ? { client: box.clientWidth, scroll: box.scrollWidth } : null,
    };
  });
  expect(layout.documentWidth).toBeLessThanOrEqual(layout.viewportWidth);
  expect(layout.box).not.toBeNull();
  expect(layout.box!.scroll).toBeGreaterThan(layout.box!.client);

  const node = map.locator('[data-node-kind="product"]').first();
  await node.focus();
  await page.keyboard.press('Enter');
  await expect(map.getByRole('region', { name: 'Node detail' })).toContainText('% known');
});
