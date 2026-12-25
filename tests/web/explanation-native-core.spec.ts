/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Browser, Locator, Page } from '@playwright/test';
import { test, expect, attachNativeCore, createVideo, execute, installPackage, type NativeCore } from './journeys/fixture';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';

const english = 'org.mlearn.english';
const japanese = 'org.mlearn.japanese';
const inspector = (page: Page) => page.getByTestId('inspector-panel');
const panel = (page: Page) => page.getByTestId('explanation-panel');
const status = (page: Page) => page.getByTestId('explanation-status');
const answer = ['Translation: The children went home on foot.', 'Explanation: Children is the plural of child.'].join('\n');
const grammar = ['Grammar:', '- “-ren”: an old plural ending.', '- “walked”: the past of walk.'].join('\n');

async function box(target: Locator) {
  const found = await target.boundingBox();
  if (!found) throw new Error('This is not laid out');
  return found;
}
type Box = Awaited<ReturnType<typeof box>>;
const apart = (a: Box, b: Box) => a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;

async function useProvider(native: NativeCore) {
  const client = createRuntimeBrowserClient(native);
  const { revision } = await client.conversationProvider();
  await execute(native, { type: 'conversation', command: { action: 'save_provider_settings', commandId: randomUUID(),
    expectedRevision: revision, endpoint: `${native.url}/v1`, model: 'fixture-local' } });
  return client;
}
async function explain(page: Page) {
  await inspector(page).getByRole('button', { name: 'Explain', exact: true }).click();
  await expect(panel(page)).toBeVisible();
  await expect(page.getByRole('dialog', { name: /^AI Explanation - / })).toBeAttached();
  await expect(inspector(page)).toHaveCount(0);
}
/** A pointer window, or a touch screen on the same runtime. */
async function at(width: number, page: Page, browser: Browser, native: NativeCore, run: (view: Page) => Promise<void>) {
  if (width >= 720) { await page.setViewportSize({ width, height: 900 }); await run(page); return; }
  const context = await browser.newContext({ baseURL: new URL(page.url()).origin, viewport: { width, height: 844 }, hasTouch: true, isMobile: true });
  try {
    const phone = await context.newPage();
    phone.setDefaultTimeout(20_000);
    await attachNativeCore(phone, native);
    await run(phone);
    await phone.unrouteAll({ behavior: 'wait' });
  } finally { await context.close(); }
}

for (const width of [1280, 390]) {
test(`an explanation keeps its place while written, stopped, finished, failed and refreshed, and gives the Inspector back, at ${width}px @reader @inspector`, async ({ page, browser, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(20_000);
  await installPackage(page);
  const client = await useProvider(nativeCore);
  const { source } = await client.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), english);
  await at(width, page, browser, nativeCore, async view => {
    await view.goto(`/reader?id=${source.id}`);
    await view.getByRole('button', { name: /^Children: / }).first().click();
    nativeCore.providerText(answer);
    nativeCore.providerMode('hold');
    await explain(view);
    await expect(status(view)).toContainText('Writing…');
    await expect(view.getByTestId('explanation-translation')).toContainText('The children went home on foot.');
    const place = await box(panel(view));
    if (width === 390) expect(place.y + place.height).toBe(844);
    // The one thing it does and the one action stand in the footer; nothing it shows moves or resizes the panel.
    const settled = async (sentence: string | RegExp, actions: string[]) => {
      await expect(status(view)).toContainText(sentence);
      await expect(status(view).getByRole('button')).toHaveText(actions);
      for (const action of await status(view).getByRole('button').all()) await expect(action).toBeInViewport({ ratio: 1 });
      expect(await box(panel(view))).toEqual(place);
      await expect(inspector(view)).toHaveCount(0);
    };
    await settled('Writing…', ['Stop']);
    const closed = nativeCore.nextProviderClose();
    await status(view).getByRole('button', { name: 'Stop explanation', exact: true }).click();
    await closed;
    await settled('This explanation was stopped.', ['Try again']);
    await expect(view.getByTestId('explanation-translation')).toContainText('The children went home on foot.');

    // The Inspector comes back as it was, and reopening a stopped explanation asks nobody.
    await panel(view).getByRole('button', { name: 'Close Explanation', exact: true }).click();
    await expect(panel(view)).toHaveCount(0);
    await expect(inspector(view).getByRole('button', { name: 'Known', exact: true })).toBeVisible();
    await explain(view);
    await settled('This explanation was stopped.', ['Try again']);
    expect(nativeCore.metadata().providerRequests).toBe(1);

    nativeCore.providerMode('complete');
    await status(view).getByRole('button', { name: 'Try again', exact: true }).click();
    await settled('Generated on this device', []);
    await expect(view.getByTestId('explanation-meaning')).toContainText('Children is the plural of child.');
    await expect(view.getByTestId('explanation-grammar')).toHaveCount(0);

    // A refresh whose connection is lost.
    const lose = async (route: import('@playwright/test').Route) => {
      const request = route.request().postDataJSON()?.args?.request;
      if (typeof request === 'string' && JSON.parse(request).command?.action === 'explain') await route.abort('failed');
      else await route.fallback();
    };
    await view.route(`${nativeCore.url}/invoke`, lose);
    await panel(view).getByRole('button', { name: 'Explain again', exact: true }).click();
    await settled('This explanation didn’t finish.', ['Try again', 'Details']);
    await view.unroute(`${nativeCore.url}/invoke`, lose);
    nativeCore.providerText(`${answer}\n${grammar}`);
    await status(view).getByRole('button', { name: 'Try again', exact: true }).click();
    await settled('Generated on this device', []);
    await expect(view.getByTestId('explanation-grammar-point')).toHaveCount(2);
    expect(nativeCore.metadata().providerRequests).toBe(3);
  });
});
}

