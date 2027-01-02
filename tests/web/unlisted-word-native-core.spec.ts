/// <reference types="node" />
import { mkdir, writeFile } from 'node:fs/promises';
import type { Locator, Page } from '@playwright/test';
import { builtInThemes } from '@mlearn/theme';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, test } from './journeys/fixture';
import { film, line, open, packageId, seek } from './watch-film';

/** The panel says that there is nothing, and offers neither to save the word nor to call it known. */
async function saysNothing(page: Page, word: Locator) {
  await word.click();
  const panel = page.getByTestId('inspector-panel');
  await expect(panel.getByTestId('inspector-no-entry')).toHaveText('The dictionary you use doesn’t have this word.');
  await expect(panel).toContainText('Brindlewick');
  await expect(panel.getByRole('button', { name: /Save|Known|Explain/ })).toHaveCount(0);
  await expect(panel.getByText('Inspect', { exact: true })).toHaveCount(0);
}
for (const width of [390, 1280]) test(`a word that the dictionary does not have is pressed like any other, at ${width}px @reader @watch @inspector`, async ({ page, nativeCore }, info) => {
  test.setTimeout(150_000);
  await page.setViewportSize({ width, height: 844 });
  await mkdir(info.outputDir, { recursive: true });
  const client = createRuntimeBrowserClient(nativeCore);
  const source = await film(page, nativeCore, info.outputDir, undefined, 'Brindlewick, house');
  const file = info.outputPath('Village.txt');
  await writeFile(file, 'Brindlewick, a house.\n');
  const { source: book } = await client.openDocument(file, packageId);
  await page.goto('/reader?id=' + book.id);
  const text = page.getByTestId('reader-document-ready');
  const word = text.getByRole('button', { name: 'Brindlewick', exact: true });
  const colour = (part: Locator) => part.evaluate(node => getComputedStyle(node).color);
  await expect(word).toBeVisible();
  // The comma behind it is still no word, and the word has the colour of plain text.
  await expect(text.getByRole('button', { name: /^,/ })).toHaveCount(0);
  expect(await colour(word)).toBe(await colour(text.getByText(',', { exact: false }).first()));
  for (const [at, theme] of builtInThemes.slice(0, 2).entries()) {
    await client.saveTheme(theme, (await client.snapshot()).revision);
    await page.goto('/reader?id=' + book.id);
    await saysNothing(page, word);
    await page.screenshot({ path: info.outputPath(`unlisted-${width}-${at ? 'dark' : 'light'}.png`), animations: 'disabled' });
  }
  await open(page, source);
  await seek(page, 25);
  await saysNothing(page, line(page).getByRole('button', { name: 'Brindlewick', exact: true }));
  expect((await client.materials({ query: '', after: null, sourceId: null, includeExcluded: true })).items).toHaveLength(0);
});
