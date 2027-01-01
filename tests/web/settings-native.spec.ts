/// <reference types="node" />
import { expect } from '@playwright/test';
import { test } from './messenger-native-fixture';
import { initialTheme } from '../../packages/theme/src/theme';

test('native SDK installation enables execution and retains accepted theme after restart @settings', async ({ page, nativeCore }) => {
  await page.goto('/settings');
  await page.getByRole('switch', { name: 'Developer Mode', exact: true }).click();
  await page.getByRole('button', { name: 'Developer', exact: true }).click();
  const run = page.getByRole('button', { name: 'Run hello', exact: true });
  await expect(run).toBeDisabled();
  await page.getByRole('button', { name: 'Install SDK example', exact: true }).click();
  await expect(run).toBeEnabled();
  await run.click();
  await expect(page.getByTestId('runtime-message')).toHaveText('Hello, world!');

  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('combobox', { name: 'Select theme: Quartz', exact: true }).click();
  await page.getByRole('option', { name: 'Dark Quartz', exact: true }).click();
  await expect(page.getByRole('combobox', { name: 'Select theme: Dark Quartz', exact: true })).toBeEnabled();
  await nativeCore.crashRestart();
  await page.reload();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await expect(page.getByRole('combobox', { name: 'Select theme: Dark Quartz', exact: true })).toBeEnabled();
  await expect(page.getByRole('switch', { name: 'Developer Mode', exact: true })).toBeChecked();
  await page.getByRole('button', { name: 'Developer', exact: true }).click();
  await expect(run).toBeEnabled();
  await run.click();
  await expect(page.getByTestId('runtime-message')).toHaveText('Hello, world!');
  expect(nativeCore.metadata().providerRequests).toBe(0);
});

test('the chosen section is in the URL, so a reload reopens it @settings', async ({ page }) => {
  await page.goto('/settings');
  await page.getByRole('button', { name: 'Devices', exact: true }).click();
  await expect(page).toHaveURL(/\/settings\?section=devices$/);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Devices', exact: true })).toBeVisible();
});

