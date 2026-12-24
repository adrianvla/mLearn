/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import path from 'node:path';
import type { Locator } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, installPackage } from './journeys/fixture';

/** What each level star lies on: a letter, a reading or a star of another word. A reading also keeps one pixel of air. */
const covered = (text: Locator) => text.evaluate(root => {
  type Box = { left: number; right: number; top: number; bottom: number };
  const stars = [...root.querySelectorAll('[data-level-star] svg, [data-level-stars-count]')].map(node => ({
    box: node.getBoundingClientRect() as Box, row: node.closest('[data-level-stars]') }));
  const meets = (a: Box, b: Box, air = 0) => a.left < b.right + air && b.left < a.right + air && a.top < b.bottom && b.top < a.bottom;
  const found: string[] = [];
  let measured = 0;
  for (const reading of root.querySelectorAll('rt')) {
    const box = reading.getBoundingClientRect(); measured += 1;
    if (stars.some(star => meets(star.box, box, 1))) found.push(`reading ${reading.textContent}`);
  }
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (!parent || !node.textContent?.trim() || parent.closest('[data-level-stars], rt, rp')) continue;
    const size = parseFloat(getComputedStyle(parent).fontSize);
    for (let at = 0; at < node.textContent.length; at++) {
      const range = document.createRange();
      range.setStart(node, at); range.setEnd(node, at + 1);
      const rect = range.getBoundingClientRect();
      // Across the column a letter is as wide as its font size; the range reports the taller line of the font.
      const center = (rect.left + rect.right) / 2;
      measured += 1;
      if (stars.some(star => meets(star.box, { left: center - size / 2, right: center + size / 2, top: rect.top, bottom: rect.bottom })))
        found.push(`letter ${node.textContent[at]}`);
    }
  }
  stars.forEach((star, index) => stars.slice(index + 1).forEach(other => {
    if (star.row !== other.row && meets(star.box, other.box)) found.push('stars of another word');
  }));
  return { stars: stars.length, measured, found };
});

for (const width of [1280, 390]) {
test(`vertical text keeps its level stars off letters and readings, and the Inspector off the word, at ${width}px @reader @inspector`, async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  await installPackage(page, /Japanese/);
  // A real letter with printed readings beside readings the language package adds.
  const opened = await client.openDocument(path.resolve('tests/fixtures/reader/aozora-missing-resources.epub'), 'org.mlearn.japanese');
  await page.goto(`/reader?id=${opened.source.id}`);
  const text = page.getByRole('document', { name: 'Document text', includeHidden: true });
  await expect(text.locator('[data-level-stars]').first()).toBeVisible();

  // The page turns vertical while its words are shown.
  if (width === 390) {
    await page.getByRole('button', { name: 'More reader controls', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Vertical text' }).click();
  } else {
    await page.getByRole('combobox', { name: /^Writing direction:/ }).click();
    await page.getByRole('option', { name: 'Vertical', exact: true }).click();
  }
  await expect(text.locator('section').first()).toHaveCSS('writing-mode', 'vertical-rl');
  // The narrow strip says nothing once the page is ready.
  const status = page.getByTestId('reader-status-text');
  if (width === 390) await expect(status).toHaveCount(0); else await expect(status).toHaveText('Ready');
  await expect.poll(async () => (await covered(text)).found).toEqual([]);
  const result = await covered(text);
  expect(result.stars).toBeGreaterThan(5);
  expect(result.measured).toBeGreaterThan(100);

  const word = text.getByRole('button', { name: /^転地: /, includeHidden: true }).first();
  await word.click();
  const panel = page.getByTestId('inspector-panel');
  await expect(panel).toContainText('change of air');
  await expect.poll(async () => {
    const [a, b] = await Promise.all([word.boundingBox(), panel.boundingBox()]);
    return a!.x + a!.width <= b!.x || b!.x + b!.width <= a!.x || a!.y + a!.height <= b!.y || b!.y + b!.height <= a!.y;
  }).toBe(true);
});
}
