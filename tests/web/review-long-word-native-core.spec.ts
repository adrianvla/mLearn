/// <reference types="node" />
import type { Locator } from '@playwright/test';
import { builtInThemes } from '@mlearn/theme';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';
import { named } from './words';

const short = 'Haltestelle', long = 'Straßenbahnhaltestelle', longest = 'Straßenbahnhaltestellenverzeichnisse';
const german = { package: 'example.german', name: 'german', label: 'Deutsch', writing: 'de',
  words: [[short, 'stop'], [long, 'tram stop'], [longest, 'lists of tram stops']] };
const japanese = { package: 'example.kanji', name: 'kanji', label: 'Kanji', writing: 'ja', words: [['東京都特別区交通安全対策推進協議会事務局', 'an office']] };

/** How a text stands on its card: its size, its lines, and whether every line is inside. */
const drawn = (text: Locator) => text.evaluate(node => {
  const card = node.closest('[data-testid="review-cue"]')!, box = card.getBoundingClientRect(), padding = parseFloat(getComputedStyle(card).paddingLeft);
  const range = document.createRange();
  range.selectNodeContents(node);
  const lines = [...range.getClientRects()];
  return { size: parseFloat(getComputedStyle(node).fontSize), lines: new Set(lines.map(line => Math.round(line.top))).size,
    inside: lines.every(line => line.left >= box.left + padding - 0.5 && line.right <= box.right - padding + 0.5),
    centre: Math.round(Math.abs((Math.min(...lines.map(line => line.left)) + Math.max(...lines.map(line => line.right)) - box.left - box.right) / 2)) };
});

for (const scale of [1, 2]) test(`a long word stays on the Review card, as the question and as the answer, at ${scale}x text size @review`, async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(20_000);
  await page.setViewportSize({ width: 390, height: 844 });
  const client = createRuntimeBrowserClient(nativeCore);
  for (const language of [german, japanese]) { await nativeCore.offerStandIn(language); await installPackage(page, language.label); }
  if (scale !== 1) await client.saveTheme({ ...builtInThemes[0], textScale: scale }, (await client.snapshot()).revision);
  const cue = page.getByTestId('review-cue');
  const open = async (language: typeof german, word: string, ability: 'understand' | 'write') => {
    const known = await client.lookUp(named(language.package, `${language.name}:word/${word}`));
    const { session } = await client.review(client.prepareReviewStart({ kind: 'target_practice', items: [{ packageId: language.package, targetId: known.item.item,
      packageRevision: known.packageRevision, capabilities: [`${language.package}:${ability}`], source: null }] }));
    await page.goto(`/review?sessionId=${session.id}`);
  };
  const fits = async (language: typeof german, word: string) => {
    await open(language, word, 'understand');
    const asked = cue.getByText(word, { exact: true });
    await expect(asked).toBeVisible();
    const question = await drawn(asked);
    expect(question, `${word} as the question`).toMatchObject({ inside: true, centre: 0 });
    await open(language, word, 'write');
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    const answer = page.getByTestId('review-answer');
    await expect(answer).toHaveText(word);
    expect(await drawn(answer), `${word} as the answer`).toMatchObject({ inside: true, centre: 0 });
    return question;
  };
  // A word that fits keeps its size.
  if (scale === 1) expect(await fits(german, short)).toMatchObject({ size: 40, lines: 1 });
  const smaller = await fits(german, long), smallest = await fits(german, longest);
  // It gets smaller before it breaks, and never smaller than the last step of the scale.
  if (scale === 1) expect(smaller.lines).toBe(1);
  expect(smaller.size).toBeLessThan(40 * scale);
  expect(smallest).toMatchObject({ size: 20 * scale });
  expect(smallest.lines).toBeGreaterThan(1);
  // Japanese breaks between any two letters, so it keeps its size.
  expect(await fits(japanese, japanese.words[0]![0]!)).toMatchObject({ size: 40 * scale });

  await open(german, long, 'understand');
  await expect(cue.getByText(long, { exact: true })).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 844 });
  await expect.poll(async () => (await drawn(cue.getByText(long, { exact: true }))).inside).toBe(true);
});
