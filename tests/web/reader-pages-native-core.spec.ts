/// <reference types="node" />
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { Page } from '@playwright/test';
import type { DocumentAppearance, ImageReaderSettings } from '@mlearn/contracts';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { servePictures, writeBook, type Chapter } from './invented-book';
import { expect, installPackage, test, type NativeCore } from './journeys/fixture';

const english = 'org.mlearn.english', japanese = 'org.mlearn.japanese';
const sentences = ['The small boat left the harbour before the sun came up.', 'Nobody on the bridge said a word.',
  'A child counted the birds, and lost count, and began again.', 'Rain fell on the old roofs until the evening.',
  'She wrote a long letter to her brother and never sent it.', 'The train was late, as it had been every day that winter.'];
/** Numbered, so that no two pages read alike. */
const text = (from: number, count: number) => Array.from({ length: count }, (_, index) => `${from}.${index + 1} ${sentences[(from + index) % sentences.length]}`).join(' ');
const story: readonly Chapter[] = [
  { title: 'The harbour', paragraphs: Array.from({ length: 14 }, (_, index) => text(index, 2 + index % 5)) },
  { title: 'The picture', picture: true, paragraphs: Array.from({ length: 5 }, (_, index) => text(index + 3, 3)) },
  { title: 'The end', paragraphs: [text(1, 60), text(2, 2)] },
];
const lines = ['{小舟|こぶね}は{夜明|よあ}け{前|まえ}に{港|みなと}を{出|で}た。', '「もう{帰|かえ}ろう」と{彼|かれ}は{言|い}った。', '{橋|はし}の{上|うえ}では{誰|だれ}も{口|くち}をきかなかった。',
  '{子供|こども}は{鳥|とり}を{数|かぞ}え、{途中|とちゅう}で{分|わ}からなくなり、また{最初|さいしょ}から{数|かぞ}えた。', '{古|ふる}い{屋根|やね}に{夕方|ゆうがた}まで{雨|あめ}が{降|ふ}った。'];
const tale: readonly Chapter[] = [
  { title: '港', paragraphs: Array.from({ length: 16 }, (_, index) => Array.from({ length: 1 + index % 6 }, (_, at) => lines[(index + at) % lines.length]).join('')) },
  { title: '絵', picture: true, paragraphs: Array.from({ length: 4 }, (_, index) => lines[index] + lines[index + 1]) },
];
const plain = (chapters: readonly Chapter[]) => chapters.map(chapter => chapter.title
  + chapter.paragraphs.join('').replace(/\{([^|]+)\|[^}]+\}/g, '$1')).join('').replace(/\s/g, '');

const book = (page: Page) => page.getByRole('document', { name: 'Document text', exact: true });
const open = (page: Page) => book(page).locator('[data-page="open"]');
/** The text of each open page, in reading order, without spaces. */
const shown = (page: Page) => open(page).evaluateAll(pages => pages.map(node =>
  [...node.querySelectorAll('[data-source-start]')].map(leaf => leaf.textContent).join('').replace(/\s/g, '')));
async function settled(page: Page) {
  await expect(book(page)).not.toHaveAttribute('aria-busy');
  await expect(open(page).first()).toBeVisible();
  // A narrow strip says nothing once the page is ready.
  await expect(page.getByTestId('reader-status-text').filter({ hasNotText: 'Ready' })).toHaveCount(0);
}

/** Letters, readings, level marks and pictures that the edge of their page cuts. */
const cuts = (page: Page) => open(page).evaluateAll(pages => pages.flatMap(node => {
  const frame = node.getBoundingClientRect(), found: string[] = [];
  const outside = (box: DOMRect) => box.width > 0 && box.height > 0 && (box.left < frame.left - 0.5 || box.right > frame.right + 0.5
    || box.top < frame.top - 0.5 || box.bottom > frame.bottom + 0.5);
  const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT), range = document.createRange();
  for (let leaf = walker.nextNode(); leaf; leaf = walker.nextNode()) {
    range.selectNodeContents(leaf);
    if (!(leaf.textContent ?? '').trim() || leaf.parentElement?.tagName === 'RP') continue;
    if ([...range.getClientRects()].some(outside)) found.push(`${leaf.parentElement?.tagName}: ${leaf.textContent?.slice(0, 30)}`);
  }
  for (const mark of node.querySelectorAll('[data-level-star] svg')) if (outside(mark.getBoundingClientRect())) found.push('a level mark');
  if (node.querySelector('figcaption[role]')) found.push('a picture that is not there');
  for (const picture of node.querySelectorAll('img')) if (outside(picture.getBoundingClientRect())) found.push('a picture');
  return found;
}));

