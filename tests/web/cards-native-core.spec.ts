import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { expect, installPackage, test } from './journeys/fixture';
import { decksOf, dropper, openAdvanced, pickThrough } from './journeys/anki';

const words = [
  ['river', 'a large natural stream of water'], ['bridge', 'a structure that allows people to cross an obstacle'], ['house', 'a dwelling for one or more families'],
  ['tree', 'a tall perennial woody plant'], ['dog', 'a member of the genus Canis'], ['bird', 'a warm-blooded vertebrate that lays eggs'],
  ['water', 'a clear liquid'], ['school', 'an educational institution'], ['book', 'a written work'], ['winter', 'the coldest season of the year'],
] as const;
const drawing = '<svg viewBox="0 0 9 9"><path d="M0 9L9 0"/></svg>';
const drawn = (at: number) => words.map(([word, meaning], index) => [index === at ? word + drawing : word, meaning] as const);

/** Words of a flashcard app, and states of a machine. Nobody who comes from elsewhere knows them. */
const jargon = /\b(decks?|note types?|fields?|columns?|ready|not sure|check this)\b/i;
async function speaksPlainly(page: Page) {
  const said = await page.evaluate(() => [document.body.innerText,
    ...[...document.querySelectorAll('[aria-label]')].map(node => node.getAttribute('aria-label') ?? '')].join('\n'));
  expect(said).not.toMatch(jargon);
}

for (const width of [390, 1280]) test(`a deck dropped on Home asks one plain question about one real card, at ${width}px @home @settings`, async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-cards-'));
  try {
    const file = await decksOf(work, { Words: drawn(7) });
    await page.setViewportSize({ width, height: 844 });
    await installPackage(page);
    const drop = await dropper(page, nativeCore.url);
    await page.goto('/');
    await expect(page.getByTestId('home-open-cards')).toBeVisible();
    await drop(file);
    await expect(page).toHaveURL(/\/cards\?source=/);
    const question = page.getByTestId('card-question');
    await expect(question).toContainText('Is “school” the word to learn?', { timeout: 60_000 });
    // Exactly the card that raised the doubt, and why.
    await expect(question.getByTestId('card-shown')).toContainText('an educational institution');
    await expect(question).toContainText('This card also has something mLearn can’t read');
    await expect(page.getByRole('button', { name: 'Yes', exact: true })).toBeVisible();
    await expect(page.getByText('10 cards wait for your answers.', { exact: true })).toBeVisible();
    await speaksPlainly(page);
    await page.getByRole('button', { name: 'Yes', exact: true }).click();
    await expect(question).toHaveCount(0);
    await page.getByRole('button', { name: 'Add 10 cards', exact: true }).click();
    await expect(page.getByText(/^10 added/)).toBeVisible({ timeout: 60_000 });
    await speaksPlainly(page);
  } finally { await rm(work, { recursive: true, force: true }); }
});

test('no asks for the next best, leaving out is taken back in Advanced, and a file that is no source says what it is @home', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-cards-'));
  try {
    const source = await decksOf(work, { Words: drawn(7) });
    await installPackage(page);
    await pickThrough(page, nativeCore.url, { source, destination: '' });
    const drop = await dropper(page, nativeCore.url);
    await page.goto('/');
    await page.getByRole('button', { name: 'Bring in cards', exact: true }).click();
    const question = page.getByTestId('card-question');
    await expect(question).toContainText('Is “school” the word to learn?', { timeout: 60_000 });
    await page.getByRole('button', { name: 'No', exact: true }).click();
    await expect(question).toContainText(/Is “(?!school”)[^”]+” the word to learn\?/);
    await page.getByRole('button', { name: 'Leave these cards out', exact: true }).click();
    await expect(question).toHaveCount(0);
    await expect(page.getByText('10 cards are left out. You can bring them back in Advanced.', { exact: true })).toBeVisible();
    await openAdvanced(page);
    await expect(page.getByTestId('imported-set-state')).toHaveText('Left out');
    await page.getByTestId('imported-set').getByRole('button', { name: /^Show / }).click();
    await page.getByRole('button', { name: /^Include / }).click();
    await expect(question).toBeVisible();

    await page.goto('/');
    await drop(path.join(work, 'notes.docx'));
    await expect(page.getByRole('alert')).toContainText('mLearn can’t open this kind of file.');
    await drop(path.join(work, 'film.srt'));
    await expect(page.getByRole('alert')).toContainText('These are subtitles.');
  } finally { await rm(work, { recursive: true, force: true }); }
});
