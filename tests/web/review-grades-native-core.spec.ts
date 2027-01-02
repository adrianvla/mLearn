/// <reference types="node" />
import { writeFile } from 'node:fs/promises';
import type { Locator } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';
import { named } from './words';
import { candidatesOf } from '@mlearn/runtime-client';

const german = { package: 'example.german', name: 'german', label: 'Deutsch', words: [['Haltestelle', 'stop'], ['Straßenbahnhaltestelle', 'tram stop']],
  sounds: { channel: 'ipa', readings: { Straßenbahnhaltestelle: 'ˈʃtʁaːsn̩baːnhaltəʃtɛlə' } } };
/** What is asked of each word, and the parts of that one question. Where one end gives the other away there is a single part. */
const languages = [['English', 'org.mlearn.english', 'bridge', ['meaning'], ['Meaning']], ['Japanese', 'org.mlearn.japanese', '橋', ['meaning', 'reading'], ['Meaning', 'Reading']],
  ['Deutsch', german.package, 'Straßenbahnhaltestelle', ['understand', 'read'], ['Meaning', 'Reading']], ['Tide', 'example.tide', 'boat', ['understand'], ['Understand']]] as const;
const names = ['Missed', 'Struggled', 'Fluent', 'Easy'];
/** What the grades could be called in German, up to a word that no phone has room for. */
const long = ['Verfehlt', 'Schwerfällig', 'Selbstverständlich', 'Nicht gewusst'];

const boxes = (buttons: Locator) => buttons.evaluateAll(all => all.map(button => {
  const { x, y, width, height } = button.getBoundingClientRect();
  const words = document.createRange();
  words.selectNodeContents(button);
  const inside = [...words.getClientRects()].every(part => part.left >= x - 0.5 && part.right <= x + width + 0.5 && part.top >= y - 0.5 && part.bottom <= y + height + 0.5);
  return { x: Math.round(x), y: Math.round(y), width: Math.round(width), inside };
}));

for (const [language, packageId, word, asked, parts] of languages) for (const width of [390, 1280])
  test(`the grades stand in one row and Adjust opens the same columns below it, for ${language} at ${width}px @review`, async ({ page, nativeCore }, info) => {
    test.setTimeout(180_000);
    page.setDefaultTimeout(30_000);
    await page.setViewportSize({ width, height: 900 });
    if (packageId === german.package) await nativeCore.offerStandIn(german);
    if (packageId === 'example.tide') await nativeCore.offerTide();
    await installPackage(page, language);
    const client = createRuntimeBrowserClient(nativeCore);
    const file = info.outputPath('word.txt');
    await writeFile(file, `${word}\n`);
    // Tide has nothing to read; the other packages say which item the word is.
    const met = packageId === 'example.tide' ? named(packageId, 'tide:sign/boat')
      : (await client.analyzeDocument((await client.openDocument(file, packageId)).source.id, null)).blocks.flatMap(block => block.tokens).flatMap(token => candidatesOf(token))
        .map(({ item }) => named(packageId, item))[0]!;
    const known = await client.lookUp(met);
    const { session } = await client.review(client.prepareReviewStart({ kind: 'item_practice', items: [{ packageId, itemId: known.item.item,
      packageRevision: known.packageRevision, abilities: asked.map(ability => `${packageId}:${ability}`), source: null }] }));
    await page.goto(`/review?sessionId=${session.id}`);
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    const rating = page.getByTestId('review-rating'), grades = rating.getByRole('button', { name: /^(All )?(Missed|Struggled|Fluent|Easy)$/ });
    await expect(grades).toHaveCount(4);
    await expect(grades).toHaveText(names.map(name => new RegExp(`${name}$`)));
    const top = await boxes(grades);
    expect(new Set(top.map(box => box.y)).size, 'one row').toBe(1);
    expect(Math.max(...top.map(box => box.width)) - Math.min(...top.map(box => box.width)), 'equal columns').toBeLessThanOrEqual(1);
    expect(top.every(box => box.inside), JSON.stringify(top)).toBe(true);
    // Where a system lacks the font of the design, the grades are drawn in its substitute, like every other button.
    expect(await grades.first().evaluate(node => getComputedStyle(document.createTreeWalker(node, NodeFilter.SHOW_TEXT).nextNode()!.parentElement!).fontFamily)).toContain('Arial');
    const targets = session.encounter?.parts ?? [];
    expect(targets.map(target => target.label)).toEqual(parts);
    const adjust = rating.getByRole('button', { name: 'Adjust', exact: true });
    // A single part has nothing to adjust. However many there are, only Adjust opens their rows.
    await expect(rating.getByRole('button', { name: /: (Missed|Struggled|Fluent|Easy|Skip)$/ })).toHaveCount(0);
    if (parts.length === 1) await expect(adjust).toHaveCount(0); else await adjust.click();
    const rows = parts.length === 1 ? [] : targets.map(target => rating.getByRole('button', { name: new RegExp(`^${target.label}: (${names.join('|')})$`) }));
    for (const row of rows) {
      const found = await boxes(row);
      expect(found.map(box => box.x)).toEqual(top.map(box => box.x));
      expect(Math.min(...found.map(box => box.y)), 'below the row').toBeGreaterThan(top[0]!.y);
    }
    expect((await boxes(grades)).map(box => box.x), 'Adjust moves no column').toEqual(top.map(box => box.x));
    // Longer words stay inside their columns.
    for (const row of [grades, ...rows]) {
      const buttons = await row.elementHandles();
      for (const [index, button] of buttons.entries()) await button.evaluate((node, text) => {
        const label = document.createTreeWalker(node, NodeFilter.SHOW_TEXT).nextNode();
        if (label) label.textContent = text;
      }, long[index]!);
      const after = await Promise.all(buttons.map(button => button.evaluate(node => {
        const { x, y, width, height } = (node as Element).getBoundingClientRect();
        const words = document.createRange();
        words.selectNodeContents(node);
        return { x: Math.round(x), y: Math.round(y), inside: [...words.getClientRects()].every(part => part.left >= x - 0.5 && part.right <= x + width + 0.5
          && part.top >= y - 0.5 && part.bottom <= y + height + 0.5) };
      })));
      expect(after.map(box => box.x)).toEqual(top.map(box => box.x));
      expect(new Set(after.map(box => box.y)).size, 'still one row').toBe(1);
      expect(after.every(box => box.inside), JSON.stringify(after)).toBe(true);
    }
  });
