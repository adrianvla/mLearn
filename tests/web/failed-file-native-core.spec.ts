/// <reference types="node" />
import { mkdir, writeFile } from 'node:fs/promises';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';
import { dropper, pickThrough } from './journeys/anki';

const english = 'org.mlearn.english';
for (const width of [390, 1280]) test(`a file that does not open is named where the learner looks, and forgotten when she goes on, at ${width}px @home @settings`, async ({ page, nativeCore }, info) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width, height: 560 });
  await installPackage(page);
  await mkdir(info.outputDir, { recursive: true });
  const broken = info.outputPath('Vokabeln.docx'), gone = info.outputPath('Gone.txt'), story = info.outputPath('Moonlight.txt');
  await writeFile(broken, 'no archive');
  await writeFile(story, 'The moon is bright.\n');
  await createRuntimeBrowserClient(nativeCore).openDocument(story, english);
  await pickThrough(page, nativeCore.url, { source: broken, destination: '' });
  const drop = await dropper(page, nativeCore.url);
  await page.goto('/');
  const notice = page.getByRole('alert').filter({ hasText: 'Vokabeln.docx' });
  const choose = page.getByRole('button', { name: /^Choose file/ });
  await choose.scrollIntoViewIfNeeded();
  await choose.click();
  // The press was far below the place where a failure stands.
  await expect(notice).toBeInViewport();
  await expect(notice).toHaveText('“Vokabeln.docx”: mLearn can’t open this kind of file.');
  await expect(notice).toBeFocused();
  await drop(gone);
  await expect(page.getByRole('alert').filter({ hasText: 'Gone.txt' }))
    .toHaveText('“Gone.txt”: This source couldn’t be opened. Its file is missing or was changed. Open the file again.');
  await expect(notice).toHaveCount(0);
  await page.getByRole('button', { name: /Moonlight/ }).first().click();
  await expect(page.getByTestId('reader-document-ready')).toBeVisible();
  await page.goBack();
  await expect(choose).toBeVisible();
  await expect(page.getByRole('alert').filter({ hasText: /Gone|Vokabeln/ })).toHaveCount(0);
});

for (const width of [390, 1280]) test(`a damaged language is called by its name and can be installed again, at ${width}px @settings`, async ({ page, nativeCore }, info) => {
  await page.setViewportSize({ width, height: 844 });
  await installPackage(page);
  // Only the damage is made up: it happens while the app is closed.
  await page.route(`${nativeCore.url}/invoke`, async route => {
    const body = route.request().postDataJSON();
    if (body.command !== 'runtime_execute' || JSON.parse(body.args.request).type !== 'snapshot') return route.fallback();
    const answer = await (await route.fetch()).json();
    const told = JSON.parse(answer.value);
    told.snapshot.installedPackages = told.snapshot.installedPackages.filter((item: { id: string }) => item.id !== english);
    told.snapshot.packageIssues = [{ packageId: english, name: 'English', failure: { kind: 'bug', number: 3 } }];
    await route.fulfill({ json: { value: JSON.stringify(told) } });
  });
  const asked: string[] = [];
  page.on('request', request => { const body = request.method() === 'POST' ? request.postData() ?? '' : ''; if (body.includes('install_package')) asked.push(body); });
  await page.goto('/settings?section=plugins');
  await expect(page.getByText('This language package can’t be used.', { exact: true })).toBeVisible();
  await expect(page.getByText('English', { exact: true }).first()).toBeVisible();
  await page.screenshot({ path: info.outputPath(`damaged-${width}.png`), animations: 'disabled' });
  await page.getByRole('button', { name: 'Install English', exact: true }).click();
  await expect.poll(() => asked.length).toBe(1);
  expect(asked[0]).toContain(english);
});
