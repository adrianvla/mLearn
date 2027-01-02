/// <reference types="node" />
import { writeFile } from 'node:fs/promises';
import { candidatesOf } from '@mlearn/runtime-client';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { closeInspector } from './inspector-knowledge';
import { expect, installPackage, test } from './journeys/fixture';
import { colouringAbility, named } from './words';

const german = { package: 'example.german', name: 'german', label: 'Deutsch', words: [['Bank', 'bench'], ['Bank', 'place that keeps money']] };
const words = [['English', 'org.mlearn.english', 'bat'], ['Japanese', 'org.mlearn.japanese', '甘い'], ['Deutsch', german.package, 'Bank']] as const;

for (const [language, packageId, word] of words) for (const width of [390, 1280])
  test(`Known is said about the meaning that was chosen, for ${language} at ${width}px @inspector @reader @review`, async ({ page, nativeCore }, info) => {
    test.setTimeout(240_000);
    page.setDefaultTimeout(30_000);
    await page.setViewportSize({ width, height: 844 });
    if (packageId === german.package) await nativeCore.offerStandIn(german);
    await installPackage(page, language);
    const client = createRuntimeBrowserClient(nativeCore);
    const file = info.outputPath('word.txt');
    await writeFile(file, `${word}\n`);
    const { source } = await client.openDocument(file, packageId);
    await page.goto(`/reader?id=${source.id}`);
    const inText = page.getByTestId('reader-document-ready').getByRole('button', { name: new RegExp(`^${word}: `) });
    const inspector = page.getByTestId('inspector-panel'), footer = page.getByTestId('inspector-footer');
    const untouched = await inText.getAttribute('aria-label');

    const ability = (await colouringAbility(client, packageId)).id;
    const item = candidatesOf((await client.analyzeDocument(source.id, null)).blocks[0]!.tokens[0])[0]!.item;
    const known = await client.lookUp(named(packageId, item));
    const first = known.item.main[ability]!;
    const at = known.meant.findIndex((links, place) => place > 0 && links[ability] !== undefined && links[ability] !== first);
    const chosen = known.meant[at]![ability]!;
    const state = async (link: string) => (await client.evidence({ link, after: null })).state;

    await inText.click();
    await inspector.getByRole('button', { name: new RegExp(`^Sense ${at + 1}: `) }).click();
    // The state stands under the meaning it is about.
    const told = inspector.getByTestId('inspector-meaning');
    await expect(told).toContainText(known.item.senses![at]!.definitions[0]!.slice(0, 20));
    await footer.getByRole('button', { name: 'Known', exact: true }).click();
    await expect.poll(() => state(chosen)).toBe('known');
    expect(await state(first), 'the first meaning was not meant').toBe('untracked');
    await expect(inspector.getByTestId('knowledge-state')).toHaveText('Known');
    await expect(told, 'not under the first meaning').not.toContainText(known.item.senses![0]!.definitions[0]!.slice(0, 20));
    await page.screenshot({ path: info.outputPath(`11-chosen-${language.toLowerCase()}-${width}.png`) });
    await closeInspector(page);

    // The text keeps the colour of the meaning it was read with, and so does the entry when it is opened anew.
    await expect(inText).toHaveAttribute('aria-label', untouched!);
    await inText.click();
    await expect(footer.getByRole('button', { name: 'Known', exact: true })).toBeVisible();
    await expect(inspector.getByTestId('knowledge-state')).toHaveCount(0);
  });