type Look = { readonly package: string; readonly settings?: Partial<ImageReaderSettings>; readonly appearance?: Partial<DocumentAppearance> };
async function openBook(page: Page, native: NativeCore, file: string, look: Look) {
  const client = createRuntimeBrowserClient(native);
  // A Reader that is still open would save its own place over this one.
  await page.goto('/');
  await expect(page.getByTestId('home-open-read')).toBeEnabled();
  const { source } = await client.openDocument(file, look.package);
  // Known again, a book opens where it was left.
  const [{ position }] = (await client.documentContents(source.id)).items;
  await client.checkpointDocument({ sourceId: source.id, contentRevision: source.contentRevision, appearance: { ...source.appearance, ...look.appearance }, position });
  if (look.settings) await client.saveImageReaderSettings(source.id, { ...await client.imageReaderSettings(source.id), ...look.settings });
  await page.goto(`/reader?id=${source.id}`);
  return source.id;
}
/** The first open passage can be seen in the rail, where there is one. */
const railFollows = (page: Page) => page.getByTestId('reader-page-rail').evaluateAll(rails => rails.every(rail => {
  const entry = rail.querySelector('[aria-pressed="true"]')?.getBoundingClientRect(), view = rail.getBoundingClientRect();
  return !!entry && entry.top > view.top - 1 && entry.top < view.bottom - 40;
}));
/** Turns to the end of the book. Every page is whole, and together they are the text of the book, once. */
async function readThrough(page: Page) {
  const next = page.getByRole('button', { name: 'Next page', exact: true });
  let read = '', turns = 0, pictures = 0;
  for (;;) {
    await settled(page);
    expect(await cuts(page), `after ${turns} turns`).toEqual([]);
    await expect.poll(() => railFollows(page), `the rail after ${turns} turns`).toBe(true);
    const now = await shown(page);
    read += now.join('');
    if (await open(page).locator('img').count()) {
      pictures++;
      // It stands with its heading.
      expect(now.some(value => /Thepicture|絵/.test(value)), `after ${turns} turns`).toBe(true);
    }
    if (await next.isDisabled()) { expect(pictures).toBe(1); return { read, turns }; }
    await book(page).press('PageDown');
    await expect.poll(() => shown(page)).not.toEqual(now);
    expect(++turns).toBeLessThan(400);
  }
}
async function withBooks(run: (directory: string) => Promise<void>) {
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-pages-'));
  try { await run(directory); } finally { await rm(directory, { recursive: true, force: true }); }
}

