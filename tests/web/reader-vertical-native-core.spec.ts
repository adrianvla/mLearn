/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import path from 'node:path';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, installPackage } from './journeys/fixture';
import { coveredByStars } from './level-stars';

for (const width of [1280, 390]) {
test(`vertical text keeps its level stars off letters and readings, and the Inspector off the word, at ${width}px @reader @inspector`, async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  await installPackage(page, /Japanese/);
  await client.showWordMark('reader', 'level', true);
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
  await expect.poll(async () => (await coveredByStars(text)).found).toEqual([]);
  const result = await coveredByStars(text);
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
