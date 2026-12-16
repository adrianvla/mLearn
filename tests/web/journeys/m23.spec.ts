import { writeFile } from 'node:fs/promises';
import type { Browser, Locator } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { test, expect, attachNativeCore, installPackage, type NativeCore } from './fixture';

type Screen = { readonly width: number; readonly height: number };
const phone: Screen = { width: 390, height: 844 };
const tablet: Screen = { width: 820, height: 1180 };

async function box(target: Locator, name: string) {
  const bounds = await target.boundingBox();
  if (!bounds) throw new Error(`${name} is not laid out`);
  return bounds;
}

async function expectTouchTargetOnScreen(target: Locator, name: string, screen: Screen) {
  const bounds = await box(target, name);
  expect(Math.min(bounds.width, bounds.height), `${name} touch target`).toBeGreaterThanOrEqual(44);
  expect(bounds.x, `${name} left`).toBeGreaterThanOrEqual(0);
  expect(bounds.y, `${name} top`).toBeGreaterThanOrEqual(0);
  expect(bounds.x + bounds.width, `${name} right`).toBeLessThanOrEqual(screen.width);
  expect(bounds.y + bounds.height, `${name} bottom`).toBeLessThanOrEqual(screen.height);
}

async function touchDevice(browser: Browser, origin: string, native: NativeCore, viewport: Screen) {
  const context = await browser.newContext({ baseURL: origin, viewport, hasTouch: true, isMobile: true });
  // The harness reports the macOS desktop shell, which reserves room for window controls no phone or tablet has.
  await context.addInitScript(() => Object.defineProperty(navigator, 'platform', { get: () => 'iPhone' }));
  const page = await context.newPage();
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await attachNativeCore(page, native);
  return { context, page, errors };
}

