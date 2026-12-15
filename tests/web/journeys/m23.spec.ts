import path from 'node:path';
import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { test, expect, attachNativeCore, installPackage } from './fixture';

// PLAN M23 (proposal A, content first): on a touch device the main activities sit in a bottom
// bar, an opened book takes the whole screen with chrome that leaves while reading on, and the
// Inspector is a bottom sheet with two detents. A desktop window of the same width is unchanged.
test('M23 touch layout: activity tabs, collapsing Reader chrome and the Inspector sheet @m23 @home @reader @inspector', async ({ page, browser, nativeCore }) => {
  test.setTimeout(180_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  const book = await client.openDocument(path.resolve('tests/fixtures/reader/war-and-peace-pg2600.epub'), 'org.mlearn.english');

  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/');
  await expect(page.getByRole('button', { name: `Continue ${book.source.title}`, exact: true })).toBeVisible();
  await expect(page.getByRole('tablist')).toHaveCount(0);

  const context = await browser.newContext({ baseURL: new URL(page.url()).origin, viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    const phone = await context.newPage();
    const errors: string[] = [];
    phone.on('pageerror', error => errors.push(error.message));
    await attachNativeCore(phone, nativeCore);
    await phone.goto('/');
    const tabs = phone.getByRole('tablist', { name: 'Activities', exact: true });
    const tab = (name: string) => tabs.getByRole('tab', { name, exact: true });
    await expect(tab('Home')).toHaveAttribute('aria-selected', 'true');
    for (const name of ['Home', 'Read', 'Watch', 'Review', 'Chat']) {
      const bounds = await tab(name).boundingBox();
      if (!bounds) throw new Error(`${name} tab is not laid out`);
      expect(Math.min(bounds.width, bounds.height)).toBeGreaterThanOrEqual(44);
      expect(bounds.y + bounds.height).toBeLessThanOrEqual(844);
    }
    await tab('Read').click();
    await expect(phone.getByRole('heading', { name: 'Open a document', exact: true })).toBeVisible();
    await expect(tab('Read')).toHaveAttribute('aria-selected', 'true');
    await tab('Review').click();
    await expect(phone.getByRole('heading', { name: 'Review', exact: true })).toBeVisible();
    await expect(tab('Review')).toHaveAttribute('aria-selected', 'true');
    await phone.goBack();
    await expect(tab('Home')).toHaveAttribute('aria-selected', 'true');

    // An opened book owns the screen: no tabs, and its first line starts clear of the floating toolbar.
    await phone.getByRole('button', { name: `Continue ${book.source.title}`, exact: true }).click();
    const text = phone.getByRole('document', { name: 'Document text' });
    const words = phone.getByTestId('reader-document-ready').getByRole('button', { name: /: untracked$/ });
    await expect(words.first()).toBeVisible({ timeout: 60_000 });
    await expect(tabs).toHaveCount(0);
    const toolbar = phone.getByTestId('reader-toolbar');
    const reveal = phone.getByRole('button', { name: 'Show reader controls', exact: true });
    const chromeHeight = (await toolbar.boundingBox())?.height ?? 0;
    expect(chromeHeight).toBeGreaterThan(0);
    await expect.poll(async () => (await text.locator(':scope > div').first().boundingBox())?.y ?? 0).toBeGreaterThanOrEqual(chromeHeight);
    const canvas = await text.boundingBox();
    expect(canvas).toMatchObject({ x: 0, y: 0, width: 390, height: 844 });

    const touch = await context.newCDPSession(phone);
    const swipe = (yDistance: number) => touch.send('Input.synthesizeScrollGesture', { x: 195, y: 420, yDistance, gestureSourceType: 'touch', speed: 1600 });
    await swipe(-900);
    await expect(reveal).toBeVisible();
    await expect(toolbar.locator('..')).toHaveAttribute('aria-hidden', 'true');
    await swipe(300);
    await expect(reveal).toHaveCount(0);
    await expect(toolbar.locator('..')).not.toHaveAttribute('aria-hidden', 'true');
    await expect(phone.getByTestId('reader-title')).toBeVisible();
    await swipe(-900);
    await reveal.click();
    await expect(reveal).toHaveCount(0);
    expect(await text.evaluate(node => node.scrollTop)).toBeGreaterThan(600);

    // The Inspector rises from the bottom edge, leaves the text above it, then expands and closes.
    const word = words.first();
    await word.scrollIntoViewIfNeeded();
    await word.click();
    const sheet = phone.getByTestId('inspector-panel');
    await expect(phone.getByTestId('inspector-footer').getByRole('button').first()).toBeVisible();
    const peek = await sheet.boundingBox();
    if (!peek) throw new Error('Inspector sheet is not laid out');
    expect(peek.x).toBe(0);
    expect(peek.width).toBe(390);
    expect(Math.round(peek.y + peek.height)).toBe(844);
    expect(peek.height).toBeLessThanOrEqual(844 * 0.5);
    await sheet.getByRole('button', { name: 'Expand Inspector', exact: true }).click();
    await expect(sheet.getByRole('button', { name: 'Collapse Inspector', exact: true })).toBeVisible();
    await expect.poll(async () => (await sheet.boundingBox())?.height ?? 0).toBeGreaterThan(844 * 0.8);
    await expect(phone.getByTestId('inspector-footer').getByRole('button').first()).toBeInViewport({ ratio: 1 });
    await sheet.getByRole('button', { name: 'Close Inspector', exact: true }).click();
    await expect(sheet).toHaveCount(0);
    expect(errors).toEqual([]);
  } finally {
    await context.close();
  }
});
