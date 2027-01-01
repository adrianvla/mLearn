/// <reference types="node" />
import type { Page } from '@playwright/test';
import { lengthened } from '../../packages/texts/src/languages';
import { builtInThemes } from '@mlearn/theme';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { attachNativeCore, expect, installPackage, test } from './journeys/fixture';
import { englishCatalog } from './native-profiles';

/** The header and the content of the screen that is shown; another one can stay mounted behind it. */
const regions = (page: Page) => page.evaluate(() => {
  const shown = (id: string) => [...document.querySelectorAll(`[data-testid="${id}"]`)].find(node => node.getClientRects().length)!;
  const header = shown('app-shell-header'), content = shown('app-shell-content');
  return { headerScrolls: header.scrollHeight > header.clientHeight, contentHasHalf: content.getBoundingClientRect().height >= innerHeight / 2 };
});

test('in the smallest window with the largest text a header scrolls and leaves at least half to the content @home @knowledge', async ({ page, nativeCore }) => {
  await page.setViewportSize({ width: 420, height: 560 });
  await installPackage(page);
  const client = createRuntimeBrowserClient(nativeCore);
  await client.saveTheme({ ...builtInThemes[0], textScale: 2 }, (await client.snapshot()).revision);
  await page.goto('/');
  await expect(page.getByTestId('home-open-review')).toBeVisible();
  await expect.poll(() => regions(page)).toEqual({ headerScrolls: true, contentHasHalf: true });
  await page.goto('/knowledge');
  await expect(page.getByRole('button', { name: 'Prepare Knowledge collection', exact: true })).toBeVisible();
  await expect.poll(() => regions(page)).toEqual({ headerScrolls: true, contentHasHalf: true });
});

/** By its English, or as the long language has it, once its folder has moved. */
const words = (english: string) => new RegExp(`^(?:${english}$|${lengthened(english).replace(/~*⟧$/, '')})`);
test('with long words the bar that acts on a selection stays in view, and the rows above it give way @knowledge', async ({ page }, info) => {
  test.setTimeout(300_000);
  const backend = await startRuntimeBrowserQa({ profile: info.outputPath('profile'), template: englishCatalog() });
  try {
    await attachNativeCore(page, backend);
    await createRuntimeBrowserClient(backend).chooseInterfaceLanguage('xx-long');
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto('/knowledge?packageId=org.mlearn.english');
    const entry = page.getByTestId(/^knowledge-target-/).first();
    await expect(entry).toBeVisible();
    await page.getByRole('button', { name: words('Select items') }).click();
    await entry.getByRole('button', { name: /^(?:Select |⟦Šéléćt )/ }).click();
    const practise = page.getByRole('button', { name: words('Practise selected') });
    const bar = [page.getByRole('button', { name: words('Add selected to Material') }), page.getByRole('button', { name: words('Selection actions') }),
      page.getByRole('combobox', { name: new RegExp(lengthened('Practice').replace(/~*⟧$/, '')) }), practise];
    for (const control of bar) await expect(control).toBeInViewport({ ratio: 1 });
    expect((await regions(page)).contentHasHalf).toBe(true);
    // Also while the list is scrolled.
    await page.getByTestId('app-shell-content').evaluate(node => { node.scrollTop = 2000; });
    await expect(practise).toBeInViewport({ ratio: 1 });
  } finally { await backend.close(); }
});
