/// <reference types="node" />
import path from 'node:path';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';

const english = 'org.mlearn.english';
for (const width of [390, 1280]) test(`a control is called what can be read on it, and what has no word of its own follows the language, at ${width}px @settings @reader @inspector`, async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width, height: 844 });
  await installPackage(page);
  const client = createRuntimeBrowserClient(nativeCore);
  const { source } = await client.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), english);
  await client.chooseInterfaceLanguage('fr');
  await page.goto('/settings');
  await expect(page.getByRole('combobox', { name: /^Langue de l'application: français/ })).toBeVisible();
  await page.goto('/reader?id=' + source.id);
  await page.getByTestId('reader-document-ready').getByRole('button', { name: /^children/i }).first().click();
  const save = page.getByTestId('inspector-panel').getByRole('button', { name: /^Enregistrer/ });
  await expect(save).toHaveAccessibleName(/^Enregistrer: children$/i);
});

test('pictures without a name are named in the language of the interface, also after it changed @home', async ({ page, nativeCore }) => {
  await installPackage(page);
  const client = createRuntimeBrowserClient(nativeCore);
  await client.importImages([path.resolve('tests/fixtures/ocr/vision/horizontal-mixed.png')], '', english);
  await page.goto('/');
  await expect(page.getByText('Image collection', { exact: true }).first()).toBeVisible();
  await client.chooseInterfaceLanguage('xx-long');
  await page.goto('/');
  await expect(page.getByText(/^⟦Ïmåĝé ćölléćtïöñ~+⟧$/).first()).toBeVisible();
});

for (const width of [390, 1280]) test(`the button in Settings says where it leads, at ${width}px @settings @knowledge`, async ({ page, nativeCore }) => {
  void nativeCore;
  await page.setViewportSize({ width, height: 844 });
  await installPackage(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click();
  await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Home', exact: true }).click();
  await expect(page).toHaveURL(/\/$/);
  await page.goto('/knowledge?packageId=' + english);
  await page.getByRole('button', { name: 'More destinations', exact: true }).first().click();
  await page.getByRole('menuitem', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await expect(page).toHaveURL(/knowledge/);
});
