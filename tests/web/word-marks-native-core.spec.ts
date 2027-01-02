/// <reference types="node" />
import { writeFile } from 'node:fs/promises';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';

for (const width of [390, 1280])
  test(`what is drawn around words is chosen for each place and stays, at ${width}px @reader @settings`, async ({ page, nativeCore }, info) => {
    test.setTimeout(240_000);
    page.setDefaultTimeout(30_000);
    await page.setViewportSize({ width, height: 844 });
    const packageId = 'org.mlearn.japanese';
    await installPackage(page, 'Japanese');
    const file = info.outputPath('text.txt');
    await writeFile(file, '学校で日本語を勉強します。\n');
    const { source } = await createRuntimeBrowserClient(nativeCore).openDocument(file, packageId);
    const text = page.getByTestId('reader-document-ready');
    const stars = text.locator('[data-level-stars]'), readings = text.locator('ruby rt');
    const read = async () => { await page.goto(`/reader?id=${source.id}`); await expect(text.getByRole('button').first()).toBeVisible(); };

    // A text is quiet until somebody wants more.
    await read();
    await expect(readings.first()).toBeVisible();
    await expect(stars).toHaveCount(0);

    await page.goto('/settings?section=reader');
    const level = page.getByRole('switch', { name: 'Show level marks: Reader', exact: true });
    const inWatch = page.getByRole('switch', { name: 'Show level marks: Watch', exact: true });
    await expect(level).not.toBeChecked();
    // In a list the reading belongs to the name of the word.
    await expect(page.getByRole('switch', { name: /^Show level marks: / })).toHaveCount(4);
    await expect(page.getByRole('switch', { name: /^Show readings: / })).toHaveCount(3);
    await expect(inWatch).toBeChecked();
    await level.click();
    await expect(level).toBeChecked();
    await page.getByRole('switch', { name: 'Show readings: Reader', exact: true }).click();
    await page.screenshot({ path: info.outputPath(`10-marks-settings-${width}.png`), fullPage: true });
    await nativeCore.crashRestart();

    await read();
    await expect(stars.first()).toBeVisible();
    await expect(readings).toHaveCount(0);
    await page.screenshot({ path: info.outputPath(`10-marks-reader-${width}.png`) });
    const marks = (await createRuntimeBrowserClient(nativeCore).snapshot()).viewPreferences!.marks;
    expect(marks.find(one => one.environment === 'watch')).toMatchObject({ level: true, reading: true });
  });
