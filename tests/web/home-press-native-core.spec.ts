/// <reference types="node" />
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Page, Route } from '@playwright/test';
import { builtInThemes } from '@mlearn/theme';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { createVideo, expect, installPackage, test, type NativeCore } from './journeys/fixture';

type Kinds = readonly string[];
/** What Home draws its activities from, once all of it is there. */
const first: Kinds = ['snapshot', 'recent_sources', 'recent_documents', 'latest_conversation'];
/** What is filled in later. */
const later: Kinds = ['describe_language', 'learning_decision', 'learner_ready'];

/** Holds the answers to `kinds` back until `release`; those in `lost` then fail. */
async function holdAnswers(page: Page, native: Pick<NativeCore, 'url'>, kinds: Kinds, lost: Kinds = []) {
  let release = () => {}, asked = () => {};
  const gate = new Promise<void>(resolve => { release = resolve; });
  const waiting = new Promise<void>(resolve => { asked = resolve; });
  const hold = async (route: Route) => {
    const text = route.request().postDataJSON()?.args?.request;
    const request = typeof text === 'string' ? JSON.parse(text) : {};
    const kind = String(request.command?.action ?? request.type);
    if (!kinds.includes(kind)) { await route.fallback(); return; }
    asked();
    await gate;
    if (lost.includes(kind)) await route.fulfill({ status: 500, json: { error: { type: 'error', code: 'storage', failure: { kind: 'bug', number: 7 } } } });
    else await route.fallback();
  };
  await page.route(`${native.url}/invoke`, hold);
  return { waiting, release, stop: () => page.unroute(`${native.url}/invoke`, hold) };
}

/** Letters as narrow and as wide as the fonts of other systems, and the largest text. */
const texts = [
  { name: 'the letters of this system', letterSpacing: 0, textScale: 1 },
  { name: 'narrow letters', letterSpacing: -1, textScale: 1 },
  { name: 'wide letters', letterSpacing: 3, textScale: 1 },
  { name: 'the largest text', letterSpacing: 0, textScale: 2 },
  { name: 'the largest text in wide letters', letterSpacing: 3, textScale: 2 },
];
/** From the next page on, every text is drawn like this from its first frame. */
async function drawTexts(page: Page, native: NativeCore, { letterSpacing, textScale }: typeof texts[number]) {
  const client = createRuntimeBrowserClient(native), theme = { ...builtInThemes[0], textScale };
  await client.saveTheme(theme, (await client.snapshot()).revision);
  await page.addInitScript(({ value, spacing }) => {
    Object.defineProperty(window, '__MLEARN_INITIAL_THEME__', { value, configurable: true });
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(`* { letter-spacing: ${spacing}px !important; }`);
    document.adoptedStyleSheets = [sheet];
  }, { value: theme, spacing: letterSpacing });
}

const controls = ['home-open-read', 'home-open-watch', 'home-open-conversation', 'home-open-review', 'home-open-sync'];

/** Notes every place where the controls of Home are drawn, from its first frame on. A pressed control shrinks a little, so
 * the place is that of what holds it. */
const watchPlaces = (page: Page) => page.addInitScript(ids => {
  const places: Record<string, string[]> = {};
  Object.assign(window, { homePlaces: places });
  const look = () => {
    for (const id of ids) {
      const box = document.querySelector(`[data-testid="${id}"]`)?.parentElement?.getBoundingClientRect();
      if (!box?.height) continue;
      const place = `${Math.round(box.left)},${Math.round(box.top)}`, seen = places[id] ??= [];
      if (seen.at(-1) !== place) seen.push(place);
    }
    requestAnimationFrame(look);
  };
  look();
}, controls);
async function neverMoved(page: Page) {
  const seen = await page.evaluate(() => (window as unknown as { homePlaces: Record<string, string[]> }).homePlaces);
  expect(Object.keys(seen).sort()).toEqual([...controls].sort());
  for (const id of controls) expect(seen[id], `every place of ${id}`).toHaveLength(1);
}

