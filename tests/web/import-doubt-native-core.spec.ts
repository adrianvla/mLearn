import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { expect, installPackage, test } from './journeys/fixture';
import { decksOf, pickThrough } from './journeys/anki';

const words = [
  ['river', 'a large natural stream of water'], ['bridge', 'a structure that allows people to cross an obstacle'], ['house', 'a dwelling for one or more families'],
  ['tree', 'a tall perennial woody plant'], ['dog', 'a member of the genus Canis'], ['bird', 'a warm-blooded vertebrate that lays eggs'],
  ['water', 'a clear liquid'], ['school', 'an educational institution'], ['book', 'a written work'], ['winter', 'the coldest season of the year'],
] as const;
const drawing = '<svg viewBox="0 0 9 9"><path d="M0 9L9 0"/></svg>';

for (const width of [390, 1280]) test(`a word with a drawing is asked about where it stands, at ${width}px @settings`, async ({ page, nativeCore }) => {
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-doubt-'));
  try {
    const source = await decksOf(work, { Words: words.map(([word, meaning], at) => [at === 7 ? word + drawing : word, meaning] as const) });
    await page.setViewportSize({ width, height: 844 });
    await installPackage(page);
    await pickThrough(page, nativeCore.url, { source, destination: path.join(work, 'unused.zip') });
    await page.goto('/settings?section=data');
    await page.getByRole('button', { name: 'Choose file to import', exact: true }).click();
    const set = page.getByTestId('imported-set').first();
    await expect(set.getByTestId('imported-set-state')).toHaveText('Not sure', { timeout: 60_000 });
    const question = set.getByText('There is more in it than text. Is this right?', { exact: true });
    await expect(question).toHaveCount(1);
    await expect(question).toBeVisible();
    await set.getByRole('button', { name: /is right$/ }).click();
    await expect(set.getByTestId('imported-set-state')).toHaveText('Ready');
    await expect(question).toHaveCount(0);
  } finally { await rm(work, { recursive: true, force: true }); }
});