test('a text book gets pages where it is read, keeps them after a restart, and scrolls again from the same place @reader', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  await installPackage(page);
  await servePictures(page, nativeCore);
  await withBooks(async directory => {
    const file = path.join(directory, 'story.epub'), other = path.join(directory, 'other.epub');
    await writeBook(file, 'Story', story); await writeBook(other, 'Other', story.slice(1));
    const id = await openBook(page, nativeCore, file, { package: english });
    await expect(page.getByTestId('reader-document-ready')).toBeVisible();
    const controls = [/^Image fit/, /^Page layout/, /^Page order/].map(name => page.getByRole('combobox', { name }));
    for (const control of controls) await expect(control).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'First solo: First page alone', exact: true })).toHaveCount(0);

    // Somewhere inside a long paragraph, away from the start of the book.
    await page.getByTestId('reader-page-rail').getByText(/Rain fell/).first().click();
    const position = async () => (await createRuntimeBrowserClient(nativeCore).recentDocuments())[0].position!;
    await expect.poll(async () => (await position()).blockId).not.toBe('p0');
    await expect(page.getByTestId('reader-status-text')).toHaveText('Ready');
    const before = await position();

    await page.getByRole('button', { name: 'Themes & Settings', exact: true }).click();
    await page.getByRole('combobox', { name: /^Text layout/ }).click();
    await page.getByRole('option', { name: 'Pages', exact: true }).click();
    await settled(page);
    expect(await position()).toEqual(before);
    for (const control of controls) await expect(control).toBeVisible();
    await page.getByRole('button', { name: 'Close Themes & Settings', exact: true }).click();
    await expect(open(page)).toHaveCount(1);
    await controls[1].click();
    await page.getByRole('option', { name: 'Double Page', exact: true }).click();
    await expect(open(page)).toHaveCount(2);
    const x = async () => (await open(page).evaluateAll(pages => pages.map(node => node.getBoundingClientRect().x)));
    const [left, right] = await x();
    expect(left).toBeLessThan(right);
    await controls[2].click();
    await page.getByRole('option', { name: 'Pages R→L', exact: true }).click();
    await expect.poll(async () => { const [first, second] = await x(); return first > second; }).toBe(true);
    expect(await position()).toEqual(before);
    await settled(page);
    const spread = await shown(page);

    await nativeCore.crashRestart();
    await page.reload();
    await settled(page);
    expect(await shown(page)).toEqual(spread);

    // The choice belongs to the book.
    await openBook(page, nativeCore, other, { package: english });
    await expect(page.getByTestId('reader-document-ready')).toBeVisible();
    await expect(open(page)).toHaveCount(0);

    await page.goto(`/reader?id=${id}`);
    await settled(page);
    await page.getByRole('button', { name: 'Themes & Settings', exact: true }).click();
    await page.getByRole('combobox', { name: /^Text layout/ }).click();
    await page.getByRole('option', { name: 'Scroll', exact: true }).click();
    await expect(open(page)).toHaveCount(0);
    for (const control of controls) await expect(control).toHaveCount(0);
    await expect(page.getByTestId('reader-document-ready')).toBeVisible();
    await expect.poll(async () => (await position()).blockId).toBe(before.blockId);
  });
});

test('a page that holds only a picture is ready, and no words are asked for it @reader', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  await installPackage(page);
  await servePictures(page, nativeCore);
  await withBooks(async directory => {
    const file = path.join(directory, 'plate.epub');
    await writeBook(file, 'Plate', [{ title: 'The start', paragraphs: [text(0, 3)] }, { title: 'A plate', plate: true, paragraphs: [] }, { title: 'The end', paragraphs: [text(1, 40)] }]);
    const notice = page.getByTestId('reader-status-notice');
    let asked: string[] = [];
    page.on('request', request => {
      const text = request.url().endsWith('/invoke') ? request.postDataJSON()?.args?.request : null;
      const command = typeof text === 'string' ? JSON.parse(text) : null;
      if (command?.type === 'analyze_document') asked.push(command.position.resource);
    });
    /** The words after the picture are looked up last, so whatever the picture asks for was asked before. */
    const lookedUp = async () => {
      await expect.poll(() => asked).toContain('EPUB/c2.xhtml');
      expect(asked).not.toContain('EPUB/c1.xhtml');
    };
    for (const [width, height] of [[1280, 800], [390, 844]] as const) {
      await page.setViewportSize({ width, height });
      asked = [];
      await openBook(page, nativeCore, file, { package: english, settings: { paged: true, paired: false } });
      for (const holds of ['words', 'picture', 'words'] as const) {
        if (holds !== 'words' || await open(page).locator('img').count()) await book(page).press('PageDown');
        await expect(open(page).locator('img')).toHaveCount(holds === 'picture' ? 1 : 0);
        await settled(page);
        if (holds === 'picture') await lookedUp();
        if (width === 1280) await expect(page.getByTestId('reader-status-text')).toHaveText('Ready');
        await expect(notice).toHaveCount(0);
        if (holds === 'words') await expect(open(page).getByRole('button').first()).toBeVisible();
        else expect((await shown(page)).join('')).toBe('');
      }
    }
    // Beside a text, and in a book that scrolls.
    await page.setViewportSize({ width: 1280, height: 800 });
    for (const settings of [{ paged: true, paired: true, firstPageSingle: false }, { paged: false }]) {
      asked = [];
      await openBook(page, nativeCore, file, { package: english, settings });
      const picture = book(page).locator('img').first();
      await expect(picture).toBeVisible();
      if (!settings.paged) {
        await picture.evaluate(node => node.scrollIntoView({ block: 'start' }));
        await expect.poll(async () => (await createRuntimeBrowserClient(nativeCore).recentDocuments())[0].position?.resource).toBe('EPUB/c1.xhtml');
        await expect(page.getByTestId('reader-status-text')).toHaveText('Ready');
        await expect(notice).toHaveCount(0);
        await book(page).getByText('The end', { exact: true }).evaluate(node => node.scrollIntoView({ block: 'center' }));
      }
      await lookedUp();
      await expect(page.getByTestId('reader-status-text')).toHaveText('Ready');
      await expect(notice).toHaveCount(0);
    }
  });
});