/** Opens Home, presses "Conversation" as soon as it is there, lets the later answers arrive and lifts the finger. */
async function pressWhileAnswersArrive(page: Page, native: NativeCore, drawn: () => Promise<void>, lost: Kinds = []) {
  const start = await holdAnswers(page, native, first, lost), rest = await holdAnswers(page, native, later, lost);
  const button = page.getByTestId('home-open-conversation');
  await page.goto('/');
  await start.waiting;
  await expect(page.getByRole('heading', { name: 'Home', exact: true })).toBeVisible();
  start.release();
  await expect(button).toBeVisible();
  const box = (await button.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  rest.release();
  await drawn();
  await neverMoved(page);
  await page.mouse.up();
  await expect(page).toHaveURL(/\/messenger$/);
  await start.stop();
  await rest.stop();
}

for (const [device, use, widths] of [
  ['a window', {}, [1280, 390]],
  ['a phone', { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true }, [390]],
] as const) test.describe(`on ${device}`, () => {
  test.use(use);

  test(`a press on Home on ${device} arrives whatever is filled in meanwhile @home`, async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-home-'));
    const next = page.getByTestId('learning-next-action');
    const press = async (drawn: () => Promise<void>, lost?: Kinds) => {
      for (const width of widths) {
        // High enough for every activity: a press never scrolls.
        await page.setViewportSize({ width, height: 1400 });
        await pressWhileAnswersArrive(page, nativeCore, drawn, lost);
      }
    };
    try {
      await watchPlaces(page);
      await press(() => expect(page.getByText('Needs a language package.', { exact: true })).toHaveCount(3));

      await installPackage(page);
      await press(() => expect(next.getByText('Nothing to do right now', { exact: true })).toBeVisible());

      const client = createRuntimeBrowserClient(nativeCore);
      const packageId = (await client.snapshot()).installedPlugins[0]!.id;
      for (const name of ['one', '海直']) {
        await writeFile(path.join(directory, `${name}.txt`), `Children walked home. ${name}`);
        await client.openDocument(path.join(directory, `${name}.txt`), packageId);
      }
      const film = path.join(directory, 'film.webm');
      await createVideo(film);
      await client.openSource(film, packageId);
      const person = await client.saveConversationContact(client.prepareConversationContact(
        { name: 'Partner', description: 'Answers briefly.', voice: '', archived: false, picture: null }));
      // The newer one counts, wherever its id stands.
      for (const [id, title] of [['a-first', 'The harvest'], ['b-second', 'The weather']] as const) {
        const command = client.prepareConversation({ kind: 'thread', title, purpose: 'Small talk', packageId, participants: [person.id] });
        command.conversation.id = id;
        await client.createConversation(command);
      }
      const step = () => expect(next.getByRole('button', { name: 'Open activity', exact: true })).toBeVisible();
      await press(async () => { await step(); await expect(page.getByRole('button', { name: 'Continue The weather', exact: true })).toBeVisible(); });
      // An answer that fails counts as there. The language of a title that nobody could read brings the notice as well.
      await press(async () => {
        await step();
        await expect(page.getByRole('button', { name: 'Retry conversation preview', exact: true })).toBeVisible();
        await expect(page.getByTestId('writing-notice')).toBeVisible();
      }, ['latest_conversation', 'describe_language']);
      await press(() => expect(page.getByRole('button', { name: 'Retry sources', exact: true })).toBeVisible(), ['recent_sources']);
      await press(() => expect(next.getByRole('button', { name: 'Retry the next action', exact: true })).toBeVisible(), ['learning_decision']);

      // Home stays mounted, so coming back to it asks again while it can be pressed.
      await page.goto('/');
      await step();
      await expect(page.getByTestId('home-continue-conversation')).toBeVisible();
      await page.getByRole('button', { name: 'Settings', exact: true }).click();
      await expect(page).toHaveURL(/\/settings/);
      const again = await holdAnswers(page, nativeCore, [...first, ...later]);
      await page.getByRole('button', { name: 'Home', exact: true }).first().click();
      await again.waiting;
      const button = page.getByTestId('home-open-conversation');
      const box = (await button.boundingBox())!;
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await expect(next.getByText('Getting ready…', { exact: true })).toBeVisible();
      again.release();
      await step();
      await neverMoved(page);
      await page.mouse.up();
      await expect(page).toHaveURL(/\/messenger$/);
    } finally { await rm(directory, { recursive: true, force: true }); }
  });

  test(`Settings on ${device} stays where it is while the languages are read @settings`, async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    const theme = page.getByRole('combobox', { name: /^Select theme/ });
    const press = async (drawn: () => Promise<void>) => {
      for (const text of texts) for (const width of widths) {
        await drawTexts(page, nativeCore, text);
        await page.setViewportSize({ width, height: 844 });
        const held = await holdAnswers(page, nativeCore, first);
        await page.goto('/settings');
        await held.waiting;
        await expect(theme).toBeVisible();
        const before = await theme.boundingBox();
        held.release();
        await drawn();
        expect.soft(await theme.boundingBox(), `${text.name} at ${width}`).toEqual(before);
        await held.stop();
      }
    };
    await press(() => expect(page.getByRole('button', { name: 'Get a language', exact: true })).toBeVisible());
    await installPackage(page);
    await press(() => expect(page.getByText('Language data installed', { exact: true })).toBeVisible());
  });
});
