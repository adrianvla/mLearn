import { mkdtemp, rm, writeFile } from 'node:fs/promises';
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

for (const width of [390, 1280]) test(`a proven column is changed in Settings later, without the file, at ${width}px @settings`, async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-cards-'));
  try {
    const file = await decksOf(work, { Words: words });
    await page.setViewportSize({ width, height: 844 });
    await installPackage(page);
    const drop = await dropper(page, nativeCore.url);
    await page.goto('/');
    await drop(file);
    await page.getByRole('button', { name: 'Add 10 cards', exact: true }).click({ timeout: 60_000 });
    await expect(page.getByText(/^10 added/)).toBeVisible({ timeout: 60_000 });
    await rm(work, { recursive: true, force: true });

    await page.goto('/settings?section=data');
    const kept = page.getByTestId('kept-cards');
    await expect(kept).toContainText('10 cards are here', { timeout: 60_000 });
    await expect(kept.getByTestId('imported-set')).toHaveCount(0);
    await kept.getByRole('button', { name: 'Advanced', exact: true }).click();
    const set = kept.getByTestId('imported-set');
    await set.getByRole('button', { name: /^Show / }).click();
    const meaning = set.getByRole('combobox', { name: /^Meaning is/ });
    await expect(meaning).toHaveText('Meaning');
    await meaning.click();
    await page.getByRole('option', { name: 'Not used', exact: true }).click();
    await expect(meaning).toHaveText('Not used');
    await page.reload();
    await kept.getByRole('button', { name: 'Advanced', exact: true }).click({ timeout: 60_000 });
    await set.getByRole('button', { name: /^Show / }).click();
    await expect(meaning).toHaveText('Not used');
  } finally { await rm(work, { recursive: true, force: true }); }
});

for (const [language, rows] of Object.entries({
  Japanese: [['食べる', 'to eat'], ['飲む', 'to drink'], ['学校', 'school'], ['先生', 'teacher'], ['水', 'water'], ['本', 'book'], ['友達', 'friend'], ['今日', 'today']],
  German: [['Haus', 'house'], ['Baum', 'tree'], ['Schule', 'school'], ['Wasser', 'water'], ['Buch', 'book'], ['Hund', 'dog'], ['Vogel', 'bird'], ['Brücke', 'bridge']],
})) test(`a question names the language of the word and not of its meaning, in ${language} @settings`, async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-cards-'));
  try {
    const file = await decksOf(work, { Words: rows.map(([word, meaning], at) => [word!, at ? meaning! : `<span style="color:red">${meaning}</span>`] as const) });
    if (language === 'German') await nativeCore.offerStandIn({ package: 'example.german', name: 'german', label: 'German', writing: 'de', words: rows });
    await installPackage(page, new RegExp(language));
    const drop = await dropper(page, nativeCore.url);
    await page.goto('/');
    await drop(file);
    const question = page.getByTestId('card-question');
    const [word, meaning] = rows[0]!;
    await expect(question).toBeVisible({ timeout: 60_000 });
    for (let asked = 0; asked < 3 && !(await question.innerText()).includes('the meaning of'); asked++) {
      const before = await question.innerText();
      await page.getByRole('button', { name: 'Yes', exact: true }).click();
      await expect.poll(() => question.innerText()).not.toBe(before);
    }
    await expect(question).toContainText(`Is “${meaning}” the meaning of “${word}”?`);
    const tags = await question.evaluate((node, [word, meaning]) => {
      const sentence = [...node.querySelectorAll('*')].filter(one => one.textContent?.includes('the meaning of')).at(-1)!;
      const walk = document.createTreeWalker(sentence, NodeFilter.SHOW_TEXT), found: Record<string, string | null> = {};
      for (let text = walk.nextNode(); text; text = walk.nextNode()) for (const sought of [word!, meaning!])
        if (text.textContent?.includes(sought)) found[sought] = text.parentElement!.closest('[lang]')?.getAttribute('lang') ?? null;
      return found;
    }, [word, meaning] as const);
    expect(tags[word!]).toMatch(language === 'Japanese' ? /^ja/ : /^de/);
    expect(tags[meaning!]).not.toBe(tags[word!]);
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
    await page.getByRole('button', { name: 'Choose file: Bring in cards', exact: true }).click();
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
    for (const name of ['notes.docx', 'film.srt']) await writeFile(path.join(work, name), 'no cards');
    await drop(path.join(work, 'notes.docx'));
    await expect(page.getByRole('alert')).toContainText('mLearn can’t open this kind of file.');
    await drop(path.join(work, 'film.srt'));
    await expect(page.getByRole('alert')).toContainText('These are subtitles.');
  } finally { await rm(work, { recursive: true, force: true }); }
});
