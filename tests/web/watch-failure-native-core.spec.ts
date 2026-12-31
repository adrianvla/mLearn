/// <reference types="node" />
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Locator, Page, Route } from '@playwright/test';
import { test, expect, execute, type NativeCore } from './journeys/fixture';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { builtInThemes } from '../../packages/theme/src/theme';
import { box, film, line, open, seek } from './watch-film';

const bar = (page: Page) => page.getByTestId('media-controls');
const alerts = (page: Page) => page.getByRole('alert');
const retries = (page: Page) => page.getByRole('button', { name: /^Retry/ });

/** The connection breaks: every request, or those of the named types, never arrives. */
async function broken(page: Page, ...types: string[]) {
  const handler = (route: Route) => !types.length || types.some(type => route.request().postData()?.includes(type))
    ? route.abort('internetdisconnected') : route.fallback();
  await page.route('**/invoke', handler);
  return () => page.unroute('**/invoke', handler);
}
async function choose(page: Page, name: string) {
  await bar(page).getByRole('button', { name: 'More', exact: true }).click();
  await page.getByRole('menuitem', { name, exact: true }).click();
}
/** Where the bar, everything in it and the subtitle stand. */
const places = (page: Page) => page.evaluate(() => {
  const controls = document.querySelector('[data-testid="media-controls"]');
  const nodes = [controls, document.querySelector('[data-testid="subtitle-window"]'),
    ...controls?.querySelectorAll('button:not([aria-label^="Retry"]), [role="combobox"], input') ?? []];
  return nodes.map(node => {
    const { x, y, width, height } = node!.getBoundingClientRect();
    return [node!.getAttribute('aria-label')?.replace(/:.*/, '') ?? node!.getAttribute('data-testid'), ...[x, y, width, height].map(Math.round)];
  });
});
const apart = (a: { x: number; y: number; width: number; height: number }, b: typeof a) =>
  a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;
