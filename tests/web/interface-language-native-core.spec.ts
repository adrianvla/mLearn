/// <reference types="node" />
import { coverage, lengthened } from '../../packages/texts/src/languages';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { attachNativeCore, expect, test } from './journeys/fixture';

for (const width of [390, 1280]) test(`the interface changes its language in place, says how far each one is, and keeps it, at ${width}px @settings`, async ({ page, nativeCore, context }) => {
  await page.setViewportSize({ width, height: 844 });
  const client = createRuntimeBrowserClient(nativeCore);
  const chosen = async () => (await client.snapshot()).viewPreferences?.interfaceLanguage;
  await page.goto('/settings');
  const field = page.getByRole('combobox', { name: /App Language|App-Sprache/ });
  // Unset: the language of this system, which is English here and complete.
  await expect(field).toHaveText('English (system)');
  const html = page.locator('html');
  await expect(html).toHaveAttribute('lang', 'en');
  await field.click();
  const options = page.getByRole('option');
  await expect(options).toHaveText(['English (system)', 'English', /^Deutsch( · \d+%)?$/, /^français( · \d+%)?$/, /^日本語( · \d+%)?$/, /^русский( · \d+%)?$/]);
  // The names are drawn in the writing of their language.
  await expect(options.nth(4).locator('[lang="ja"]')).toHaveText('日本語');
  await options.nth(2).click();
  await expect.poll(chosen).toBe('de');
  await expect(field).toHaveText(/^Deutsch/);
  // The page is German now, and what has no German text says that it is English.
  await expect(html).toHaveAttribute('lang', 'de');
  await expect(page.getByText('Sprache der Benutzeroberfläche auswählen', { exact: true })).toBeVisible();
  await expect(page.getByText('Appearance', { exact: true }).last()).toHaveAttribute('lang', 'en');

  // The long language is for who writes the texts, and it shows that nothing was loaded again.
  await page.evaluate(() => { document.documentElement.dataset.probe = 'same page'; });
  await page.getByRole('switch', { name: 'Entwicklermodus', exact: true }).click();
  if (width < 700) { await page.getByRole('combobox', { name: 'Settings section' }).click(); await page.getByRole('option', { name: 'Developer', exact: true }).click(); }
  else await page.getByRole('button', { name: 'Developer', exact: true }).click();
  await expect(page.getByTestId('interface-texts')).toContainText(/Deutsch\s*[\d,]+ of [\d,]+ missing/);
  await page.getByRole('switch', { name: 'Long test language', exact: true }).click();
  const long = page.getByRole('switch', { name: lengthened('Long test language'), exact: true });
  await expect(long).toBeChecked();
  expect(await page.evaluate(() => document.documentElement.dataset.probe)).toBe('same page');
  await expect.poll(chosen).toBe('xx-long');

  // After a restart, and in another window.
  await page.reload();
  await expect(long).toBeChecked();
  const other = await context.newPage();
  await attachNativeCore(other, nativeCore);
  await other.goto('/settings');
  await expect(other.getByRole('combobox', { name: new RegExp(lengthened('App Language').replace(/[⟦⟧~]/g, '')) })).toBeVisible();

  await long.click();
  await expect(page.getByRole('switch', { name: 'Long test language', exact: true })).not.toBeChecked();
  await expect.poll(chosen).toBeNull();
});

test.describe('on a French system', () => {
  test.use({ locale: 'fr-FR' });
  test('the app stays in English until French has every text, unless the learner chooses it @settings', async ({ page, nativeCore }) => {
    void nativeCore;
    const { has, all } = coverage('fr'), complete = has === all;
    await page.goto('/settings');
    const field = page.getByRole('combobox', { name: complete ? /français/ : /App Language/ });
    await expect(field).toHaveText(complete ? /^français/ : 'English (system)');
    await expect(page.locator('html')).toHaveAttribute('lang', complete ? 'fr' : 'en');
    if (complete) return;
    await field.click();
    await page.getByRole('option', { name: /^français/ }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
  });
});

test('on a phone long words cut no choice: a segment that has no room takes the next row @settings', async ({ page, nativeCore }) => {
  await createRuntimeBrowserClient(nativeCore).chooseInterfaceLanguage('xx-long');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/settings?section=data');
  for (const format of ['mLearn archive', 'Anki deck', 'Anki collection']) {
    const label = page.getByRole('button', { name: lengthened(format), exact: true }).getByText(lengthened(format), { exact: true });
    await expect(label).toBeVisible();
    expect(await label.evaluate(node => node.scrollWidth <= node.clientWidth), format).toBe(true);
  }
});