// Critic r3 Settings: a search without a match was a dead end.
for (const width of [1280, 390]) test(`a settings search without a match is cleared beside its message at ${width} @settings`, async ({ page }) => {
  await page.setViewportSize({ width, height: 844 });
  await page.goto('/settings');
  const search = page.getByRole('textbox', { name: 'Search settings', exact: true });
  await search.fill('harbour');
  await expect(page.getByText('No matching settings.', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Clear search', exact: true }).click();
  await expect(search).toHaveValue('');
  await expect(page.getByText('No matching settings.', { exact: true })).toHaveCount(0);
});

test('settings that fail to load say so with Retry instead of a silent preview @settings', async ({ page, nativeCore }) => {
  let down = true;
  await page.route(`${nativeCore.url}/invoke`, async route => {
    const payload = route.request().postDataJSON();
    const request = typeof payload?.args?.request === 'string' ? JSON.parse(payload.args.request) : null;
    if (down && request?.type === 'snapshot') await route.abort('connectionrefused');
    else await route.continue();
  });
  await page.goto('/settings');
  const notice = page.getByTestId('settings-load-failure');
  await expect(notice.getByRole('alert')).toHaveText('Settings couldn’t be loaded. Changes aren’t saved until they load.');
  await expect(page.getByText('Preview only. Changes are not saved.', { exact: true })).toHaveCount(0);
  down = false;
  await notice.getByRole('button', { name: 'Retry loading settings', exact: true }).click();
  await expect(notice).toHaveCount(0);
  await expect(page.getByText('Select the visual theme for the application', { exact: true })).toBeVisible();
});

test('languages say why the list is empty while settings fail to load, and fill in after Retry @settings', async ({ page, nativeCore }) => {
  let down = true;
  await page.route(`${nativeCore.url}/invoke`, async route => {
    const payload = route.request().postDataJSON();
    const request = typeof payload?.args?.request === 'string' ? JSON.parse(payload.args.request) : null;
    if (down && request?.type === 'snapshot') await route.abort('connectionrefused');
    else await route.continue();
  });
  await page.goto('/settings?section=languages');
  const notice = page.getByTestId('settings-load-failure');
  await expect(notice.getByRole('alert')).toBeVisible();
  await expect(page.getByTestId('language-packages-pending')).toHaveText('Language packages appear once settings load.');
  down = false;
  await notice.getByRole('button', { name: 'Retry loading settings', exact: true }).click();
  await expect(page.getByTestId('language-packages-pending')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Check for packages', exact: true })).toBeVisible();
});

for (const id of ['qa.saved-palette', initialTheme.id]) {
  test(`a custom theme remains selected after restart and can reset to its preset (${id}) @settings`, async ({ page, nativeCore }, info) => {
    const custom = {
      ...initialTheme, id, name: id === initialTheme.id ? initialTheme.name : 'Saved palette',
      colors: { ...initialTheme.colors, background: '#223344' },
    };
    await page.goto('/settings');
    await page.getByRole('switch', { name: 'Developer Mode', exact: true }).click();
    await page.getByRole('button', { name: 'Developer', exact: true }).click();
    await page.getByRole('button', { name: 'Edit theme JSON', exact: true }).click();
    const dialog = page.getByRole('dialog', { name: 'Custom theme', exact: true });
    await dialog.getByRole('textbox', { name: 'Theme JSON', exact: true }).fill(JSON.stringify(custom));
    await dialog.getByRole('button', { name: 'Save custom theme', exact: true }).click();
    await expect(dialog).toBeHidden();
    await nativeCore.crashRestart();
    await page.setViewportSize({ width: 390, height: 844 });
    await page.reload();
    // The reload reopens Developer, the section in the URL; the theme choice is under General,
    // chosen at this width with the section selector.
    await page.getByRole('combobox', { name: /^Settings section/ }).click();
    await page.getByRole('option', { name: 'General', exact: true }).click();

    const selector = page.getByRole('combobox', { name: /^Select theme:/ });
    await expect(selector).toBeInViewport();
    await expect(selector).toContainText(custom.name);
    await selector.click();
    await expect(page.getByRole('option', { name: `${custom.name} (custom)`, exact: true }))
      .toHaveAttribute('aria-selected', 'true');
    await page.screenshot({ path: info.outputPath('saved-custom-theme.png') });
    await page.getByRole('option', { name: initialTheme.name, exact: true }).click();
    await expect(selector).toHaveText(initialTheme.name);
    const snapshot = JSON.parse(await nativeCore.invoke('runtime_execute', {
      request: JSON.stringify({ type: 'snapshot' }),
    }));
    expect(snapshot.snapshot.theme).toEqual(initialTheme);
  });
}

test('package errors recover, cancelled downloads retry and installed data survives restart @settings', async ({ page, nativeCore }, info) => {
  test.setTimeout(60_000);
  await page.goto('/settings?section=languages');
  nativeCore.catalogMode('fail');
  const rejected = page.waitForResponse(response => {
    if (response.url() !== `${nativeCore.url}/invoke` || response.request().method() !== 'POST') return false;
    const payload = response.request().postDataJSON();
    return typeof payload.args?.request === 'string'
      && JSON.parse(payload.args.request).type === 'available_packages';
  });
  await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
  const failure = JSON.parse((await (await rejected).json()).value);
  expect(failure.type).toBe('error');
  // Nobody can act on it, so the alert stays plain and Details names its number in the log.
  expect(failure.failure).toMatchObject({ kind: 'bug' });
  const number = `Failure ${failure.failure.number}.`;
  const alert = page.getByRole('alert').first();
  await expect(alert).toBeVisible();
  await expect(alert).not.toContainText(number);
  await page.getByRole('button', { name: 'Details', exact: true }).first().click();
  await expect(page.getByText(number, { exact: false }).first()).toBeVisible();
  await page.screenshot({ path: info.outputPath('package-catalog-error.png') });

  nativeCore.catalogMode('complete');
  // Retry replaces the trigger while the failure shows, so recovery is one action.
  await expect(page.getByRole('button', { name: 'Check for packages', exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Retry checking for packages', exact: true }).click();
  const install = page.getByRole('button', { name: /^Install .*English/ });
  await expect(install).toBeEnabled();
  nativeCore.catalogMode('hold');
  const started = nativeCore.nextCatalogStart();
  await install.click();
  await started;
  const cancel = page.getByRole('button', { name: 'Cancel installation', exact: true });
  await expect(cancel).toBeVisible();
  await page.screenshot({ path: info.outputPath('package-download-pending.png') });
  const closed = nativeCore.nextCatalogClose();
  await cancel.click();
  await closed;
  await expect(page.getByText('Cancelled', { exact: true })).toBeVisible();
  expect(nativeCore.metadata().activeCatalog).toBe(false);

  await page.screenshot({ path: info.outputPath('package-download-cancelled.png') });
  nativeCore.catalogMode('complete');
  await page.getByRole('button', { name: 'Retry installation', exact: true }).click();
  await expect(page.getByText('Installed', { exact: true }).first()).toBeVisible();
  await expect(page.getByLabel(/^English.* installed$/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Check for packages', exact: true })).toBeEnabled();
  await page.screenshot({ path: info.outputPath('package-retry-installed.png') });
  await nativeCore.crashRestart();
  await page.goto('/settings?section=languages');
  await expect(page.getByText('English', { exact: true })).toBeVisible();
  await expect(page.getByText('Installed', { exact: true })).toBeVisible();
  expect(nativeCore.metadata().activeCatalog).toBe(false);
});