/** The lowest contrast of a text against the pixels really behind it. */
async function worstContrast(page: Page, target: Locator) {
  const text = await target.evaluate(node => {
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    const found = walker.nextNode();
    if (!found?.parentElement) throw new Error('There is no text');
    const range = document.createRange(); range.selectNodeContents(found);
    const { x, y, width, height } = range.getBoundingClientRect();
    const colour = getComputedStyle(found.parentElement).color;
    found.parentElement.style.setProperty('-webkit-text-fill-color', 'transparent');
    return { colour, clip: { x, y, width, height } };
  });
  const picture = (await page.screenshot({ clip: text.clip, animations: 'disabled' })).toString('base64');
  await target.evaluate(node => { for (const part of [node, ...node.querySelectorAll('*')]) if (part instanceof HTMLElement) part.style.removeProperty('-webkit-text-fill-color'); });
  return page.evaluate(async ({ picture, colour }) => {
    const image = await createImageBitmap(await (await fetch('data:image/png;base64,' + picture)).blob());
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext('2d')!; context.drawImage(image, 0, 0);
    const light = (channels: ArrayLike<number>) => [0.2126, 0.7152, 0.0722].reduce((sum, weight, index) => {
      const value = channels[index] / 255;
      return sum + weight * (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
    }, 0);
    const ink = light((colour.match(/[\d.]+/g) ?? []).map(Number));
    const { data } = context.getImageData(0, 0, image.width, image.height);
    let worst = 21;
    for (let at = 0; at < data.length; at += 4) {
      const behind = light(data.subarray(at, at + 3));
      worst = Math.min(worst, (Math.max(ink, behind) + 0.05) / (Math.min(ink, behind) + 0.05));
    }
    return worst;
  }, { picture, colour: text.colour });
}
async function speed(page: Page, rate: string) {
  await bar(page).getByRole('combobox', { name: /^Playback rate/ }).click();
  await page.getByRole('option', { name: rate, exact: true }).click();
}
const saved = async (native: NativeCore) => (await execute(native, { type: 'recent_sources' })).sources[0];

let directory = '';
test.beforeEach(async ({ page }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(20_000);
  directory = await mkdtemp(path.join(tmpdir(), 'mlearn-watch-failure-'));
});
test.afterEach(async () => { await rm(directory, { recursive: true, force: true }); });

for (const [size, use] of [['1280x900', { viewport: { width: 1280, height: 900 } }],
  ['390x844 with touch', { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true }]] as const)
  test.describe(`Watch failures at ${size}`, () => {
    test.use(use);

    test('a speed that was not saved is said once with its Retry, and the bar and the subtitle stay where they are @watch', async ({ page, nativeCore }) => {
      await open(page, await film(page, nativeCore, directory));
      await page.mouse.move(use.viewport.width / 2, 200);
      const before = await places(page);
      const mended = await broken(page);
      await speed(page, '1.5×');
      await expect(alerts(page).filter({ hasText: 'This playback setting wasn’t saved.' })).toBeVisible();
      await expect(retries(page)).toHaveCount(1);
      await expect(alerts(page)).toHaveCount(1);
      expect(await places(page)).toEqual(before);
      const notice = await box(page.getByTestId('playback-preference-error'));
      expect(apart(notice, await box(line(page))), 'the notice leaves the subtitle free').toBe(true);
      expect(notice.x >= 0 && notice.x + notice.width <= use.viewport.width).toBe(true);
      await mended();
      await retries(page).click();
      await expect(alerts(page)).toHaveCount(0);
      await expect(bar(page).getByRole('combobox', { name: 'Playback rate: 1.5×', exact: true })).toBeVisible();
      expect((await saved(nativeCore)).playbackRate).toBe(1.5);
    });

    test('an offset that was not saved is said once under its capsule, and Retry moves it by one line only @watch', async ({ page, nativeCore }) => {
      await open(page, await film(page, nativeCore, directory));
      await choose(page, 'Subtitle synchronization');
      const offset = page.getByRole('button', { name: /^Subtitle offset/ });
      await expect(offset).toBeVisible();
      const before = await places(page);
      // The change arrives, but its answer does not: a second one would go on to the line after it.
      let lost = false;
      await page.route('**/invoke', async route => {
        if (lost || !route.request().postData()?.includes('align_subtitle_offset')) return route.fallback();
        lost = true;
        await route.fetch();
        await route.abort('internetdisconnected');
      });
      await page.getByRole('button', { name: 'Align next subtitle', exact: true }).click();
      const sentence = alerts(page).filter({ hasText: 'This playback setting wasn’t saved.' });
      await expect(sentence).toBeVisible();
      await expect(alerts(page)).toHaveCount(1);
      await expect(retries(page)).toHaveCount(1);
      expect(await places(page)).toEqual(before);
      const [capsule, notice] = await Promise.all([box(offset), box(page.getByTestId('playback-preference-error'))]);
      expect(notice.y - (capsule.y + capsule.height), 'the notice stands under its capsule').toBeLessThan(40);
      expect(apart(notice, await box(line(page)))).toBe(true);
      await retries(page).click();
      await expect(alerts(page)).toHaveCount(0);
      await expect(offset).toHaveAccessibleName(/20\.00|20000/);
      expect((await saved(nativeCore)).subtitleOffsetMs).toBe(20_000);
      // On the last line there is no next one: a plain answer, and no Retry that could never succeed.
      await page.getByRole('button', { name: 'Align next subtitle', exact: true }).click();
      await expect(alerts(page)).toHaveText('There is no next line.');
      await expect(retries(page)).toHaveCount(0);
      await page.getByRole('button', { name: 'Hide synchronization', exact: true }).click();
      await expect(alerts(page)).toHaveCount(0);
    });

    for (const panel of ['Transcript', 'Vocabulary'] as const)
      test(`one outage with ${panel} open is said once, with one Retry that repeats everything @watch @material`, async ({ page, nativeCore }) => {
        await open(page, await film(page, nativeCore, directory));
        const mended = await broken(page);
        await choose(page, panel);
        const sidebar = page.getByRole('dialog', { name: panel, exact: true });
        await expect(sidebar.getByRole('alert')).toBeVisible();
        await expect(alerts(page)).toHaveCount(1);
        await expect(retries(page)).toHaveCount(1);
        await expect(sidebar.getByText(/^\d+ words?$/)).toHaveCount(0);
        await expect(sidebar.getByRole('button', { name: /source|video|^Capture all/ })).toHaveCount(0);
        await mended();
        await retries(page).click();
        await expect(alerts(page)).toHaveCount(0);
        await expect(sidebar.getByRole('button', { name: 'Capture cat', exact: true })).toBeVisible();
        if (panel === 'Vocabulary') await expect(sidebar.getByText('6 words', { exact: true })).toBeVisible();
      });

    test('Vocabulary counts words only once they are analyzed @watch', async ({ page, nativeCore }) => {
      await open(page, await film(page, nativeCore, directory));
      let release = () => {};
      const released = new Promise<void>(resolve => { release = resolve; });
      await page.route('**/invoke', async route => {
        if (route.request().postData()?.includes('analyze_transcript')) await released;
        await route.fallback();
      });
      const sidebar = page.getByRole('dialog', { name: 'Vocabulary', exact: true });
      try {
        await choose(page, 'Vocabulary');
        await expect(sidebar.getByText('Analyzing transcript…', { exact: true })).toBeVisible();
        await expect(sidebar.getByText('Loading words…', { exact: true })).toHaveCount(0);
        await expect(sidebar.getByText(/^\d+ words?$/)).toHaveCount(0);
      } finally { release(); }
      await expect(sidebar.getByText('6 words', { exact: true })).toBeVisible();
    });

    test('notices over a white film read at 4.5:1 at their worst pixel @watch', async ({ page, nativeCore }) => {
      await open(page, await film(page, nativeCore, directory, 'white'));
      const read = async (what: string, sentence: string, retry: string) => {
        const notice = alerts(page).filter({ hasText: sentence });
        await expect(notice).toBeVisible();
        for (const [part, target] of [['text', notice], ['Retry', page.getByRole('button', { name: retry, exact: true })],
          ['Details', page.getByRole('button', { name: 'Details', exact: true }).first()]] as const)
          expect.soft(await worstContrast(page, target), `${what}, ${part}`).toBeGreaterThanOrEqual(4.5);
      };
      const mended = await broken(page, 'save_position');
      await seek(page, 5);
      await read('the saved place', 'Your place in this video wasn’t saved.', 'Retry saving position');
      await mended();
      await page.getByRole('button', { name: 'Retry saving position', exact: true }).click();
      await expect(alerts(page)).toHaveCount(0);
      await broken(page, 'inspect_targets');
      await bar(page).getByRole('button', { name: 'Live word translator', exact: true }).click();
      await read('the nearby words', 'Meanings for these words couldn’t be looked up.', 'Retry live word lookup');
    });
  });

test('after an outage one Retry brings the words back, although the line on the film is analyzed again too @watch @material', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await open(page, await film(page, nativeCore, directory));
  const mended = await broken(page);
  await choose(page, 'Vocabulary');
  const sidebar = page.getByRole('dialog', { name: 'Vocabulary', exact: true });
  await expect(sidebar.getByRole('alert')).toBeVisible();
  await mended();
  // Given: a look-up that is sent before the line is done meets its analysis, and the language guest refuses it.
  let started = () => {}, lineDone = false;
  const lineStarted = new Promise<void>(resolve => { started = resolve; });
  await page.route('**/invoke', async route => {
    const body = route.request().postData() ?? '';
    if (body.includes('analyze_source')) {
      started();
      const response = await route.fetch();
      lineDone = true;
      await route.fulfill({ response });
    } else if (body.includes('inspect_targets') && !lineDone) {
      await lineStarted;
      await route.fulfill({ status: 500, json: { error: { code: 'busy', message: 'Native language execution is busy; retry the action' } } });
    } else await route.fallback();
  });
  await retries(page).click();
  await expect(sidebar.getByText('6 words', { exact: true })).toBeVisible();
  await expect(alerts(page)).toHaveCount(0);
});

