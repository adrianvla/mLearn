/// <reference types="node" />
import { expect } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { test, openNativeConversation } from './messenger-native-fixture';

const failedReply = 'This reply couldn’t be generated.';

test('sending with no provider names the missing provider and opens its setup in place @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Is anyone there?');
  await composer.press('Enter');
  await expect(page.getByText('No AI provider is set up.', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Retry action', exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Set up provider', exact: true }).click();
  const provider = page.getByRole('dialog', { name: 'Conversation provider', exact: true });
  await provider.getByRole('textbox', { name: 'Chat completions endpoint', exact: true }).fill(`${nativeCore.url}/v1`);
  await provider.getByRole('textbox', { name: 'Model', exact: true }).fill('fixture-local');
  await provider.getByRole('button', { name: 'Save endpoint and model', exact: true }).click();
  await expect(provider.getByRole('button', { name: 'Save endpoint and model', exact: true })).toBeEnabled();
  await expect(provider.getByRole('alert')).toHaveCount(0);
  await provider.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(page.getByText('No AI provider is set up.', { exact: true })).toHaveCount(0);
  await expect(composer).toHaveValue('Is anyone there?');
  await composer.press('Enter');
  await expect(page.getByTestId('conversation-history').getByText('Children walked home.', { exact: true })).toBeVisible();
  expect(nativeCore.metadata().providerRequests).toBe(1);
});

test('a failed reply offers Retry beside it after reopening and leaves no empty reply once retried @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  nativeCore.providerMode('fail');
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Will this reply arrive?');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByText(failedReply, { exact: true })).toBeVisible();
  await expect(history.getByRole('button', { name: 'Retry response', exact: true })).toBeVisible();
  await page.reload();
  await page.getByRole('button', { name: 'Coach', exact: true }).click();
  await expect(history.getByText(failedReply, { exact: true })).toBeVisible();
  nativeCore.providerMode('complete');
  await history.getByRole('button', { name: 'Retry response', exact: true }).click();
  await expect(history.getByText('Children walked home.', { exact: true })).toBeVisible();
  await expect(history.getByRole('button', { name: 'Retry response', exact: true })).toHaveCount(0);
  await expect(history.getByText(failedReply, { exact: true })).toHaveCount(0);
  // One reply remains: the failed attempt it replaced leaves no empty bubble behind.
  await expect(history.getByText('Coach', { exact: true })).toHaveCount(1);
});

test('reopening a long conversation lands on the latest reply and keeps a new send in view @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  for (let index = 0; index < 8; index++) {
    await composer.fill(`History question ${index}`);
    await composer.press('Enter');
    await expect(page.getByText(`History question ${index}`, { exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Show analysis', exact: true }).last()).toBeEnabled();
    await expect(composer).toHaveValue('');
  }
  await page.reload();
  await page.getByRole('button', { name: 'Coach', exact: true }).click();
  await expect(page.getByText('History question 7', { exact: true })).toBeInViewport();
  await expect(page.getByRole('button', { name: 'Latest', exact: true })).toHaveCount(0);
  nativeCore.providerMode('fail');
  await composer.fill('One more question');
  await composer.press('Enter');
  await expect(page.getByText('One more question', { exact: true })).toBeInViewport();
  await expect(page.getByText(failedReply, { exact: true })).toBeInViewport();
});

test('a failed copy says so inside the message dialog, offers no futile retry and leaves the history untouched @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Copy me, please.');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByText('Children walked home.', { exact: true })).toBeVisible();
  await page.route(`${nativeCore.url}/invoke`, async route => {
    if (route.request().postDataJSON()?.command === 'copy_text') await route.abort('failed');
    else await route.continue();
  });
  const meta = history.getByRole('button', { name: 'Show analysis', exact: true }).first();
  const before = await meta.boundingBox();
  await history.getByRole('button', { name: 'Message actions', exact: true }).first().click();
  const dialog = page.getByRole('dialog', { name: 'Your message', exact: true });
  await dialog.getByRole('button', { name: 'Copy message', exact: true }).click();
  await expect(dialog.getByText('This message couldn’t be copied. Select its text above to copy it.', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Retry action', exact: true })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('This action didn’t finish.', { exact: true })).toHaveCount(0);
  await expect(page.getByText('This message couldn’t be copied. Select its text above to copy it.', { exact: true })).toHaveCount(0);
  expect(await meta.boundingBox()).toEqual(before);
});

test('a search with no match offers Clear search beside its message and brings the list back @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const search = page.getByTestId('conversation-search');
  await search.fill('zzzz');
  const empty = page.getByText('No matching conversations.', { exact: true });
  await expect(empty).toBeVisible();
  const clear = page.getByRole('button', { name: 'Clear search', exact: true });
  await expect(clear).toBeVisible();
  const [message, action] = await Promise.all([empty.boundingBox(), clear.boundingBox()]);
  expect((action?.y ?? 0) - ((message?.y ?? 0) + (message?.height ?? 0))).toBeLessThan(48);
  await clear.click();
  await expect(search).toHaveValue('');
  await expect(empty).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Coach', exact: true }).first()).toBeVisible();
});

test('an empty chat list offers Start a conversation beside its message at every width @messenger', async ({ page }) => {
  const backend = await startRuntimeBrowserQa({ profile: `.mlearn/m03-m07/m07-messenger/empty-${randomUUID()}` });
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto('/messenger');
      const empty = page.getByText('No conversations.', { exact: true });
      await expect(empty).toBeVisible();
      const start = page.getByRole('button', { name: 'Start a conversation', exact: true });
      await expect(start).toBeVisible();
      const [message, action] = await Promise.all([empty.boundingBox(), start.boundingBox()]);
      expect(Math.abs((action?.x ?? 0) - (message?.x ?? 0))).toBeLessThan(24);
      expect((action?.y ?? 0) - ((message?.y ?? 0) + (message?.height ?? 0))).toBeLessThan(48);
    }
  } finally {
    await backend.close();
  }
});
