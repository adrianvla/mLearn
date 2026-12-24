import { randomUUID } from 'node:crypto';
import { rm } from 'node:fs/promises';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { expect, installPackage, test } from './journeys/fixture';

test('General names the learning language once it is installed, and Home starts with the chosen one @settings @home', async ({ page, nativeCore: _runtime }) => {
  test.setTimeout(90_000);
  await page.goto('/settings');
  await expect(page.getByRole('combobox', { name: 'App Language: English', exact: true })).toBeVisible();
  await expect(page.getByText('Language data installed', { exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Get a language', exact: true }).click();
  await expect(page).toHaveURL(/section=plugins$/);
  await installPackage(page, /Japanese/);
  await installPackage(page);

  await page.getByRole('button', { name: 'General', exact: true }).click();
  const learning = page.getByRole('combobox', { name: /^Learning Language: / });
  await expect(page.getByText('Language data installed', { exact: true })).toHaveCount(1);
  for (const name of [/^Japanese/, /^English/]) {
    await learning.click();
    await page.getByRole('option', { name }).click();
    await expect(learning).toHaveText(name);
    await page.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(page.getByTestId('source-language-select')).toHaveText(name);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await expect(learning).toHaveText(name);
  }
});

test('Developer Mode is one switch for pointer, keyboard and touch @settings', async ({ page }) => {
  await page.goto('/settings');
  const developer = page.getByRole('switch', { name: 'Developer Mode', exact: true });
  await expect(developer).not.toBeChecked();
  await developer.click();
  await expect(developer).toBeChecked();
  await expect(page.getByRole('button', { name: 'Developer', exact: true })).toBeVisible();
  await developer.press('Space');
  await expect(developer).not.toBeChecked();
  await developer.press('Enter');
  await expect(developer).toBeChecked();
  await page.setViewportSize({ width: 390, height: 844 });
  const box = await developer.boundingBox();
  expect(Math.min(box?.width ?? 0, box?.height ?? 0)).toBeGreaterThanOrEqual(44);
});

test('a paired device is never an identifier, and its last sync is in local time @settings @m17', async ({ page, nativeCore }) => {
  const phone = await startRuntimeBrowserQa({ profile: `.mlearn/m17/profiles/${randomUUID()}` });
  try {
    const [here, there] = [createRuntimeBrowserClient(nativeCore), createRuntimeBrowserClient(phone)];
    const { port, pin } = await here.devices({ kind: 'receive', peer: null });
    await there.devices({ kind: 'connect', address: `127.0.0.1:${port}`, peer: null, pin });
    await expect.poll(async () => (await here.devices({ kind: 'status' })).port).toBeNull();
    const { peers: [peer] } = await here.devices({ kind: 'status' });
    expect(peer?.name).toBeTruthy();
    await page.goto('/settings?section=devices');
    const local = await page.evaluate(at => new Date(`${at.replace(' ', 'T')}Z`)
      .toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }), peer?.lastSync ?? '');
    await expect(page.getByText(`Last sync ${local}`, { exact: true })).toBeVisible();
    await expect(page.getByText('Paired device', { exact: true })).toHaveCount(0);
    await expect(page.getByText(/UTC|^Device [0-9a-f]{8}$|^Its clock is /)).toHaveCount(0);

    await nativeCore.crashRestart();
    await page.reload();
    await expect(page.getByText('Paired device', { exact: true })).toBeVisible();
    await expect(page.getByText(`Last sync ${local}`, { exact: true })).toBeVisible();
  } finally {
    await phone.close();
    await rm(phone.profile, { recursive: true, force: true });
  }
});
