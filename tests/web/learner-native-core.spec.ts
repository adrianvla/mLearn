/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { attachNativeCore, expect, installPackage, test } from './journeys/fixture';
import { english, learnForMonths, missUntilAsked, saveCard } from './learner-history';
import { mainLink, named } from './words';
import { fromList } from './inspector-knowledge';

/** What the learner said a missed part was, as the history keeps it. */
function mixed(profile: string): { readonly with: readonly string[]; readonly text: string | null }[] {
  const db = new DatabaseSync(path.join(profile, 'profile.sqlite3'), { readOnly: true });
  try {
    return db.prepare("SELECT body FROM event WHERE json_extract(body,'$.k')='say/1' ORDER BY n").all()
      .map(row => JSON.stringify(JSON.parse(String(row.body)).said ?? JSON.parse(String(row.body))))
      .filter(said => said.includes('mixed'))
      .map(said => ({ with: said.match(/en:[^"]+/g) ?? [], text: /"text":"([^"]+)"/.exec(said)?.[1] ?? null }));
  } finally { db.close(); }
}

test('a second miss asks what it was taken for, by key, in words, or not at all @review', async ({ page, nativeCore }) => {
  test.setTimeout(240_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  await saveCard(client, 'promise');
  const question = page.getByTestId('review-mix-up');
  const over = page.getByRole('button', { name: 'Done', exact: true }).or(page.getByRole('button', { name: 'Reveal', exact: true }));

  let session = await missUntilAsked(client, nativeCore);
  nativeCore.setWritingFont({ state: 'missing' });
  await page.goto(`/review?sessionId=${session.id}`);
  await expect(question.getByText('What did you think it was?', { exact: true })).toBeVisible();
  // Letters that look alike are compared here, so it matters most that their shapes may be wrong.
  await expect(page.getByTestId('writing-notice')).toBeVisible();
  await expect(page.getByTestId('review-cue').getByText('promise', { exact: true })).toBeVisible();
  // The right answer stays beside the word while the learner compares, and nothing has to be scrolled to.
  await expect(page.getByTestId('review-cue').getByTestId('review-answer')).toHaveText(session.mixUp!.answer!);
  nativeCore.setWritingFont({ state: 'by_language' });
  let fails = true;
  await page.route(`${nativeCore.url}/invoke`, async route => {
    const text = route.request().postDataJSON()?.args?.request;
    if (fails && typeof text === 'string' && ['mix_up', 'next'].includes(JSON.parse(text).command?.kind))
      await route.fulfill({ json: { value: JSON.stringify({ type: 'error', failure: { kind: 'bug', number: 7 } }) } });
    else await route.fallback();
  });
  const skip = question.getByRole('button', { name: 'Skip', exact: true });
  for (const viewport of [{ width: 1280, height: 800 }, { width: 390, height: 844 }]) {
    await page.setViewportSize(viewport);
    await page.reload();
    await expect(skip).toBeInViewport({ ratio: 1 });
    await skip.click();
    const retry = page.getByRole('button', { name: /^Retry/ });
    await expect(retry).toBeInViewport({ ratio: 1 });
    const box = (await retry.boundingBox())!;
    expect(viewport.height - box.y - box.height, 'the margin below Retry').toBeGreaterThanOrEqual(16);
  }
  fails = false;
  await page.setViewportSize({ width: 1080, height: 900 });
  await page.reload();
  await expect(question).toBeVisible();
  // A word of the same meaning, such as "assure", cannot be what it was mixed up with.
  await expect(question.getByRole('button', { name: /^(?!Skip)/ })).toHaveText([/^premise/]);
  await page.keyboard.press('1');
  await expect(over).toBeVisible();
  await expect(question).toHaveCount(0);
  expect(mixed(nativeCore.profile).map(said => said.with.some(link => link.includes('/premise/')))).toEqual([true]);

  session = await missUntilAsked(client, nativeCore);
  await page.goto(`/review?sessionId=${session.id}`);
  await question.getByRole('textbox', { name: 'Something else', exact: true }).fill('proposal');
  await page.keyboard.press('Enter');
  // It is a word, so it counts as that one until the learner says otherwise.
  await expect(question).toContainText('Taken as “proposal”.');
  await page.keyboard.press('Enter');
  await expect(over).toBeVisible();
  expect(mixed(nativeCore.profile).slice(-2)).toEqual([{ with: [expect.any(String)], text: 'proposal' }, { with: expect.arrayContaining([expect.stringContaining('/proposal/')]), text: null }]);

  session = await missUntilAsked(client, nativeCore);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`/review?sessionId=${session.id}`);
  // On a phone nothing but a button can send what was typed.
  const other = question.getByRole('textbox', { name: 'Something else', exact: true });
  await other.fill('proposal');
  expect((await question.getByRole('button', { name: 'Save', exact: true }).boundingBox())?.height).toBeGreaterThanOrEqual(44);
  await other.fill('');
  await question.getByRole('button', { name: 'Skip', exact: true }).click();
  await expect(over).toBeVisible();
  expect(mixed(nativeCore.profile)).toHaveLength(3);
});

test('Review says whether the learner ended it or nothing helps, and asks what was just looked up @review', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  await saveCard(client, 'harbour');
  await page.goto('/review');
  await page.getByRole('button', { name: 'Start Review', exact: true }).click();
  await expect(page.getByTestId('review-cue')).toBeVisible();
  await page.getByRole('button', { name: 'End Review', exact: true }).click();
  await expect(page.getByText('You ended Review.', { exact: true })).toBeVisible();

  await client.meet(client.prepareMeeting({ packageId: english, environment: 'reader', source: { id: 'page', revision: '1' }, began: Date.now() - 1000,
    shownMs: 900, played: null, acts: [{ open: { ms: 100, entry: 0 } }],
    things: [{ place: [0, 7], candidates: [{ item: 'wordnet:harbour', seen: [], link: null }], scaffolds: [] }] }, randomUUID()));
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  await page.getByRole('button', { name: 'Start Review', exact: true }).click();
  // It was just looked up and is asked all the same. Missed and alone, it is not asked twice in a row.
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await page.getByRole('button', { name: /^(All )?Missed$/ }).first().click();
  await expect(page.getByText('There is nothing more to review right now.', { exact: true })).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  // A Review that is over is listed as such, never as one that goes on.
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  await expect(page.getByRole('button', { name: /^Open session: Review, Finished, / })).toBeVisible();
});

for (const width of [390, 1280])
  test(`a missed word comes back in the same Review, also after a restart, and Review ends at ${width}px @review`, async ({ page, nativeCore }, info) => {
    test.setTimeout(180_000);
    const client = createRuntimeBrowserClient(nativeCore);
    await page.setViewportSize({ width, height: 844 });
    await installPackage(page);
    const words = ['harbour', 'bridge', 'promise'];
    for (const word of words) await saveCard(client, word);
    await page.goto('/review');
    await page.getByRole('button', { name: 'Start Review', exact: true }).click();
    const reveal = page.getByRole('button', { name: 'Reveal', exact: true }), done = page.getByRole('button', { name: 'Done', exact: true });
    const cue = page.getByTestId('review-cue'), asked: string[] = [];
    let isRestarted = false;
    for (;;) {
      await expect(reveal.or(done)).toBeVisible();
      if (await done.isVisible()) break;
      const word = (await cue.innerText()).split('\n').map(line => line.trim()).find(line => words.includes(line))!;
      const isBack = asked.includes(word);
      if (isBack && !isRestarted) {
        isRestarted = true;
        await page.screenshot({ path: info.outputPath('back.png') });
        await nativeCore.crashRestart();
        await page.reload();
        await expect(cue.getByText(word, { exact: true })).toBeVisible();
      }
      asked.push(word);
      expect(asked.length, asked.join(' ')).toBeLessThan(12);
      await reveal.click();
      await page.getByTestId('review-rating').getByRole('button', { name: new RegExp(`^${isBack ? 'Fluent' : 'Missed'}$`) }).click();
      await expect(page.getByTestId('review-rating')).toHaveCount(0);
    }
    await page.screenshot({ path: info.outputPath('end.png') });
    expect(new Set(asked).size, 'every word has its turn').toBe(words.length);
    expect(isRestarted, 'a missed word came back').toBe(true);
    await expect(page.getByText('There is nothing more to review right now.', { exact: true })).toBeVisible();
  });

/** German words, long ones too, in the package that takes any words. */
const german = { package: 'example.german', name: 'german', label: 'Deutsch', words: [['Haltestelle', 'stop'], ['Straßenbahnhaltestelle', 'tram stop']] };
/** Tide has nothing to read, so its sign comes from the list of Knowledge. */
const learned = [['English', english, 'anywhere'], ['Japanese', 'org.mlearn.japanese', '橋'],
  ['Deutsch', german.package, 'Straßenbahnhaltestelle'], ['Tide', 'example.tide', 'boat']] as const;
for (const [language, packageId, word] of learned) for (const width of [390, 1280])
  test(`the state of a word says in one line why, to the pointer, a tap and the keyboard, for ${language} at ${width}px @inspector @knowledge`, async ({ page, nativeCore, browser }, info) => {
    test.setTimeout(180_000);
    page.setDefaultTimeout(30_000);
    if (packageId === german.package) await nativeCore.offerStandIn(german);
    if (packageId === 'example.tide') await nativeCore.offerTide();
    await installPackage(page, language);
    const client = createRuntimeBrowserClient(nativeCore);
    const file = info.outputPath('word.txt');
    await writeFile(file, `${word}\n`);
    const signs = packageId === 'example.tide';
    if (signs) expect((await client.prepareItemList(client.prepareCollection(packageId))).phase).toBe('succeeded');
    const address = signs ? `/knowledge?packageId=${packageId}` : `/reader?id=${(await client.openDocument(file, packageId)).source.id}`;
    const touch = await browser.newContext({ hasTouch: true, viewport: { width, height: 844 }, baseURL: 'http://127.0.0.1:4173' });
    try {
      const finger = await touch.newPage();
      await attachNativeCore(finger, nativeCore);
      for (const [screen, how] of [[page, 'pointer'], [finger, 'tap']] as const) {
        await screen.setViewportSize({ width, height: 844 });
        await screen.goto(address);
        await screen.getByRole('button', { name: new RegExp(`^${word}: `) }).first().click();
        const panel = screen.getByTestId('inspector-panel'), reason = screen.getByTestId('tooltip');
        const state = panel.getByRole('button', { name: 'Known: why', exact: true });
        if (how === 'pointer') await panel.getByRole('button', { name: 'Known', exact: true }).click();
        await expect(state).toHaveText('Known');
        await expect(reason).toHaveCount(0);
        if (how === 'pointer') {
          // Asked in the moment after the press, it never tells what was so before.
          await state.hover();
          await expect(reason).toHaveText(/: /);
          expect(await reason.textContent()).toMatch(/you said so today$/);
        } else await state.tap();
        await expect(reason).toHaveText(/you said so today$/);
        await expect(reason).not.toHaveText(/%/);
        // The line lies over the entry: the state, what can be done and the entry stay where they are.
        await expect(state).toBeVisible();
        await expect(panel.getByRole('button', { name: 'Known', exact: true })).toBeVisible();
        if (how === 'tap') { const box = await state.boundingBox(); expect(Math.min(box!.width, box!.height)).toBeGreaterThanOrEqual(44); await state.tap(); }
        else await screen.mouse.move(0, 0);
        await expect(reason).toHaveCount(0);
        if (how === 'pointer') {
          // From the keyboard it answers as soon as it has the focus, and goes with it.
          await panel.getByRole('button', { name: 'Inspect', exact: true }).focus();
          for (let press = 0; press < 12 && !await state.evaluate(node => node === document.activeElement); press += 1) await screen.keyboard.press('Tab');
          await expect(state).toBeFocused();
          await expect(reason).toHaveText(/you said so today$/);
          await screen.keyboard.press('Tab');
          await expect(reason).toHaveCount(0);
        }
        await expect(panel.getByRole('button', { name: /Your chance|Back to entry/ })).toHaveCount(0);
      }
    } finally { await touch.close(); }
  });

test('an answer that only just came is called neither right nor missed @inspector @review', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  const document = await client.openDocument(path.resolve('tests/fixtures/reader/war-and-peace-pg2600.epub'), english);
  const known = await saveCard(client, 'anywhere');
  // The line belongs to a state, so the learner has said something about the word before.
  await client.tap(client.prepareTap(named(english, 'wordnet:anywhere'), mainLink(known, `${english}:meaning`), 'known', { ...fromList, cue: [{ ch: 'text', v: 'anywhere' }] }));
  const { session } = await client.review(client.prepareReviewStart({ kind: 'item_practice', items: [{
    packageId: english, itemId: known.item.item, packageRevision: known.packageRevision, abilities: [`${english}:meaning`], source: null }] }));
  expect(session.encounter?.parts.map(target => target.link)).toEqual([mainLink(known, `${english}:meaning`)]);
  await page.goto(`/review?sessionId=${session.id}`);
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await page.getByRole('button', { name: /^Struggled/ }).click();
  await expect(page.getByRole('button', { name: 'Done', exact: true })).toBeVisible();

  await page.goto(`/reader?id=${document.source.id}`);
  await page.getByRole('document', { name: 'Document text' }).getByRole('button', { name: /^anywhere: / }).first().click();
  const panel = page.getByTestId('inspector-panel');
  await panel.getByRole('button', { name: /: why$/ }).hover();
  await expect(page.getByTestId('tooltip')).toHaveText(/: you only just had it right today$/);
});

test('Progress shows how learning changes, or says that there is too little data @knowledge', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await nativeCore.invoke('seed_review_history', {});
  await installPackage(page);
  const open = async () => {
    await page.goto('/knowledge?view=progress');
    await page.getByRole('combobox', { name: /^Knowledge language: / }).click();
    await page.getByRole('option', { name: 'All languages', exact: true }).click();
  };
  await open();
  const learning = page.getByTestId('learning-change');
  await expect(learning.getByText('There are too few answers yet to show how this changes.', { exact: true })).toBeVisible();
  await expect(learning.getByTestId('learning-trend')).toHaveCount(0);

  await learnForMonths(client, nativeCore, ['harbour', 'lantern', 'anchor', 'bridge', 'candle', 'meadow', 'thunder', 'whisper',
    'pillow', 'garden', 'copper', 'shadow', 'ribbon', 'orchard', 'kettle', 'compass', 'feather', 'blanket', 'ladder', 'window']);
  await open();
  await expect(learning.getByTestId('learning-trend')).toBeVisible({ timeout: 60_000 });
  // The totals above it are about the same answers: 24 from before and 60 for each of 20 words.
  await expect(page.getByTestId('progress-totals').getByLabel(/^1,?224 answers$/)).toBeVisible();
  await expect(learning.getByText(/^A week after a right answer you still know .* That is more than in /)).toBeVisible();
});

test('Home names the next step as Plan does @home @plan', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  await client.openDocument(path.resolve('tests/fixtures/reader/war-and-peace-pg2600.epub'), english);
  const next = page.getByTestId('learning-next-action');
  for (const screen of ['/plan', '/']) {
    await page.goto(screen);
    await expect(next.getByText('Continue reading', { exact: true })).toBeVisible();
  }
  await next.getByRole('button', { name: 'Open activity', exact: true }).click();
  await expect(page.getByRole('document', { name: 'Document text' })).toBeVisible();
  // Where Review has a question it is the next step, and its button starts it, once.
  await saveCard(client, 'harbour');
  for (const screen of ['/plan', '/']) {
    await page.goto(screen);
    await expect(next.getByText('Review', { exact: true })).toBeVisible();
  }
  await next.getByRole('button', { name: 'Open activity', exact: true }).click();
  await expect(page.getByTestId('review-cue')).toBeVisible();
  await expect(page).toHaveURL(/sessionId=/);
  expect(await client.reviewSessions()).toHaveLength(1);
});