test('words that are on the film stay when the same line is analysed again and refused @watch', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await open(page, await film(page, nativeCore, directory));
  await seek(page, 30);
  const bird = line(page).getByRole('button', { name: /^bird: / });
  await expect(bird).toBeVisible();
  await page.route('**/invoke', route => route.request().postData()?.includes('analyze_source')
    ? route.fulfill({ status: 500, json: { error: { code: 'busy', message: 'Native language execution is busy; retry the action' } } })
    : route.fallback());
  await page.evaluate(() => { document.querySelector('video')!.currentTime += 0.2; });
  await expect(alerts(page)).toHaveCount(1);
  await expect(bird).toBeVisible();
});

test('beside the open Vocabulary the offset answers under its capsule too @watch', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await open(page, await film(page, nativeCore, directory));
  await seek(page, 30);
  await expect(line(page).getByRole('button', { name: /^bird: / })).toBeVisible();
  await choose(page, 'Subtitle synchronization');
  await choose(page, 'Vocabulary');
  await expect(page.getByRole('dialog', { name: 'Vocabulary', exact: true }).getByText('6 words', { exact: true })).toBeVisible();
  const offset = await box(page.getByRole('button', { name: /^Subtitle offset/ }));
  await page.getByRole('button', { name: 'Align next subtitle', exact: true }).click();
  await expect(alerts(page)).toHaveText('There is no next line.');
  const notice = await box(alerts(page));
  expect(notice.y - (offset.y + offset.height)).toBeLessThan(40);
});

test('a setting that was not saved reads on a white film @watch', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 700, height: 900 });
  await open(page, await film(page, nativeCore, directory, 'white'));
  await choose(page, 'Subtitle synchronization');
  await broken(page);
  await page.getByRole('button', { name: 'Align next subtitle', exact: true }).click();
  await expect(retries(page)).toHaveCount(1);
  for (const target of [alerts(page), retries(page), page.getByRole('button', { name: /^Subtitle offset/ })])
    expect.soft(await worstContrast(page, target)).toBeGreaterThanOrEqual(4.5);
});