test('a failure read in the explanation is not said again in the Inspector it gives back, and stays to be tried again @reader @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(90_000);
  page.setDefaultTimeout(20_000);
  await installPackage(page);
  const client = await useProvider(nativeCore);
  const { source } = await client.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), english);
  await page.goto(`/reader?id=${source.id}`);
  await page.getByRole('button', { name: /^Children: / }).first().click();
  nativeCore.providerMode('fail');
  await explain(page);
  const failure = 'This explanation didn’t finish.';
  await expect(status(page)).toContainText(failure);
  await panel(page).getByRole('button', { name: 'Close Explanation', exact: true }).click();
  await expect(inspector(page).getByRole('button', { name: 'Explain', exact: true })).toBeVisible();
  await expect(inspector(page).getByText(failure, { exact: true })).toHaveCount(0);
  nativeCore.providerMode('complete');
  await explain(page);
  await status(page).getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(status(page)).toContainText('Generated on this device');
});

test('the source beside an explanation stays in use, and another word takes its place @reader @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(90_000);
  page.setDefaultTimeout(20_000);
  await installPackage(page);
  const client = await useProvider(nativeCore);
  const { source } = await client.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), english);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`/reader?id=${source.id}`);
  const word = page.getByRole('button', { name: /^Children: / }).first();
  await word.click();
  await explain(page);
  await expect(panel(page).locator('[data-marked]')).toHaveText('Children');
  const [shown, explained, next] = await Promise.all([box(panel(page)), box(word), box(page.getByRole('button', { name: /^walked: / }).first())]);
  expect(shown.x).toBeLessThan(1280 / 3);
  expect(shown.width).toBeCloseTo(1280 / 3, 0);
  expect(apart(shown, explained) && apart(shown, next)).toBe(true);
  await page.getByRole('button', { name: /^walked: / }).first().click({ timeout: 5_000 });
  await expect(inspector(page)).toContainText('walk');
  await expect(panel(page)).toHaveCount(0);
});