for (const { name, chapters, vertical, looks } of [
  { name: 'horizontal', chapters: story, vertical: false, looks: [
    { width: 1280, height: 800, settings: { paired: true, firstPageSingle: true }, appearance: { font: 'serif' } },
    { width: 1280, height: 800, settings: { fit: 'width' }, appearance: { font: 'sans', fontSize: 48, lineHeight: 1 } },
    { width: 390, height: 844, settings: { paired: false }, appearance: { fontSize: 16 } },
    { width: 2200, height: 1200, settings: { paired: true, firstPageSingle: false }, appearance: { fontSize: 12, lineHeight: 1.2 } },
  ] },
  { name: 'vertical', chapters: tale, vertical: true, looks: [
    { width: 1280, height: 800, settings: { paired: true, firstPageSingle: true, direction: 'rtl' }, appearance: { font: 'serif' } },
    { width: 390, height: 844, settings: { paired: false }, appearance: { font: 'sans', fontSize: 20 } },
    { width: 1280, height: 800, settings: { fit: 'width', direction: 'rtl' }, appearance: { fontSize: 40, lineHeight: 1 } },
  ] },
] as const) test(`${name} pages cut nothing and hold the whole book once, in every size @reader`, async ({ page, nativeCore }) => {
  test.setTimeout(300_000);
  await installPackage(page, vertical ? /Japanese/ : /English/);
  await servePictures(page, nativeCore);
  await withBooks(async directory => {
    const file = path.join(directory, 'book.epub');
    await writeBook(file, 'Book', chapters, vertical);
    for (const { width, height, settings, appearance } of looks) await test.step(`${width} ${JSON.stringify({ ...settings, ...appearance })}`, async () => {
      await page.setViewportSize({ width, height });
      await openBook(page, nativeCore, file, { package: vertical ? japanese : english, settings: { fit: 'height', ...settings, paged: true }, appearance });
      await settled(page);
      await expect(open(page)).toHaveCount('firstPageSingle' in settings && !settings.firstPageSingle ? 2 : 1);
      expect((await readThrough(page)).read).toBe(plain(chapters));
    });
  });
});

test('the place stays through a new window and a new text size, and only the open pages count as met @reader', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  await installPackage(page);
  await servePictures(page, nativeCore);
  await withBooks(async directory => {
    const file = path.join(directory, 'story.epub');
    const passages = Array.from({ length: 40 }, (_, index) => `Passage ${index + 100} begins here. ${text(index, 3)}`);
    await writeBook(file, 'Story', [{ title: 'Numbers', paragraphs: passages }]);
    const kept: string[] = [];
    page.on('request', request => {
      const sent = request.postDataJSON()?.args?.request;
      if (typeof sent !== 'string' || !sent.includes('keep_meeting')) return;
      const id: string = JSON.parse(sent).meeting.source.id;
      kept.push(id.slice(id.lastIndexOf('/') + 1));
    });
    await openBook(page, nativeCore, file, { package: english, settings: { paged: true, paired: true, firstPageSingle: false } });
    await settled(page);
    const first = (await shown(page)).join('');
    let seen = first;
    const on = (value: string) => passages.flatMap((_, index) => value.includes(`Passage${index + 100}begins`) ? [`p${index + 1}`] : []);
    // A text counts as met once it stood there for a moment, which the app then saves.
    await expect.poll(() => kept).toEqual(expect.arrayContaining(on(first)));
    await book(page).press('PageDown');
    await expect.poll(async () => (await shown(page)).join('')).not.toBe(first);
    await settled(page);
    const start = (await shown(page)).join('').slice(0, 40);
    for (const [width, height] of [[700, 900], [390, 844], [2200, 1200], [1280, 800]]) {
      await page.setViewportSize({ width, height });
      await settled(page);
      await expect.poll(async () => (await shown(page)).join('').slice(0, 40), `at ${width}`).toBe(start);
      expect(await cuts(page), `at ${width}`).toEqual([]);
      seen += (await shown(page)).join('');
    }
    await page.getByRole('button', { name: 'Themes & Settings', exact: true }).click();
    for (const label of ['Larger text', 'Larger text', 'Smaller text']) {
      await page.getByRole('button', { name: label, exact: true }).click();
      await settled(page);
      expect((await shown(page)).join('').startsWith(start)).toBe(true);
      expect(await cuts(page)).toEqual([]);
      seen += (await shown(page)).join('');
    }
    await page.getByRole('button', { name: 'Home', exact: true }).first().click();
    const met = () => {
      const db = new DatabaseSync(path.join(nativeCore.profile, 'profile.sqlite3'), { readOnly: true });
      try { return new Set(db.prepare("SELECT json_extract(body,'$.from.id') AS id FROM event WHERE json_extract(body,'$.k')='meeting/1'").all().map(row => String(row.id))); }
      finally { db.close(); }
    };
    // All of the first spread, and nothing that never stood on an open page.
    const recorded = () => [...met()].map(from => from.slice(from.lastIndexOf('/') + 1)).filter(id => id !== 'p0');
    await expect.poll(recorded).toEqual(expect.arrayContaining(on(first)));
    expect(on(first).length).toBeGreaterThan(2);
    expect(on(seen).length).toBeLessThan(passages.length);
    expect(recorded().filter(id => !on(seen).includes(id))).toEqual([]);
  });
});

