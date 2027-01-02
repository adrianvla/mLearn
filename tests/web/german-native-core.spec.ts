/// <reference types="node" />
import { mkdir, writeFile } from 'node:fs/promises';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';

const german = 'org.mlearn.german';
for (const width of [390, 1280]) test(`German says a word in the language that was chosen, and names the language of a pack that only fills in, at ${width}px @reader @inspector`, async ({ page, nativeCore }, info) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width, height: 844 });
  await mkdir(info.outputDir, { recursive: true });
  // French was chosen. Its small pack does not have the tree, and the English one does.
  await nativeCore.offerGerman(['fr', 'en', null]);
  await installPackage(page, 'German');
  const file = info.outputPath('Garten.txt');
  await writeFile(file, 'Der Tisch. Der Baum.\n');
  const { source } = await createRuntimeBrowserClient(nativeCore).openDocument(file, german);
  await page.goto('/reader?id=' + source.id);
  const text = page.getByTestId('reader-document-ready'), panel = page.getByTestId('inspector-panel');
  const shot = (name: string) => page.screenshot({ path: info.outputPath(`german-${name}-${width}.png`), animations: 'disabled' });
  await text.getByRole('button', { name: /^Tisch/ }).click();
  await expect(panel.getByTestId('inspector-meaning')).toHaveText('la table');
  await expect(panel).toContainText('Der Tisch ist gedeckt.');
  await expect(panel).toContainText('La table est mise.');
  await expect(panel.getByText('English', { exact: true })).toHaveCount(0);
  await shot('first');
  await page.keyboard.press('Escape');
  await expect(panel).toHaveCount(0);
  await text.getByRole('button', { name: /^Baum/ }).click();
  await expect(panel.getByTestId('inspector-meaning')).toHaveText('tree');
  await expect(panel.getByText('English', { exact: true }).first()).toBeVisible();
  await shot('second');
});