// PLAN M23 (proposal C, tablet-first adaptive): a touch device gets one frame around every screen. A tablet
// has a rail of destinations and a trailing context pane that the Inspector takes over in place, so the
// source never moves; a phone has a switcher above the source and the same pane sliding over its trailing
// edge. A pointer window of the same width keeps the desktop layout.
test('M23 touch layout: a rail or switcher leads every destination and the Inspector takes the context pane without moving the source @m23 @home @reader @inspector', async ({ page, browser, nativeCore }, info) => {
  test.setTimeout(240_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  const letter = info.outputPath('letter.txt');
  await writeFile(letter, Array.from({ length: 16 }, () => 'Children walked home.\n\nThe small bridge is quiet.').join('\n\n'));
  const book = await client.openDocument(letter, 'org.mlearn.english');
  const origin = new URL(page.url()).origin;

  await page.setViewportSize(tablet);
  await page.goto(`/reader?id=${book.source.id}`);
  await expect(page.getByTestId('reader-document-ready').getByRole('button', { name: /: untracked$/ }).first()).toBeVisible({ timeout: 60_000 });
  await expect(page.getByRole('navigation', { name: 'Destinations', exact: true })).toHaveCount(0);
  await expect(page.getByTestId('reader-context-pane')).toHaveCount(0);
  await expect(page.getByTestId('reader-toolbar').getByRole('button', { name: 'Home', exact: true })).toBeVisible();

  const large = await touchDevice(browser, origin, nativeCore, tablet);
  try {
    const screen = large.page;
    await screen.goto('/');
    const rail = screen.getByRole('navigation', { name: 'Destinations', exact: true });
    await expect(screen.getByRole('button', { name: `Continue ${book.source.title}`, exact: true })).toBeVisible();
    for (const name of ['Home', 'Read', 'Watch', 'Messenger', 'Review', 'Plan', 'Knowledge', 'Material', 'Settings'])
      await expectTouchTargetOnScreen(rail.getByRole('button', { name, exact: true }), name, tablet);
    await expect(rail.getByRole('button', { name: 'Home', exact: true })).toHaveAttribute('aria-current', 'page');
    const railBounds = await box(rail, 'rail');
    expect(railBounds.x).toBe(0);
    expect(railBounds.height).toBe(tablet.height);
    expect(railBounds.width, 'the rail stays compact').toBeLessThanOrEqual(80);

    await screen.getByRole('button', { name: `Continue ${book.source.title}`, exact: true }).click();
    const text = screen.getByTestId('reader-document-ready');
    const words = text.getByRole('button', { name: /: untracked$/ });
    await expect(words.first()).toBeVisible({ timeout: 60_000 });
    await expect(rail.getByRole('button', { name: 'Read', exact: true })).toHaveAttribute('aria-current', 'page');
    await expect(screen.getByTestId('reader-toolbar').getByRole('button', { name: 'Home', exact: true })).toHaveCount(0);

    // The book's vocabulary is its context pane, at the trailing edge beside the page.
    const pane = screen.getByTestId('reader-context-pane');
    await expect(pane.getByText('Vocabulary', { exact: true })).toBeVisible();
    const paneBounds = await box(pane, 'context pane');
    expect(Math.round(paneBounds.x + paneBounds.width)).toBe(tablet.width);
    const pageBounds = await box(text, 'document text');
    expect(pageBounds.x + pageBounds.width, 'the page ends where the pane begins').toBeLessThanOrEqual(paneBounds.x + 1);

    // Inspecting takes exactly that pane: the page keeps its place and the word stays in view.
    const word = text.getByRole('button', { name: /^Children: / }).first();
    const resting = await box(word, 'inspected word');
    await word.click();
    const inspector = screen.getByTestId('inspector-panel');
    await expect(screen.getByTestId('inspector-footer').getByRole('button').first()).toBeVisible();
    const docked = await box(inspector, 'Inspector');
    for (const side of ['x', 'y', 'width', 'height'] as const)
      expect(Math.abs(docked[side] - paneBounds[side]), `Inspector ${side} matches the pane`).toBeLessThanOrEqual(1);
    expect(await box(word, 'inspected word')).toEqual(resting);
    expect(resting.x + resting.width, 'the word is beside the Inspector, not under it').toBeLessThanOrEqual(docked.x);
    await expectTouchTargetOnScreen(inspector.getByRole('button', { name: 'Close Inspector', exact: true }), 'Close Inspector', tablet);

    // The page stays in use beside it: another word replaces the entry without closing the pane.
    // The docked dialog's own element has no box (the panel inside it is fixed), so its name is counted, not seen.
    await expect(screen.getByRole('dialog', { name: 'child', exact: true })).toHaveCount(1);
    await text.getByRole('button', { name: /^bridge: / }).first().click();
    await expect(screen.getByRole('dialog', { name: 'bridge', exact: true })).toHaveCount(1);
    await expect(screen.getByRole('dialog', { name: 'child', exact: true })).toHaveCount(0);
    await expect(inspector).toBeVisible();
    await expect(inspector).toHaveCount(1);
    await inspector.getByRole('button', { name: 'Close Inspector', exact: true }).click();
    await expect(inspector).toHaveCount(0);
    await expect(pane.getByText('Vocabulary', { exact: true })).toBeVisible();

    // Leaving for another activity and coming back returns to the open book; pressing Read again lists sources.
    await rail.getByRole('button', { name: 'Review', exact: true }).click();
    await expect(screen).toHaveURL(/\/review/);
    await expect(rail.getByRole('button', { name: 'Review', exact: true })).toHaveAttribute('aria-current', 'page');
    await rail.getByRole('button', { name: 'Read', exact: true }).click();
    await expect.poll(() => new URL(screen.url()).searchParams.get('id')).toBe(book.source.id);
    await expect(words.first()).toBeVisible({ timeout: 60_000 });
    await rail.getByRole('button', { name: 'Read', exact: true }).click();
    await expect(screen.getByRole('heading', { name: 'Open a document', exact: true })).toBeVisible();
    expect(large.errors).toEqual([]);
  } finally {
    await large.context.close();
  }

  const small = await touchDevice(browser, origin, nativeCore, phone);
  try {
    const screen = small.page;
    await screen.goto('/');
    const switcher = screen.getByRole('navigation', { name: 'Destinations', exact: true });
    await expect(screen.getByRole('button', { name: `Continue ${book.source.title}`, exact: true })).toBeVisible();
    const bar = await box(switcher, 'switcher');
    expect(bar.y).toBe(0);
    expect(bar.width).toBe(phone.width);
    for (const name of ['Home', 'Read', 'Watch', 'Messenger', 'Review', 'More destinations'])
      await expectTouchTargetOnScreen(switcher.getByRole('button', { name, exact: true }), name, phone);
    await switcher.getByRole('button', { name: 'More destinations', exact: true }).click();
    for (const name of ['Plan', 'Knowledge', 'Material', 'Settings'])
      await expect(screen.getByRole('menuitem', { name, exact: true })).toBeVisible();
    await screen.keyboard.press('Escape');
    await expect(screen.getByRole('menuitem', { name: 'Plan', exact: true })).toHaveCount(0);

    // An open book keeps one toolbar row under the switcher, every control a full touch target.
    await screen.getByRole('button', { name: `Continue ${book.source.title}`, exact: true }).click();
    const words = screen.getByTestId('reader-document-ready').getByRole('button', { name: /: untracked$/ });
    await expect(words.first()).toBeVisible({ timeout: 60_000 });
    const toolbar = screen.getByTestId('reader-toolbar');
    await expect(toolbar.getByRole('button', { name: 'Home', exact: true })).toHaveCount(0);
    expect((await box(toolbar, 'reader toolbar')).height, 'one toolbar row').toBeLessThanOrEqual(60);
    for (const name of ['Show page rail', 'Appearance', 'Reader settings', 'Previous passage', 'Next passage', 'Show vocabulary'])
      await expectTouchTargetOnScreen(toolbar.getByRole('button', { name, exact: true }), name, phone);

    // The Inspector slides over the trailing edge at full height and leaves a strip of the page in view.
    await words.first().click();
    const inspector = screen.getByTestId('inspector-panel');
    await expect.poll(async () => {
      const bounds = await inspector.boundingBox();
      return bounds ? Math.round(bounds.x + bounds.width) : 0;
    }).toBe(phone.width);
    const over = await box(inspector, 'Inspector');
    expect(over.x, 'a strip of the page stays in view').toBeGreaterThanOrEqual(44);
    expect(over.y).toBe(0);
    expect(Math.round(over.height)).toBe(phone.height);
    await expect(screen.getByTestId('inspector-footer').getByRole('button').first()).toBeInViewport({ ratio: 1 });
    await expectTouchTargetOnScreen(inspector.getByRole('button', { name: 'Close Inspector', exact: true }), 'Close Inspector', phone);
    await inspector.getByRole('button', { name: 'Close Inspector', exact: true }).click();
    await expect(inspector).toHaveCount(0);
    expect(small.errors).toEqual([]);
  } finally {
    await small.context.close();
  }
});
