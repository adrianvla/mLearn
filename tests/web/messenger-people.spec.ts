/// <reference types="node" />
import { expect } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { builtInThemes, resolveTheme } from '../../packages/theme/src/theme';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { test, openNativeConversation } from './messenger-native-fixture';

test('only a message of the other person offers its analysis @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('My own words');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByText('Children walked home.', { exact: true })).toBeVisible();
  const analysis = history.getByRole('button', { name: 'Show analysis', exact: true });
  await expect(analysis.last()).toBeEnabled();
  await expect(analysis).toHaveCount(1);
  const [own, reply, link] = await Promise.all([
    history.getByText('My own words', { exact: true }).boundingBox(),
    history.getByText('Children walked home.', { exact: true }).boundingBox(), analysis.boundingBox()]);
  expect(own!.y).toBeLessThan(reply!.y);
  expect(link!.y).toBeGreaterThan(reply!.y);
});

test('Connected appears after the provider answered, and a failed answer says so in its place @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const connected = page.getByText('Connected', { exact: true });
  // A saved endpoint is not an answer.
  await expect(connected).toHaveCount(0);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Are you there?');
  await composer.press('Enter');
  await expect(connected).toBeVisible();
  nativeCore.providerMode('fail');
  await expect(composer).toHaveValue('');
  await composer.fill('And now?');
  await composer.press('Enter');
  await expect(page.getByText('Not connected', { exact: true })).toBeVisible();
  await expect(connected).toHaveCount(0);
  await page.getByRole('button', { name: 'Check provider', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'Conversation provider', exact: true })).toBeVisible();
});

test('Connected has the ink of a saved theme that arrives after the conversation @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const client = createRuntimeBrowserClient(nativeCore);
  const dark = builtInThemes.find(theme => theme.id === 'mlearn.dark-quartz')!;
  await client.saveTheme({ ...dark }, (await client.snapshot()).revision);
  const chat = (await client.conversations()).items[0]!;
  await page.emulateMedia({ colorScheme: 'light' });
  let release = () => {};
  const released = new Promise<void>(resolve => { release = resolve; });
  // The screen asks first, for its languages; the app asks after it and takes the theme from that answer.
  let asked = 0;
  await page.route(`${nativeCore.url}/invoke`, async route => {
    const request = route.request().postDataJSON()?.args?.request;
    if (typeof request === 'string' && JSON.parse(request).type === 'snapshot' && ++asked > 1) await released;
    await route.fallback();
  });
  await page.goto(`/messenger?id=${chat.id}`);
  await expect(page.getByText('Conversation · Direct history', { exact: true }).last()).toBeVisible();
  release();
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await expect(composer).toHaveAttribute('placeholder', /English/);
  await composer.fill('Are you there?');
  await composer.press('Enter');
  const connected = page.getByText('Connected', { exact: true });
  await expect(connected).toBeVisible();
  await expect(connected.locator('xpath=preceding-sibling::*').first()).toHaveAttribute('stroke', resolveTheme(dark).feedback.success);
  await page.unrouteAll({ behavior: 'wait' });
});

test('a contact keeps the picture chosen for it, and choosing one leaves the history as it was @messenger', async ({ page, nativeCore }, info) => {
  test.setTimeout(60_000);
  const portrait = info.outputPath('portrait.png'), text = info.outputPath('notes.png');
  await writeFile(portrait, Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64'));
  await writeFile(text, 'not a picture');
  await openNativeConversation(page, nativeCore);
  await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Hello');
  await page.getByRole('textbox', { name: 'Message', exact: true }).press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByRole('button', { name: 'Show analysis', exact: true })).toBeEnabled();
  const pictures = page.getByTestId('avatar').locator('img');
  await expect(page.getByTestId('avatar')).toHaveCount(2);
  await expect(pictures).toHaveCount(0);

  await page.getByRole('button', { name: 'Contacts', exact: true }).click();
  await page.getByRole('button', { name: 'Coach', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit contact', exact: true });
  nativeCore.pickNext(text);
  await editor.getByRole('button', { name: 'Choose picture', exact: true }).click();
  await expect(editor.getByText('notes.png', { exact: true })).toBeVisible();
  await editor.getByRole('button', { name: 'Save contact', exact: true }).click();
  await expect(editor.getByText('This picture couldn’t be used. Choose a PNG, JPEG or WebP up to 8 MB.', { exact: true })).toBeVisible();
  await expect(editor.getByRole('button', { name: 'Retry action', exact: true })).toHaveCount(0);
  nativeCore.pickNext(portrait);
  await editor.getByRole('button', { name: 'Change picture', exact: true }).click();
  await expect(editor.getByText('portrait.png', { exact: true })).toBeVisible();
  await editor.getByRole('button', { name: 'Save contact', exact: true }).click();
  await expect(editor).toBeHidden();
  await expect(pictures).toHaveCount(2);
  expect(nativeCore.releasedPicks).toEqual([text, portrait]);
  await expect(history.getByRole('button', { name: 'Show analysis', exact: true })).toBeEnabled();
  await expect(history.getByText(/Reply out of date/)).toHaveCount(0);

  await nativeCore.crashRestart();
  await page.reload();
  await page.getByRole('button', { name: 'Coach', exact: true }).click();
  await expect(pictures).toHaveCount(2);
});