test('an explanation of a word on a page image stays beside the magnifier @reader @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(150_000);
  page.setDefaultTimeout(20_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-explained-page-'));
  try {
    // A page with one bubble of upright text, and what a recognizer read in it.
    const text = 'お前に関係ないだろ';
    const drawn = { width: 900, height: 1280, x: 130, y: 460, size: 40 };
    const png = await page.evaluate(({ text, drawn }) => {
      const canvas = document.createElement('canvas');
      canvas.width = drawn.width; canvas.height = drawn.height;
      const context = canvas.getContext('2d')!;
      context.fillStyle = '#fff'; context.fillRect(0, 0, drawn.width, drawn.height);
      context.fillStyle = '#111'; context.font = `${drawn.size}px sans-serif`; context.textBaseline = 'top';
      [...text].forEach((glyph, index) => context.fillText(glyph, drawn.x, drawn.y + index * drawn.size));
      return canvas.toDataURL('image/png').split(',')[1];
    }, { text, drawn });
    const file = path.join(directory, '1.png');
    await writeFile(file, Buffer.from(png, 'base64'));
    await installPackage(page, /Japanese/);
    const client = await useProvider(nativeCore);
    const { source } = await client.importImages([file], 'Rooftop', japanese);
    const { resourceId } = await client.imagePage(source.id, 0);
    const provider = { id: 'prepared', label: 'Prepared', revision: '1', availability: 'ready', languages: ['ja'], scripts: ['Jpan'],
      languageProvenance: 'Prepared for this test', reason: null };
    const request = { requestId: randomUUID(), sourceId: source.id, contentRevision: source.contentRevision, resourceId,
      providerId: provider.id, recognitionLanguages: [], crop: null };
    expect(await execute(nativeCore, { type: 'plan_ocr', request })).toMatchObject({ type: 'ocr_plan' });
    const corner = (x: number, y: number) => ({ x: x / drawn.width, y: y / drawn.height });
    const bottom = drawn.y + [...text].length * drawn.size;
    expect(await execute(nativeCore, { type: 'complete_ocr', result: { requestId: request.requestId, provider, width: drawn.width,
      height: drawn.height, crop: null, regions: [{ id: 'bubble', text, language: 'ja', orientation: 'vertical-rl', readingOf: null,
        candidates: [{ text, confidence: 0.9 }], quad: { topLeft: corner(drawn.x, drawn.y), topRight: corner(drawn.x + drawn.size, drawn.y),
          bottomRight: corner(drawn.x + drawn.size, bottom), bottomLeft: corner(drawn.x, bottom) } }] } })).toMatchObject({ type: 'ocr_page' });

    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`/reader?id=${source.id}`);
    await page.getByRole('button', { name: /^関係: / }).click();
    await explain(page);
    await expect(page.getByTestId('explanation-translation')).toContainText('お前(まえ)に関係(かんけい)ないだろ');
    await expect(panel(page).locator('[data-marked]')).toContainText('関係');
    const picture = await box(page.getByRole('img', { name: 'Page 1', exact: true }));
    const bubble = page.locator('[data-ocr-region="bubble"]');
    expect(apart(await box(panel(page)), await box(bubble))).toBe(true);

    await page.mouse.move(picture.x + picture.width * 0.8, picture.y + picture.height * 0.5);
    await page.keyboard.down('z');
    await expect(page.getByRole('img', { name: 'Source image magnifier', exact: true })).toBeVisible();
    await expect(panel(page)).toBeVisible();
    await page.keyboard.up('z');
    await expect(page.getByRole('button', { name: /^関係: / })).toBeVisible();
    await expect(panel(page)).toBeVisible();
  } finally { await rm(directory, { recursive: true, force: true }); }
});

test('an explanation in Watch ends above the subtitle it is about while the film goes on @watch @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(20_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-explained-film-'));
  try {
    await installPackage(page);
    const video = path.join(directory, 'Harbour.webm');
    const subtitles = path.join(directory, 'Harbour.srt');
    await createVideo(video);
    await writeFile(subtitles, '1\n00:00:00,000 --> 00:01:00,000\ncat dog tree\n');
    const opened = await execute(nativeCore, { type: 'open_source', path: video, packageId: english });
    const sourceId = opened.window.source.id;
    await execute(nativeCore, { type: 'attach_subtitles', sourceId, path: subtitles });
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    const word = page.getByTestId('subtitle-window').getByRole('button', { name: /^cat: / });
    await word.click();
    // Without a provider the film stays, and the provider is set up over it.
    await inspector(page).getByRole('button', { name: 'Explain', exact: true }).click();
    await inspector(page).getByRole('button', { name: 'Set up provider', exact: true }).click();
    const provider = page.getByRole('dialog', { name: 'Conversation provider', exact: true });
    await provider.getByRole('textbox', { name: 'Chat completions endpoint', exact: true }).fill(`${nativeCore.url}/v1`);
    await provider.getByRole('textbox', { name: 'Model', exact: true }).fill('fixture-local');
    await provider.getByRole('button', { name: 'Save endpoint and model', exact: true }).click();
    await expect(inspector(page).getByRole('button', { name: 'Set up provider', exact: true, includeHidden: true })).toHaveCount(0);
    await provider.getByRole('button', { name: 'Close', exact: true }).click();
    await explain(page);
    await expect(panel(page).locator('[data-marked]')).toHaveText('cat');
    const [shown, line] = await Promise.all([box(panel(page)), box(word)]);
    expect(shown.y + shown.height).toBeLessThanOrEqual(line.y);
    // The player under the panel's empty side still answers.
    const player = page.getByLabel('Local video player', { exact: true });
    const paused = await player.evaluate((node: HTMLVideoElement) => node.paused);
    await page.getByTestId('media-controls').getByRole('button', { name: paused ? 'Play' : 'Pause', exact: true }).click({ timeout: 5_000 });
    await expect.poll(() => player.evaluate((node: HTMLVideoElement) => node.paused)).toBe(!paused);
    await expect(panel(page)).toBeVisible();
  } finally { await rm(directory, { recursive: true, force: true }); }
});
