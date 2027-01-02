/// <reference types="node" />
import { mkdir, writeFile } from 'node:fs/promises';
import { builtInThemes } from '@mlearn/theme';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';

const english = 'org.mlearn.english';
for (const width of [390, 1280]) test(`a meaning, its example and a remark stand apart, and the word is marked in the example, at ${width}px @inspector @reader`, async ({ page, nativeCore }, info) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width, height: 844 });
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  await mkdir(info.outputDir, { recursive: true });
  const file = info.outputPath('food.txt');
  await writeFile(file, 'You find good food anywhere here, and none of it is absolute.\n');
  const { source } = await client.openDocument(file, english);
  await page.goto('/reader?id=' + source.id);
  await page.getByTestId('reader-document-ready').getByRole('button', { name: /^anywhere: / }).click();
  const panel = page.getByTestId('inspector-panel');
  await expect(panel.getByTestId('inspector-meaning')).toHaveText('at or in or to any place');
  const example = panel.getByTestId('example-sentence');
  await expect(example).toHaveText('you can find this food anywhere');
  const colour = (part: typeof example) => part.evaluate(node => getComputedStyle(node).color);
  expect(await colour(example.getByText('anywhere', { exact: true }))).not.toBe(await colour(example));
  await expect(panel.getByText('‘anyplace’ is used informally for ‘anywhere’', { exact: true })).toBeVisible();
  for (const [at, theme] of builtInThemes.slice(0, 2).entries()) {
    await client.saveTheme(theme, (await client.snapshot()).revision);
    await page.goto('/reader?id=' + source.id);
    await page.getByTestId('reader-document-ready').getByRole('button', { name: /^anywhere: / }).click();
    await expect(example).toBeVisible();
    await page.screenshot({ path: info.outputPath(`anywhere-${width}-${at ? 'dark' : 'light'}.png`), animations: 'disabled' });
  }
  // A word saved from here keeps the meaning as one text of its own.
  await panel.getByRole('button', { name: /^Save/ }).first().click();
  await expect.poll(async () => (await client.materials({ query: '', after: null, sourceId: null, includeExcluded: false })).items.map(item => item.content.meaning)).toEqual(['at or in or to any place']);
});