test('a subtitle hidden behind Transcript takes no click and no focus and is not read out @watch @inspector', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await open(page, await film(page, nativeCore, directory));
  const words = line(page).getByRole('button');
  await choose(page, 'Transcript');
  const sidebar = page.getByRole('dialog', { name: 'Transcript', exact: true });
  await expect(sidebar.getByRole('button', { name: /^cat: / }).first()).toBeVisible();
  await expect(words).toHaveCount(0);
  const hidden = line(page).getByRole('button', { includeHidden: true }).first();
  const place = await hidden.evaluate(node => { const { x, y, width, height } = node.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2 }; });
  expect(await hidden.evaluate(node => { (node as HTMLElement).focus(); return document.activeElement === node; })).toBe(false);
  await page.mouse.click(place.x, place.y);
  await expect(page.getByTestId('inspector-panel')).toHaveCount(0);
  await sidebar.getByRole('button', { name: 'Close', exact: true }).click();
  await line(page).getByRole('button', { name: /^cat: / }).click();
  await expect(page.getByTestId('inspector-panel')).toBeVisible();
});

test('the position and the volume answer the pointer and show the focus ring of every control @watch', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await open(page, await film(page, nativeCore, directory));
  await seek(page, 10);
  const ring = (target: Locator) => target.evaluate(node => {
    const { outlineColor, outlineStyle, outlineWidth } = getComputedStyle(node);
    return [outlineColor, outlineStyle, outlineWidth];
  });
  const each = expect.configure({ soft: true, timeout: 2000 });
  const play = bar(page).getByRole('button', { name: 'Play', exact: true });
  await page.keyboard.press('Shift');
  await play.focus();
  const shared = await ring(play);
  for (const name of ['Playback position', 'Volume']) {
    const slider = bar(page).getByRole('slider', { name, exact: true });
    const clip = await box(slider);
    const look = () => page.screenshot({ clip, animations: 'disabled' });
    await slider.focus();
    await each.poll(() => ring(slider.locator('..')), `${name}: focus`).toEqual(shared);
    await play.focus();
    await page.mouse.move(640, 300);
    const rest = await look();
    await page.mouse.move(clip.x + clip.width / 3, clip.y + clip.height / 2);
    await each.poll(async () => (await look()).equals(rest), `${name}: hover`).toBe(false);
  }
});

test('under the pointer the glyphs of the bar have one surface in the light theme @watch', async ({ page, nativeCore }) => {
  const sourceId = await film(page, nativeCore, directory);
  const client = createRuntimeBrowserClient(nativeCore);
  const light = builtInThemes.find(theme => !theme.id.includes('dark'));
  if (!light) throw new Error('There is no light theme');
  await client.saveTheme({ ...light }, (await client.snapshot()).revision);
  await page.setViewportSize({ width: 1280, height: 900 });
  await open(page, sourceId);
  for (const name of ['Play', 'Mute', 'More', 'Fullscreen']) {
    const button = bar(page).getByRole('button', { name, exact: true });
    await button.hover();
    await expect(button).not.toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
    expect.soft(await button.evaluate(node => getComputedStyle(node).borderTopColor), name).toBe('rgba(0, 0, 0, 0)');
  }
});

test.describe('Watch on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  test('each speed in the list can be touched @watch', async ({ page, nativeCore }) => {
    await open(page, await film(page, nativeCore, directory));
    await bar(page).getByRole('combobox', { name: /^Playback rate/ }).click();
    const speeds = page.getByRole('option');
    await expect(speeds).toHaveCount(7);
    for (const option of await speeds.all()) expect((await box(option)).height).toBeGreaterThanOrEqual(44);
  });
});

test('Transcript names its actions as Vocabulary does @watch @material', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await open(page, await film(page, nativeCore, directory));
  await choose(page, 'Transcript');
  const sidebar = page.getByRole('dialog', { name: 'Transcript', exact: true });
  await expect(sidebar.getByRole('button', { name: 'Capture cat', exact: true })).toBeVisible();
  await expect(sidebar.getByRole('button', { name: 'Capture cat', exact: true })).toHaveText('Flashcard');
  await expect(sidebar.getByRole('button', { name: 'Exclude capture cat', exact: true })).toHaveText('Exclude from study');
  await expect(sidebar.getByText('Save all for review', { exact: true })).toBeVisible();
  await expect(sidebar.getByText(/eligible|^Capture|^Exclude capture/i)).toHaveCount(0);
});
