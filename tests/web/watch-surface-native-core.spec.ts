/// <reference types="node" />
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Locator } from '@playwright/test';
import { test, expect, execute } from './journeys/fixture';
import { box, film, line, nearbyWords, open, packageId, player, seek } from './watch-film';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { builtInThemes } from '../../packages/theme/src/theme';

const luminance = (target: Locator) => target.evaluate(node => {
  const [red, green, blue, alpha = 1] = (getComputedStyle(node).backgroundColor.match(/[\d.]+/g) ?? []).map(Number);
  if (alpha < 0.5) throw new Error('This element paints no surface');
  return (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255;
});

test.describe('Watch as in its pictures', () => {
  let directory = '';
  test.beforeEach(async ({ page }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    directory = await mkdtemp(path.join(tmpdir(), 'mlearn-watch-surface-'));
  });
  test.afterEach(async () => { await rm(directory, { recursive: true, force: true }); });

  test('the picture starts under a strip that holds Home only, which tells the title @watch', async ({ page, nativeCore }) => {
    const sourceId = await film(page, nativeCore, directory);
    await page.setViewportSize({ width: 1280, height: 900 });
    await open(page, sourceId);
    const strip = page.getByTestId('watch-toolbar');
    const [stripBox, video, controls] = await Promise.all([box(strip), box(player(page)), box(page.getByTestId('media-controls'))]);
    expect(video.y).toBeCloseTo(stripBox.y + stripBox.height, 0);
    expect(video.y + video.height).toBeLessThanOrEqual(controls.y + 1);
    expect(await player(page).evaluate(node => getComputedStyle(node).objectPosition)).toMatch(/ 0(%|px)$/);
    await expect(strip).toHaveText('Home');
    await strip.getByRole('button', { name: 'Home', exact: true }).hover();
    await expect(page.getByTestId('tooltip')).toHaveText('Harbour');
  });

  test('Home tells the title to a pointer that was there before the film opened @watch', async ({ page, nativeCore }) => {
    const sourceId = await film(page, nativeCore, directory);
    let release = () => {};
    const released = new Promise<void>(resolve => { release = resolve; });
    await page.route('**/invoke', async route => {
      if (route.request().postData()?.includes('resume_source')) await released;
      await route.fallback();
    });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    await expect(page.getByText('Opening source…', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Home', exact: true }).hover();
    release();
    await expect(player(page)).toBeVisible();
    await expect(page.getByTestId('tooltip')).toHaveText('Harbour');
  });

  // settings.md, HANDOVER: the notice was drawn over the picture, and the player made room a frame later.
  test('a notice above the picture never covers it, not even when it is first drawn @watch', async ({ page, nativeCore }) => {
    const sourceId = await film(page, nativeCore, directory);
    expect(await execute(nativeCore, { type: 'remove_package', pluginId: packageId })).toMatchObject({ type: 'package_removed' });
    await page.addInitScript(() => {
      const seen: number[] = [];
      Reflect.set(window, '__noticeOverlap', seen);
      new MutationObserver(() => {
        const notice = document.querySelector('[data-testid="watch-package-missing"]')?.getBoundingClientRect();
        const video = document.querySelector('video')?.getBoundingClientRect();
        if (notice && video) seen.push(Math.round(notice.bottom - video.top));
      }).observe(document, { subtree: true, childList: true, attributes: true });
    });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    await expect(page.getByTestId('watch-package-missing')).toBeVisible();
    await expect.poll(() => page.evaluate(() => (Reflect.get(window, '__noticeOverlap') as number[]).length)).toBeGreaterThan(0);
    expect(Math.max(...await page.evaluate(() => Reflect.get(window, '__noticeOverlap') as number[]))).toBeLessThanOrEqual(1);
  });

  // inspector.md, Weaknesses 1: the one language guest refused the question of the nearby words while it analyzed the line.
  test('nearby words ask for meanings only after the line is analyzed @watch', async ({ page, nativeCore }) => {
    const sourceId = await film(page, nativeCore, directory);
    await open(page, sourceId);
    await page.getByRole('button', { name: 'Live word translator', exact: true }).click();
    await expect(nearbyWords(page)).toHaveCount(3);
    const order: string[] = [];
    let release = () => {};
    const released = new Promise<void>(resolve => { release = () => { order.push('analyzed'); resolve(); }; });
    let held = () => {};
    const analyzing = new Promise<void>(resolve => { held = resolve; });
    await page.route('**/invoke', async route => {
      const body = route.request().postData() ?? '';
      if (body.includes('inspect_targets')) order.push('asked');
      if (body.includes('analyze_source')) { held(); await released; }
      await route.fallback();
    });
    // A look-up queues behind the saved position, so one sent too early has arrived once that is done.
    const saved = page.waitForResponse(response => response.request().postData()?.includes('save_position') ?? false);
    await seek(page, 30);
    await expect(line(page).getByText('book', { exact: true })).toBeVisible();
    await analyzing;
    await (await saved).finished();
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    release();
    await expect(nearbyWords(page)).toHaveCount(6);
    expect(order).toEqual(['analyzed', 'asked']);
    await expect(page.getByRole('button', { name: 'Retry live word lookup', exact: true })).toHaveCount(0);
  });

  for (const [width, height] of [[1280, 900], [390, 844], [390, 520]] as const)
    test(`nearby words stand in one column above the subtitle, newest line first, at ${width}x${height} @watch`, async ({ page, nativeCore }) => {
      const sourceId = await film(page, nativeCore, directory);
      await page.setViewportSize({ width, height });
      await open(page, sourceId);
      await page.getByRole('button', { name: 'Live word translator', exact: true }).click();
      await expect(nearbyWords(page).first()).toBeVisible();
      const first = await nearbyWords(page).first().getAttribute('aria-label');
      await seek(page, 30);
      await expect(line(page).getByText('book', { exact: true })).toBeVisible();
      await expect.poll(() => nearbyWords(page).first().getAttribute('aria-label')).not.toBe(first);
      if (height > 800) await expect(nearbyWords(page)).toHaveCount(6);
      const places = async () => Promise.all((await nearbyWords(page).all()).map(box));
      await page.mouse.move(width / 2, height - 5);
      const rest = await places();
      const subtitle = await box(line(page));
      for (const [index, word] of rest.entries()) {
        expect(word.x).toBe(rest[0].x);
        expect(word.x + word.width).toBeLessThanOrEqual(width);
        expect(word.y + word.height).toBeLessThanOrEqual(subtitle.y);
        if (index) expect(word.y).toBeGreaterThanOrEqual(rest[index - 1].y + rest[index - 1].height);
      }
      // The band appears behind the words, across the width, and they stand still.
      const overlay = page.getByTestId('nearby-words');
      const band = () => overlay.evaluate(node => getComputedStyle(node.firstElementChild ?? node).backgroundColor);
      expect(await band()).toBe('rgba(0, 0, 0, 0)');
      await nearbyWords(page).first().hover();
      await expect.poll(band).not.toBe('rgba(0, 0, 0, 0)');
      expect(await places()).toEqual(rest);
      expect((await box(overlay)).width).toBeGreaterThan(width - 40);
      const close = overlay.getByRole('button', { name: 'Hide live word translator', exact: true });
      expect((await box(close)).x + (await box(close)).width).toBeLessThanOrEqual(rest[0].x);
      await close.click();
      await expect(overlay).toHaveCount(0);
    });

  test('the player bar has its controls in order as quiet glyphs, the active one brighter @watch', async ({ page, nativeCore }) => {
    const sourceId = await film(page, nativeCore, directory);
    await page.setViewportSize({ width: 1280, height: 900 });
    await open(page, sourceId);
    const bar = page.getByTestId('media-controls');
    const offered = await page.evaluate(() => document.pictureInPictureEnabled);
    const names = await bar.locator('button, [role="combobox"], input').evaluateAll(nodes => nodes
      .map(node => ({ x: node.getBoundingClientRect().x, name: node.getAttribute('aria-label') ?? '' }))
      .filter(item => item.name !== 'Playback position').sort((left, right) => left.x - right.x).map(item => item.name));
    expect(names).toEqual(['Play', 'Mute', 'Volume', 'Playback rate: 1×', 'Replace subtitles', 'Live word translator', 'More',
      ...offered ? ['Picture in picture'] : [], 'Fullscreen']);
    const translator = bar.getByRole('button', { name: 'Live word translator', exact: true });
    const ink = () => translator.locator('path').evaluate(node => getComputedStyle(node).stroke);
    await page.mouse.move(640, 300);
    const quiet = await ink();
    await translator.click();
    await page.mouse.move(640, 300);
    await expect(translator).toHaveAttribute('aria-pressed', 'true');
    await expect.poll(ink).not.toBe(quiet);
    for (const name of ['Mute', 'Replace subtitles', 'Live word translator', 'More', 'Fullscreen'])
      await expect(bar.getByRole('button', { name, exact: true })).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  });

  test('beside the open Vocabulary a notice stays on the film, and the panel can be closed under the subtitle offset @watch', async ({ page, nativeCore }) => {
    const sourceId = await film(page, nativeCore, directory);
    await page.setViewportSize({ width: 1280, height: 900 });
    await open(page, sourceId);
    const choose = async (name: string) => {
      await page.getByTestId('media-controls').getByRole('button', { name: 'More', exact: true }).click();
      await page.getByRole('menuitem', { name, exact: true }).click();
    };
    await choose('Subtitle synchronization');
    await choose('Vocabulary');
    const vocabulary = page.getByRole('dialog', { name: 'Vocabulary', exact: true });
    await expect(vocabulary).toBeVisible();
    await page.route('**/invoke', route => route.request().postData()?.includes('save_position')
      ? route.abort('internetdisconnected') : route.fallback());
    await seek(page, 5);
    const notice = page.getByRole('alert').filter({ hasText: 'Your place in this video wasn’t saved.' });
    await expect(notice).toBeVisible();
    const [picture, sentence] = await Promise.all([box(player(page)), box(notice)]);
    expect.soft(sentence.x + sentence.width, 'the right end of the notice').toBeLessThanOrEqual(picture.x + picture.width);
    await vocabulary.getByRole('button', { name: 'Close', exact: true }).click({ timeout: 5000 });
    await expect(vocabulary).toHaveCount(0);
  });

  test('menus and notice buttons over the film stay dark in the light theme @watch', async ({ page, nativeCore }) => {
    const sourceId = await film(page, nativeCore, directory);
    const client = createRuntimeBrowserClient(nativeCore);
    const light = builtInThemes.find(theme => !theme.id.includes('dark'));
    if (!light) throw new Error('There is no light theme');
    await client.saveTheme({ ...light }, (await client.snapshot()).revision);
    await page.setViewportSize({ width: 1280, height: 900 });
    await open(page, sourceId);
    const bar = page.getByTestId('media-controls');
    await bar.getByRole('button', { name: 'More', exact: true }).click();
    expect.soft(await luminance(page.getByTestId('menu-surface')), 'the menu').toBeLessThan(0.2);
    await page.keyboard.press('Escape');
    await bar.getByRole('combobox', { name: /^Playback rate/ }).click();
    expect.soft(await luminance(page.getByTestId('select-surface')), 'the speed list').toBeLessThan(0.2);
    await page.keyboard.press('Escape');

    await page.route('**/invoke', route => route.request().postData()?.includes('save_position')
      ? route.abort('internetdisconnected') : route.fallback());
    await seek(page, 5);
    const retry = page.getByRole('button', { name: 'Retry saving position', exact: true });
    await expect(retry).toBeVisible();
    // A media control is a white wash over the dark notice; a page control in the light theme is nearly opaque white.
    const alpha = await retry.evaluate(node => Number(getComputedStyle(node).backgroundColor.match(/[\d.]+/g)?.[3] ?? 1));
    expect.soft(alpha, 'the button of a notice').toBeLessThan(0.3);
  });

  test('a word that is pressed as its subtitle ends still opens, and the next one follows @watch @inspector', async ({ page, nativeCore }) => {
    await open(page, await film(page, nativeCore, directory));
    const word = line(page).getByRole('button', { name: /^cat: / });
    const at = await box(word);
    await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
    await page.mouse.down();
    await seek(page, 25);
    await expect.poll(() => player(page).evaluate((video: HTMLVideoElement) => !video.seeking && video.currentTime)).toBe(25);
    await expect(page.getByText(/^0:25 /)).toBeVisible();
    await page.mouse.up();
    await expect(page.getByTestId('inspector-panel').getByText('cat', { exact: true }).first()).toBeVisible();
    await expect(line(page).getByText('book', { exact: true })).toBeVisible();
    await expect(word).toHaveCount(0);
  });

  test('the subtitle goes on after every press that opens nothing, and a key opens its word @watch @inspector', async ({ page, nativeCore }) => {
    await open(page, await film(page, nativeCore, directory));
    const [first, second] = [line(page).getByRole('button', { name: /^cat: / }), line(page).getByRole('button', { name: /^book: / })];
    const panel = page.getByTestId('inspector-panel');
    const at = await box(first);
    const middle = { x: at.x + at.width / 2, y: at.y + at.height / 2 };
    const presses = {
      'a right click': async () => { await page.mouse.click(middle.x, middle.y, { button: 'right' }); await seek(page, 25); },
      'a drag that ends elsewhere': async () => {
        await page.mouse.down();
        await seek(page, 25);
        await page.mouse.move(middle.x, middle.y - 200, { steps: 4 });
        await page.mouse.up();
      },
      'a window that loses the focus': async () => {
        await page.mouse.down();
        await seek(page, 25);
        await page.evaluate(() => window.dispatchEvent(new Event('blur')));
      },
    };
    for (const [name, press] of Object.entries(presses)) {
      await page.mouse.move(middle.x, middle.y);
      await press();
      await expect(second, name).toBeVisible();
      await expect(first, name).toHaveCount(0);
      await page.mouse.move(middle.x, middle.y - 200);
      await page.mouse.up();
      await expect(panel, name).toHaveCount(0);
      await seek(page, 5);
      await expect(first, name).toBeVisible();
    }
    await first.focus();
    await page.keyboard.press('Enter');
    await expect(panel).toBeVisible();
  });

  test('a subtitle of two lines stands in its place from its first frame @watch', async ({ page, nativeCore }) => {
    await open(page, await film(page, nativeCore, directory, undefined, 'book house\nbird'));
    const tops = page.evaluate(() => new Promise<number[]>(resolve => {
      const found: number[] = [];
      const look = () => {
        const text = document.querySelector('[data-testid="subtitle-window"] [data-testid="annotated-text"]');
        if (text?.textContent?.includes('book')) found.push(Math.round(text.getBoundingClientRect().top));
        if (found.length < 30) requestAnimationFrame(look); else resolve(found);
      };
      requestAnimationFrame(look);
    }));
    await seek(page, 25);
    await expect(line(page).getByRole('button', { name: /^bird: / })).toBeVisible();
    expect([...new Set(await tops)]).toHaveLength(1);
  });
});
