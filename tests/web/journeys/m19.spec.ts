import { randomUUID } from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, installPackage } from './fixture';
import { openSavedCard } from '../inspector-knowledge';

test('M19 a denied region admits no source; copied text can be inspected, saved and revisited @m19 @reader @inspector @material', async ({ page, nativeCore }, info) => {
  test.setTimeout(180_000);
  const temporary = await mkdtemp(path.join(tmpdir(), 'mlearn-m19-'));
  const copied = path.join(temporary, 'Copied text.txt');
  const original = 'At dawn, children walked beside the river.';
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  try {
    await writeFile(copied, original);
    await page.addInitScript(() => Object.defineProperty(window, '__MLEARN_SCREEN_CAPTURE__', { value: true }));
    await page.route(`${nativeCore.url}/invoke`, async route => {
      const body = route.request().postDataJSON();
      if (body.command !== 'capture_external') return route.fallback();
      // The browser cannot own macOS's picker or pasteboard. Only this OS boundary
      // is substituted; document admission, analysis, capture and Return use Rust.
      if (body.args.request.kind === 'screen') {
        await route.fulfill({ json: { error: { state: 'permission_denied' } } });
        return;
      }
      const opened = await client.openDocument(copied, body.args.request.packageId);
      await route.fulfill({ json: { value: { state: 'captured', sourceId: opened.source.id } } });
    });
    await installPackage(page);
    await page.goto('/reader');
    await page.getByRole('button', { name: 'Capture screen region', exact: true }).click();
    await expect(page.getByText(/Allow mLearn in Screen & System Audio Recording/)).toBeVisible();
    await expect(page).toHaveURL(/\/reader$/);
    expect(await client.recentDocuments()).toEqual([]);
    await page.screenshot({ path: info.outputPath('m19-permission-denied.png') });

    await page.getByRole('button', { name: 'Look up copied text', exact: true }).click();
    await expect(page.getByTestId('reader-title')).toHaveText('Copied text');
    const originalUrl = page.url();
    await rm(copied);
    const word = page.getByRole('button', { name: /^children: / }).first();
    await word.click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Capture children', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'mLearn card', exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('m19-inspected-and-saved.png') });

    const material = (await client.materials({ after: null, query: 'children', sourceId: null, includeExcluded: false })).items;
    expect(material.map(item => item.content.source)).toEqual([
      expect.objectContaining({
        text: original,
        locator: expect.objectContaining({ kind: 'document', selectionStart: 9, selectionEnd: 17 }),
      }),
    ]);
    await openSavedCard(inspector);
    await page.getByRole('dialog').getByRole('button', { name: 'Return to source', exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`${new URL(originalUrl).searchParams.get('id')}`));
    await expect(word).toBeVisible();
    await page.screenshot({ path: info.outputPath('m19-returned.png') });
  } finally {
    await rm(temporary, { recursive: true, force: true });
  }
});
