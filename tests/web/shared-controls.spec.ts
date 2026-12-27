/// <reference types="node" />
import { expect, test as plain, type Locator, type Page } from '@playwright/test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { test } from './messenger-native-fixture';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { builtInThemes } from '../../packages/theme/src/theme';

// Real pointer and keyboard input on the live app, computed styles read after the
// state settles: a forced gallery state cannot stand in for these.
const look = (control: Locator) => control.evaluate(node => {
  const style = getComputedStyle(node);
  return [style.backgroundColor, style.backgroundImage, style.filter, style.boxShadow].join(' | ');
});
const fill = (control: Locator) => control.evaluate(node => getComputedStyle(node).backgroundColor);
const ring = (control: Locator) => control.evaluate(node => {
  const style = getComputedStyle(node);
  // Chrome draws an `auto` outline whatever its width.
  return style.outlineStyle === 'none' || style.outlineWidth === '0px' && style.outlineStyle !== 'auto' ? 'none' : `${style.outlineStyle} ${style.outlineColor}`;
});
const alpha = (color: string) => {
  const channels = color.match(/rgba?\(([^)]+)\)/)?.[1].split(',').map(Number) ?? [];
  return channels.length === 4 ? channels[3] : 1;
};
const settle = (page: Page) => page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));

/** Rest, hover, then a held press: each must look different, and the press must hold until release. */
async function hoverThenHold(page: Page, control: Locator) {
  await page.mouse.move(0, 0);
  await settle(page);
  const rest = await look(control);
  await control.hover();
  await expect.poll(() => look(control)).not.toBe(rest);
  const hovered = await look(control);
  await page.mouse.down();
  await expect.poll(() => look(control)).not.toBe(hovered);
  await settle(page);
  const pressed = await look(control);
  expect(pressed).not.toBe(hovered);
  expect(pressed).not.toBe(rest);
  await page.mouse.move(0, 0);
  await page.mouse.up();
  return { rest, hovered, pressed };
}

test('quiet buttons have no fill at rest and show a hover and press surface in both themes @settings', async ({ page, nativeCore }) => {
  const client = createRuntimeBrowserClient(nativeCore);
  await client.availablePackages();
  await client.installPackage(client.prepareInstall('org.mlearn.english'));
  for (const theme of builtInThemes) {
    await client.saveTheme(theme, (await client.snapshot()).revision);
    await page.goto('/settings?section=languages');
    const remove = page.getByRole('button', { name: /^Remove .*English/ });
    await expect(remove).toBeVisible();
    await page.mouse.move(0, 0);
    await expect.poll(() => fill(remove).then(alpha), { message: `${theme.id} rest` }).toBe(0);
    await remove.hover();
    await expect.poll(() => fill(remove).then(alpha), { message: `${theme.id} hover` }).toBeGreaterThan(0);
    await page.mouse.move(0, 0);
    await hoverThenHold(page, remove);
  }
});

test('a select is pressed in while its list is open and keeps no ring after a mouse choice, only after Tab @settings', async ({ page }) => {
  await page.goto('/settings');
  // An open list hides the rest of the page from the accessibility tree, the trigger included.
  const select = page.locator('[role="combobox"][aria-label^="Select theme"]');
  await expect(select).toBeEnabled();
  await page.mouse.move(0, 0);
  await settle(page);
  const rest = await look(select);
  await select.hover();
  await expect.poll(() => look(select)).not.toBe(rest);
  const hovered = await look(select);
  // The list opens under the pointer on press; the trigger stays pressed-in meanwhile.
  await page.mouse.down();
  await expect(page.getByRole('option', { name: 'Dark Quartz', exact: true })).toBeVisible();
  await settle(page);
  const held = await look(select);
  expect(held).not.toBe(hovered);
  expect(held).not.toBe(rest);
  await page.mouse.up();
  // The option under the pointer shows the themed hover surface, never the browser's outline.
  const option = page.locator('[role="option"]').first();
  await option.hover();
  await expect.poll(() => ring(option)).toBe('none');
  await page.getByRole('option', { name: 'Dark Quartz', exact: true }).click();
  await expect(page.getByRole('combobox', { name: 'Select theme: Dark Quartz', exact: true })).toBeEnabled();
  await settle(page);
  await expect.poll(() => ring(select)).toBe('none');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await expect.poll(() => ring(page.locator(':focus'))).not.toBe('none');
});

