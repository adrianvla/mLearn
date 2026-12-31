import { randomUUID } from 'node:crypto';
import { rm } from 'node:fs/promises';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { expect, installPackage, test } from './journeys/fixture';

test('General names the learning language once it is installed, and Home starts with the chosen one @settings @home', async ({ page, nativeCore: _runtime }) => {
  test.setTimeout(90_000);
  await page.goto('/settings');
  await expect(page.getByRole('combobox', { name: 'App Language: English (system)', exact: true })).toBeVisible();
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

test('the learning language is the same after a restart, and one that is gone is never replaced silently @settings @home', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  await installPackage(page, /Japanese/);
  await installPackage(page);
  const home = page.getByTestId('source-language-select');
  const learning = page.getByRole('combobox', { name: /^Learning Language: / });
  // The first one stays, although the other sorts before it.
  for (const [path, picker] of [['/knowledge', 'Knowledge language'], ['/plan', 'Language'], ['/materials', 'New Material language'],
    ['/review?activity=calibration', 'Word Sync language']] as const) {
    await page.goto(path);
    await expect(page.getByRole('combobox', { name: new RegExp(`^${picker}: `) })).toHaveText(/^Japanese/);
  }
  await page.goto('/');
  await expect(home).toHaveText(/^Japanese/);
  await home.click();
  await page.getByRole('option', { name: /^English/ }).click();
  await expect(home).toHaveText(/^English/);

  await nativeCore.crashRestart();
  // Every name the picker shows from the first frame on.
  await page.addInitScript(() => {
    const names: string[] = [];
    Object.assign(window, { pickerNames: names });
    const look = () => {
      const name = document.querySelector('[data-testid="source-language-select"]')?.textContent;
      if (name && names.at(-1) !== name) names.push(name);
      requestAnimationFrame(look);
    };
    look();
  });
  await page.goto('/');
  await expect(home).toHaveText(/^English/);
  await expect(page.getByTestId('home-open-read')).toBeEnabled();
  expect(await page.evaluate(() => (window as unknown as { pickerNames: string[] }).pickerNames)).not.toContainEqual(expect.stringMatching(/Japanese/));

  const packageId = (await createRuntimeBrowserClient(nativeCore).snapshot()).viewPreferences!.learningLanguage;
  await nativeCore.invoke('runtime_execute', { request: JSON.stringify({ type: 'remove_package', pluginId: packageId }) });
  await page.goto('/settings');
  await expect(learning).toHaveText('Choose a language');
  await expect(page.getByText('No longer installed', { exact: true })).toBeVisible();
  await page.goto('/');
  const missing = page.getByTestId('learning-language-missing');
  await expect(missing).toContainText('The language you are learning is no longer installed.');
  await expect(page.getByTestId('home-open-read')).toBeDisabled();
  await missing.getByRole('button', { name: /^Learn Japanese/ }).click();
  await expect(missing).toHaveCount(0);
  await expect(home).toHaveText(/^Japanese/);
  await expect(page.getByTestId('home-open-read')).toBeEnabled();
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
