/// <reference types="node" />
import { test, expect, type Page } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { attachRuntimeBrowserQa, startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { englishCatalog } from './native-profiles';

const english = 'org.mlearn.english';
const screens: readonly { readonly path: string; readonly shown: (page: Page) => ReturnType<Page['getByTestId']> }[] = [
  { path: '/', shown: page => page.getByTestId('home-open-read') },
  { path: `/knowledge?packageId=${english}`, shown: page => page.getByRole('button', { name: 'Select items', exact: true }) },
  { path: '/materials', shown: page => page.getByTestId('material-add') },
  { path: '/messenger', shown: page => page.getByRole('button', { name: 'Start a conversation', exact: true }) },
  { path: `/review?activity=word_sync&packageId=${english}`, shown: page => page.getByRole('button', { name: 'Start Word Sync', exact: true }) },
  { path: '/settings', shown: page => page.getByRole('combobox', { name: /English/ }).first() },
];

test('a screen that opens while the core works for five seconds shows its content afterwards without a press @review', async ({ page }, info) => {
  // The first test that needs the English word list builds it, which takes minutes on a slow machine.
  test.setTimeout(300_000);
  const backend = await startRuntimeBrowserQa({ profile: info.outputPath('busy-profile'), template: englishCatalog() });
  const client = createRuntimeBrowserClient(backend);
  try {
    await client.availablePackages();
    await attachRuntimeBrowserQa(page, backend.url);
    let working: Promise<void> = Promise.resolve();
    await page.route(`${backend.url}/invoke`, async route => { await working; await route.fallback(); });
    for (const { path, shown } of screens) {
      // The time itself is what is tested: as long as the core may work, and shorter than a screen waits.
      working = new Promise(resolve => setTimeout(resolve, 5_000));
      await page.goto(path);
      await expect.soft(shown(page), path).toBeEnabled({ timeout: 20_000 });
      await expect.soft(page.getByText('mLearn is finishing another task. Try again in a moment.'), path).toHaveCount(0);
      await expect.soft(page.getByRole('button', { name: /^Retry/ }), path).toHaveCount(0);
    }
  } finally {
    await page.unrouteAll({ behavior: 'ignoreErrors' });
    await backend.close();
  }
});
