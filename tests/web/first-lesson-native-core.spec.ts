/// <reference types="node" />
import { writeFile } from 'node:fs/promises';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { closeInspector } from './inspector-knowledge';
import { expect, installPackage, test } from './journeys/fixture';

const german = { package: 'example.german', name: 'german', label: 'Deutsch',
  words: [['Haltestelle', 'stop'], ['Fenster', 'window'], ['Löffel', 'spoon']] };
const lessons = [['English', 'org.mlearn.english', ['harbour', 'gentle', 'spoon']], ['Japanese', 'org.mlearn.japanese', ['橋', '約束', '駅']],
  ['Deutsch', german.package, ['Haltestelle', 'Fenster', 'Löffel']]] as const;

for (const [language, packageId, words] of lessons) for (const width of [390, 1280])
  test(`words that were just looked up and saved are reviewed at once, for ${language} at ${width}px @review @inspector`, async ({ page, nativeCore }, info) => {
    test.setTimeout(240_000);
    page.setDefaultTimeout(30_000);
    await page.setViewportSize({ width, height: 844 });
    if (packageId === german.package) await nativeCore.offerStandIn(german);
    await installPackage(page, language);
    const client = createRuntimeBrowserClient(nativeCore);
    const file = info.outputPath('lesson.txt');
    await writeFile(file, `${words.join('\n\n')}\n`);
    const { source } = await client.openDocument(file, packageId);
    await page.goto(`/reader?id=${source.id}`);
    const book = page.getByTestId('reader-document-ready'), footer = page.getByTestId('inspector-footer');
    for (const word of words) {
      await book.getByRole('button', { name: new RegExp(`^${word}: `) }).click();
      await footer.getByRole('button', { name: /^Save / }).click();
      await expect(footer.getByRole('button', { name: 'mLearn', exact: true })).toBeVisible();
      await closeInspector(page);
    }

    await page.goto('/review');
    await page.getByRole('button', { name: 'Start Review', exact: true }).click();
    const asked: string[] = [], links = new Set<string>();
    for (let turn = 0; turn < 4; turn++) {
      await expect(page.getByTestId('review-cue')).toBeVisible();
      const session = (await client.reviewSessions()).find(one => one.state === 'active');
      const encounter = session?.encounter;
      if (!session || !encounter || !('materialId' in encounter)) throw new Error(`Nothing is asked after ${asked.join(', ')}`);
      asked.push(encounter.materialId);
      for (const part of encounter.parts) links.add(part.link);
      await page.screenshot({ path: info.outputPath(`9-lesson-${language.toLowerCase()}-${width}-${turn}.png`) });
      if (turn === 3) await expect(page.getByTestId('review-scaffolds')).toContainText(/you saw the answer a moment ago/i);
      await page.getByRole('button', { name: 'Reveal', exact: true }).click();
      await page.getByRole('button', { name: turn ? /^(All )?Fluent$/ : /^(All )?Missed$/ }).first().click();
      await expect.poll(async () => {
        const now = await client.reviewSession(session.id);
        return now.state === 'complete' || now.encounter !== null && now.encounter.id !== encounter.id;
      }).toBe(true);
    }
    expect(new Set(asked.slice(0, 3)).size, 'each word before any comes again').toBe(3);
    expect(asked[3], 'the missed one comes back after the others').toBe(asked[0]);
    // Answered well, it does not come a third time.
    await expect(page.getByText('There is nothing more to review right now.', { exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath(`9-lesson-${language.toLowerCase()}-${width}-end.png`) });
    for (const link of links) expect(['known', 'inferred_known'], link).not.toContain((await client.evidence({ link, after: null })).state);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
  });
