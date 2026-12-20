import { writeFile } from 'node:fs/promises';
import type { Locator } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { test, expect, attachNativeCore, installPackage } from './fixture';

const screen = { width: 390, height: 844 };

async function box(target: Locator, name: string) {
  const bounds = await target.boundingBox();
  if (!bounds) throw new Error(`${name} is not laid out`);
  return bounds;
}

async function expectTouchTargetOnScreen(target: Locator, name: string) {
  const bounds = await box(target, name);
  expect(Math.min(bounds.width, bounds.height), `${name} touch target`).toBeGreaterThanOrEqual(44);
  expect(bounds.y, `${name} top`).toBeGreaterThanOrEqual(0);
  expect(bounds.y + bounds.height, `${name} bottom`).toBeLessThanOrEqual(screen.height);
}

// PLAN M23 (proposal B, single stack with contextual controls): a touch device has no tab bar.
// Home is the hub, every screen carries one capsule at the thumb with the way back and its own
// controls, and the Inspector is a drawer that raises the screen so the inspected word stays in
// view above it. A desktop window of the same width is unchanged.
test('M23 touch layout: Home hub, control capsule and an Inspector drawer that keeps its word in view @m23 @home @reader @inspector', async ({ page, browser, nativeCore }, info) => {
  test.setTimeout(180_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  // Short paragraphs, enough of them to run past the bottom of a phone screen.
  const letter = info.outputPath('letter.txt');
  await writeFile(letter, Array.from({ length: 16 }, () => 'Children walked home.\n\nThe small bridge is quiet.').join('\n\n'));
  const book = await client.openDocument(letter, 'org.mlearn.english');

  await page.setViewportSize(screen);
  await page.goto('/');
  await expect(page.getByRole('button', { name: `Continue ${book.source.title}`, exact: true })).toBeVisible();
  await expect(page.getByTestId('control-capsule')).toHaveCount(0);

  const context = await browser.newContext({ baseURL: new URL(page.url()).origin, viewport: screen, hasTouch: true, isMobile: true });
  try {
    const phone = await context.newPage();
    const errors: string[] = [];
    phone.on('pageerror', error => errors.push(error.message));
    await attachNativeCore(phone, nativeCore);
    await phone.goto('/');

    // The hub: every activity on one screen, none of it under the capsule that holds the collections.
    const resume = phone.getByRole('button', { name: `Continue ${book.source.title}`, exact: true });
    await expect(resume).toBeVisible();
    await expect(phone.getByRole('tablist')).toHaveCount(0);
    const destinations = phone.getByRole('toolbar', { name: 'Destinations', exact: true });
    const capsule = await box(destinations, 'Home capsule');
    for (const name of ['Plan', 'Knowledge', 'Material', 'Settings'])
      await expectTouchTargetOnScreen(destinations.getByRole('button', { name, exact: true }), name);
    for (const name of ['Read', 'Watch', 'Messenger', 'Review', 'Word Sync']) {
      const card = await box(phone.getByRole('button', { name, exact: true }), `${name} activity`);
      expect(card.y, `${name} activity top`).toBeGreaterThanOrEqual(0);
      expect(card.y + card.height, `${name} activity clears the capsule`).toBeLessThanOrEqual(capsule.y);
    }

    // A collection keeps the same capsule: the way back leads it and the current collection is marked.
    await destinations.getByRole('button', { name: 'Knowledge', exact: true }).click();
    await expect(phone.getByRole('heading', { name: 'Knowledge', exact: true })).toBeVisible();
    await expect(destinations.getByRole('button', { name: 'Knowledge', exact: true })).toHaveAttribute('aria-pressed', 'true');
    await expectTouchTargetOnScreen(destinations.getByRole('button', { name: 'Home', exact: true }), 'Home');
    await destinations.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(resume).toBeVisible();

    // An opened book fills the screen; its controls are one capsule and the text ends above it.
    await resume.click();
    const words = phone.getByTestId('reader-document-ready').getByRole('button', { name: /: untracked$/ });
    await expect(words.first()).toBeVisible({ timeout: 60_000 });
    const controls = phone.getByRole('toolbar', { name: 'Reader controls', exact: true });
    for (const name of ['Home', 'Previous passage', 'Next passage', 'Show vocabulary', 'More reader controls'])
      await expectTouchTargetOnScreen(controls.getByRole('button', { name, exact: true }), name);
    const controlsTop = (await box(controls, 'Reader capsule')).y;
    const text = await box(phone.getByRole('document', { name: 'Document text' }), 'Document text');
    expect(text.x).toBe(0);
    expect(text.width).toBe(screen.width);
    expect(text.y + text.height).toBeLessThanOrEqual(controlsTop);

    // Inspect the lowest word on the page: the drawer would cover it, so the screen rises under it.
    const lowest = () => words.evaluateAll((nodes, limit) => {
      let index = -1;
      let bottom = 0;
      nodes.forEach((node, position) => {
        const rect = node.getBoundingClientRect();
        if (rect.height > 0 && rect.bottom <= limit && rect.bottom > bottom) { bottom = rect.bottom; index = position; }
      });
      return { index, bottom };
    }, controlsTop);
    await expect.poll(async () => (await lowest()).bottom, { timeout: 60_000 }).toBeGreaterThan(screen.height * 0.6);
    // The open drawer hides the page from assistive technology, so the word is followed by its element.
    const word = await words.nth((await lowest()).index).elementHandle();
    if (!word) throw new Error('Inspected word is not attached');
    const resting = await word.boundingBox();
    if (!resting) throw new Error('Inspected word is not laid out');
    await word.click();
    const drawer = phone.getByTestId('inspector-panel');
    await expect(phone.getByTestId('inspector-footer').getByRole('button').first()).toBeVisible();
    const inView = async () => {
      const [at, panel] = [await word.boundingBox(), await drawer.boundingBox()];
      return !!at && !!panel && at.y >= 0 && at.y + at.height <= panel.y;
    };
    await expect.poll(inView).toBe(true);
    const peek = await box(drawer, 'Inspector drawer');
    expect(peek.x).toBe(0);
    expect(peek.width).toBe(screen.width);
    expect(Math.round(peek.y + peek.height)).toBe(screen.height);
    expect(peek.height).toBeLessThanOrEqual(screen.height * 0.7);

    // The tall detent still leaves the word in view; closing lets the page settle where it was.
    await expectTouchTargetOnScreen(drawer.getByRole('button', { name: 'Expand Inspector', exact: true }), 'Expand Inspector');
    await drawer.getByRole('button', { name: 'Expand Inspector', exact: true }).click();
    await expect(drawer.getByRole('button', { name: 'Collapse Inspector', exact: true })).toBeVisible();
    await expect.poll(async () => (await drawer.boundingBox())?.height ?? 0).toBeGreaterThan(screen.height * 0.8);
    // The peek is short enough to leave a low word alone; the tall detent is where the screen has to rise.
    expect(resting.y + resting.height, 'the word began where the tall drawer now is').toBeGreaterThan((await box(drawer, 'Tall Inspector drawer')).y);
    await expect.poll(inView).toBe(true);
    await expect(phone.getByTestId('inspector-footer').getByRole('button').first()).toBeInViewport({ ratio: 1 });
    await drawer.getByRole('button', { name: 'Close Inspector', exact: true }).click();
    await expect(drawer).toHaveCount(0);
    await expect.poll(async () => Math.round((await word.boundingBox())?.y ?? -1)).toBe(Math.round(resting.y));

    await controls.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(resume).toBeVisible();
    expect(errors).toEqual([]);
  } finally {
    await context.close();
  }
});