async function watchSource(page: Page, nativeCore: Parameters<typeof createRuntimeBrowserClient>[0], directory: string) {
  const client = createRuntimeBrowserClient(nativeCore);
  // Native analysis and layout are real; this transport does not certify media decoding.
  const video = path.join(directory, 'cue.mp4');
  const subtitles = path.join(directory, 'cue.srt');
  await writeFile(video, 'authored media identity for the shared-controls fixture');
  await writeFile(subtitles, '1\n00:00:00,000 --> 00:00:10,000\nChildren came home.\n');
  await client.availablePackages();
  await client.installPackage(client.prepareInstall('org.mlearn.english'));
  await client.saveTheme(builtInThemes[1], (await client.snapshot()).revision);
  const opened = JSON.parse(String(await nativeCore.invoke('runtime_execute', {
    request: JSON.stringify({ type: 'open_source', path: video, packageId: 'org.mlearn.english' }),
  })));
  expect(opened).toMatchObject({ type: 'source' });
  const sourceId = opened.window.source.id;
  expect(JSON.parse(String(await nativeCore.invoke('runtime_execute', {
    request: JSON.stringify({ type: 'attach_subtitles', sourceId, path: subtitles }),
  })))).toMatchObject({ type: 'source' });
  await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
}

test('Watch media and quiet controls answer the pointer, and a click leaves no focus ring @watch', async ({ page, nativeCore }) => {
  test.setTimeout(90_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-shared-controls-'));
  try {
    await page.setViewportSize({ width: 1280, height: 900 });
    await watchSource(page, nativeCore, directory);
    const more = page.getByRole('button', { name: 'More', exact: true });
    await expect(more).toBeVisible();
    // A media control's hover is a clear step up from its rest fill, not 0.125 -> 0.15.
    await page.mouse.move(0, 0);
    await settle(page);
    const restAlpha = alpha(await fill(more));
    await more.hover();
    await expect.poll(async () => alpha(await fill(more)) - restAlpha).toBeGreaterThanOrEqual(0.1);
    await hoverThenHold(page, more);
    // Choosing from the menu with the mouse returns focus to More without a ring.
    await more.click();
    await page.getByRole('menuitem', { name: 'Transcript', exact: true }).click();
    const transcript = page.getByRole('dialog', { name: 'Transcript', exact: true });
    await expect(transcript).toBeVisible();
    const cue = transcript.getByRole('button', { name: /^Go to cue 1 at / });
    await expect(cue).toBeVisible();
    // The transcript's quiet cue button: no fill at rest in dark, a surface under the pointer.
    await page.mouse.move(0, 0);
    await expect.poll(() => fill(cue).then(alpha)).toBe(0);
    await hoverThenHold(page, cue);
    await cue.click();
    await settle(page);
    await expect.poll(() => ring(cue)).toBe('none');
    await page.keyboard.press('Tab');
    await expect.poll(() => ring(page.locator(':focus'))).not.toBe('none');
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('an Inspector with more below its visible edge says so until the learner reaches the end @watch @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(90_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-inspector-cue-'));
  try {
    await page.setViewportSize({ width: 1080, height: 560 });
    await watchSource(page, nativeCore, directory);
    const cue = page.getByTestId('subtitle-window').getByTestId('annotated-text');
    await cue.getByRole('button', { name: 'home: untracked', exact: true }).click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
    const body = page.getByTestId('inspector-body');
    await expect.poll(() => body.evaluate(node => node.scrollHeight - node.clientHeight)).toBeGreaterThan(8);
    const more = page.getByTestId('inspector-more-below');
    await expect(more).toBeVisible();
    // The learner scrolls with the wheel until the end stops moving; senses may arrive meanwhile.
    await body.hover();
    await expect.poll(async () => {
      await page.mouse.wheel(0, 400);
      return more.count();
    }).toBe(0);
    expect(await body.evaluate(node => node.scrollTop)).toBeGreaterThan(0);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

plain('a control that is first drawn after the theme was applied has the colours of that theme @settings', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/settings');
  await page.getByRole('combobox', { name: /^Select theme:/ }).click();
  const chosen = page.getByTestId('select-surface').getByRole('option', { selected: true });
  await expect(chosen).toBeVisible();
  // The chosen row of Dark Quartz; the light theme's is almost white, under the same almost white text.
  await expect.poll(() => chosen.locator('div').first().evaluate(node => getComputedStyle(node).backgroundColor)).toBe('rgba(240, 240, 240, 0.08)');
});

for (const [first, saved] of [[1, 2], [2, 1]]) {
  test(`text drawn before and after the saved theme arrives has the same size, from ${first} to ${saved} @settings`, async ({ page, nativeCore }) => {
    const client = createRuntimeBrowserClient(nativeCore), theme = builtInThemes[1];
    await client.saveTheme({ ...theme, textScale: saved }, (await client.snapshot()).revision);
    await page.addInitScript(value => { Object.defineProperty(window, '__MLEARN_INITIAL_THEME__', { value }); }, { ...theme, textScale: first });
    let arrive = () => {};
    const arrived = new Promise<void>(resolve => { arrive = resolve; });
    await page.route(`${nativeCore.url}/invoke`, async route => {
      const request: unknown = route.request().postDataJSON()?.args?.request;
      if (typeof request === 'string' && JSON.parse(request).type === 'snapshot') await arrived;
      await route.fallback();
    });
    const size = (text: Locator) => text.evaluate(node => parseFloat(getComputedStyle(node).fontSize));
    await page.goto('/settings');
    const list = page.getByRole('combobox', { name: /^Select theme:/ }), before = list.locator('div', { hasText: /./ }).last();
    await expect(before).toBeVisible();
    const drawn = await size(before);
    arrive();
    await expect.poll(() => size(before)).toBe(drawn * saved / first);
    await list.click();
    const after = page.getByTestId('select-surface').getByRole('option').first().locator('div', { hasText: /./ }).last();
    await expect.poll(() => size(after)).toBe(drawn * saved / first);
  });
}

for (const [from, to] of [builtInThemes, [...builtInThemes].reverse()]) {
  test(`Home is there after the theme was changed from ${from.name} to ${to.name} in Settings @home @plan @settings`, async ({ page, nativeCore }) => {
    const client = createRuntimeBrowserClient(nativeCore);
    await client.saveTheme(from, (await client.snapshot()).revision);
    await page.goto('/');
    const home = page.getByRole('heading', { name: 'Home', exact: true }), plan = page.getByRole('heading', { name: 'Plan', exact: true });
    // A second view of the same navigator stays mounted behind Home.
    await page.getByRole('button', { name: 'Plan', exact: true }).click();
    await expect(plan).toBeVisible();
    await page.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(home).toBeVisible();
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('combobox', { name: `Select theme: ${from.name}`, exact: true }).click();
    await page.getByRole('option', { name: to.name, exact: true }).click();
    await expect(page.getByRole('combobox', { name: `Select theme: ${to.name}`, exact: true })).toBeEnabled();
    await page.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(home).toBeVisible();
    await expect(plan).toBeHidden();
  });
}

plain('without a runtime the app paints the system appearance, not always the light theme @home', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/');
  // Dark Quartz text on its dark surface; the light theme's ink would be near-black.
  await expect.poll(() => page.evaluate(() => {
    const leaf = [...document.querySelectorAll('div, span')].find(node =>
      node.childElementCount === 0 && node.textContent?.trim() && node.getBoundingClientRect().width > 0);
    return leaf ? getComputedStyle(leaf).color : null;
  })).toBe('rgb(240, 240, 240)');
});