test('pages turn by key, click, wheel, swipe and button, over the end of a chapter and back @reader', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  await installPackage(page);
  await servePictures(page, nativeCore);
  await withBooks(async directory => {
    const file = path.join(directory, 'story.epub');
    await writeBook(file, 'Story', story);
    await openBook(page, nativeCore, file, { package: english, settings: { paged: true, fit: 'height' } });
    await settled(page);
    const box = (await book(page).boundingBox())!, middle = box.y + box.height / 2;
    const seen = [await shown(page)];
    await expect(page.getByRole('button', { name: 'Previous page', exact: true })).toBeDisabled();
    const touch = (from: number, to: number) => book(page).evaluate((node, { from, to, y }) => {
      const send = (type: string, x: number) => node.dispatchEvent(new PointerEvent(type,
        { pointerId: 7, pointerType: 'touch', isPrimary: true, bubbles: true, clientX: x, clientY: y }));
      send('pointerdown', from); send('pointerup', to);
    }, { from, to, y: middle });
    const wheel = async (delta: number) => { await page.mouse.move(box.x + box.width / 2, middle); await page.mouse.wheel(0, delta); };
    const ways: readonly (readonly [string, () => Promise<unknown>, () => Promise<unknown>])[] = [
      ['key', () => book(page).press('ArrowRight'), () => book(page).press('ArrowLeft')],
      ['click', () => page.mouse.click(box.x + box.width - 12, middle), () => page.mouse.click(box.x + 12, middle)],
      ['wheel', () => wheel(120), () => wheel(-120)],
      ['swipe', () => touch(box.x + 600, box.x + 300), () => touch(box.x + 300, box.x + 600)],
      ['button', () => page.getByRole('button', { name: 'Next page', exact: true }).click(), () => page.getByRole('button', { name: 'Previous page', exact: true }).click()],
    ];
    // Forward one page by each way, twice over, which passes the end of the first chapter; then back the same way.
    const turns = [...ways, ...ways];
    for (const [way, forward] of turns) {
      await forward();
      await expect.poll(() => shown(page), way).not.toEqual(seen[seen.length - 1]);
      await settled(page);
      seen.push(await shown(page));
    }
    expect(seen.flat().join('')).toContain('Thepicture');
    for (let index = turns.length - 1; index >= 0; index--) {
      await turns[index][2]();
      await expect.poll(() => shown(page), `back by ${turns[index][0]}`).toEqual(seen[index]);
      await settled(page);
      await expect.poll(() => railFollows(page), `the rail, back by ${turns[index][0]}`).toBe(true);
    }
    // Without a way back in memory the page before is worked out from the text.
    await page.getByTestId('reader-page-rail').getByText(/^The picture/).first().click();
    await expect.poll(async () => (await shown(page)).join('')).toContain('Thepicture');
    await settled(page);
    await book(page).press('PageUp');
    await expect.poll(async () => (await shown(page)).join('')).not.toContain('Thepicture');
    await settled(page);
    expect(await cuts(page)).toEqual([]);
    expect(plain(story.slice(0, 1)).endsWith((await shown(page)).join(''))).toBe(true);
  });
});
