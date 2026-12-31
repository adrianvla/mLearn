/// <reference types="node" />
import { test, expect, type Page } from '@playwright/test';
import { createServer, type Server } from 'node:http';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import type { ReviewCommand, ReviewEncounter, ReviewSession } from '@mlearn/contracts';
import { builtInThemes, initialTheme } from '../../packages/theme/src/theme';

const encounter = {
  id: 'encounter-1', workId: 'work-1', materialId: 'material-1', materialRevision: 1,
  packageId: 'package', packageVersion: '1', packageRevision: 'revision',
  probeId: 'written', probeContractVersion: 1, direction: 'written', cue: '勇気',
  answer: null, source: null, requiredMedia: null, supplied: [], correction: false,
  targets: [
    { id: 'reading', label: 'Reading', mnemonic: 'r', link: 'courage/reading>sound', ability: null },
    { id: 'meaning', label: 'Meaning', mnemonic: 'm', link: 'courage/meaning>sense', ability: null },
    { id: 'pitch', label: 'Pitch', mnemonic: 'p', link: 'courage/pitch>pitch', ability: null },
  ],
  conditions: { revealed: false, exposureCount: 1, assistance: [], delivery: 'not_required' },
} satisfies ReviewEncounter;
declare global {
  interface Window {
    __reviewTest: {
      commands: ReviewCommand[];
      session: ReviewSession | null;
      fail: boolean;
      hold: boolean;
      due: boolean;
      answer: string;
      release?: () => void;
      /** With `__holdLookup` set before load, a spoken-form lookup asked for after Reveal waits until the test settles it. */
      settleLookup?: () => void;
    };
    __holdLookup?: boolean;
  }
}
let server: Server;
let origin: string;
test.beforeAll(async () => {
  const wav = Buffer.alloc(44 + 320000);
  wav.write('RIFF'); wav.writeUInt32LE(wav.length - 8, 4); wav.write('WAVEfmt ', 8);
  wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(8000, 24); wav.writeUInt32LE(16000, 28);
  wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36);
  wav.writeUInt32LE(320000, 40);
  const root = path.resolve(process.env.REVIEW_WEB_DIR ?? 'apps/client/dist');
  const contentTypes: Record<string, string> = { '.html': 'text/html', '.js': 'application/javascript', '.css': 'text/css',
    '.json': 'application/json', '.png': 'image/png', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.ttf': 'font/ttf' };
  server = createServer(async (request, response) => {
    try {
      const pathname = decodeURIComponent(new URL(request.url ?? '/', 'http://localhost').pathname);
      if (pathname === '/review-audio.wav') {
        response.writeHead(200, { 'Content-Type': 'audio/wav' }); response.end(wav); return;
      }
      const target = path.resolve(root, `.${path.extname(pathname) ? pathname : '/index.html'}`);
      if (!target.startsWith(`${root}${path.sep}`)) throw new Error('Invalid fixture asset path');
      const bytes = await readFile(target);
      response.writeHead(200, { 'Content-Type': contentTypes[path.extname(target)] ?? 'application/octet-stream' }); response.end(bytes);
    } catch { response.writeHead(404); response.end(); }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Missing Review fixture port');
  origin = `http://127.0.0.1:${address.port}`;
});
test.afterAll(async () => {
  server.closeAllConnections();
  await new Promise<void>((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
});

async function start(page: Page, dark: boolean, finite = false, audio = false, practice = false, fromHome = false, due = true) {
  page.on('pageerror', error => console.error('Review browser error:', error.message));
  page.on('console', message => { if (message.type() === 'error') console.error('Review browser console:', message.text()); });
  // Only the native IPC boundary is mocked. Session persistence, receipts and
  // failures belong to this fixture, never to the production screen.
  await page.addInitScript(({ encounter, theme, practice }) => {
    const stored = sessionStorage.getItem('review-fixture');
    const state: Window['__reviewTest'] = {
      session: stored ? JSON.parse(stored) : practice ? {
        id: 'selected-practice', revision: 1,
        mode: { kind: 'practice', items: [{ materialId: encounter.materialId, source: null }] },
        state: 'active', completed: 0, total: 1, encounter, canUndo: false, message: null,
      } : null, commands: [], fail: false, hold: false, due: true, answer: 'Courage',
    };
    const receipts = new Map<string, { revision: number }>();
    // As in storage: going back only shows an answered card; the card it left waits in `suspended`.
    const answered: ReviewEncounter[] = [];
    let suspended: ReviewEncounter | null = null;
    const resume = (value: ReviewSession) => {
      value.encounter = suspended; value.canUndo = true;
      value.state = value.total === value.completed && !suspended ? 'complete' : 'active';
    };
    const failure = (message: string) => JSON.stringify({ type: 'error', code: 'unavailable', message });
    Object.assign(window, {
      isTauri: true, __MLEARN_MEDIA_BASE__: 'http://127.0.0.1/fixture-media/', __reviewTest: state,
      // Home installs host drag listeners; this fixture supplies no drag events.
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: () => 1, unregisterCallback: () => {},
        invoke: async (hostCommand: string, args: { request?: string }) => {
          if (hostCommand === 'plugin:event|listen') return 1;
          if (hostCommand === 'plugin:event|unlisten') return;
          if (hostCommand === 'window_material_active') return false;
          if (hostCommand === 'authored_media_uri') return `${location.origin}/review-audio.wav`;
          if (hostCommand !== 'runtime_execute') throw new Error(`Unexpected host call: ${hostCommand}`);
          const request = JSON.parse(args.request ?? '');
          if (request.type === 'snapshot') return JSON.stringify({ type: 'snapshot', snapshot: {
            protocolVersion: 1, revision: 1,
            theme,
            installedPlugins: [], availablePlugins: [], codePolicy: 'desktop', catalogConfigured: true,
          } });
          if (request.type === 'review_sessions') return JSON.stringify({ type: 'review_sessions', sessions: state.session ? [state.session] : [] });
          if (request.type === 'recent_sources') return JSON.stringify({ type: 'sources', sources: [] });
          if (request.type === 'recent_documents') return JSON.stringify({ type: 'documents', sources: [] });
          if (request.type === 'review_session') return JSON.stringify({ type: 'review_session', session: state.session });
          // This fixture holds no Material, so the item's spoken form is unavailable and its lookup fails.
          if (request.type === 'material') {
            if (window.__holdLookup && state.commands.some(command => command.kind === 'reveal'))
              await new Promise<void>(resolve => { state.settleLookup = resolve; });
            return failure('Material unavailable');
          }
          if (request.type !== 'review') return failure(`Unexpected Review request: ${request.type}`);
          const command: ReviewCommand = request.command;
          state.commands.push(command);
          if (state.hold) await new Promise<void>(resolve => { state.release = resolve; });
          if (state.fail) { state.fail = false; return failure('Review write unavailable'); }
          const identity = command.kind === 'start' ? command.start : command.mutation;
          const receipt = receipts.get(identity.commandId);
          if (!receipt) {
            // As in storage, a Review with nothing to ask is over at once and says why.
            if (command.kind === 'start') state.session = {
              id: command.start.sessionId, revision: 1, mode: command.start.mode, state: state.due ? 'active' : 'complete',
              completed: 0, total: command.start.mode.kind === 'finite' ? 3 : null, encounter: state.due ? structuredClone(encounter) : null,
              canUndo: false, message: null, ...(state.due ? {} : { end: 'nothing_helps' }),
            };
            else {
              const value = state.session;
              if (!value || value.revision !== command.mutation.expectedRevision) return failure('Stale Review revision');
              if (value.state === 'paused' && command.kind !== 'pause' && command.kind !== 'resume')
                return failure('Resume Review before changing it');
              value.revision++;
              if (command.kind === 'reveal' && value.encounter) {
                value.encounter.answer = state.answer; value.encounter.conditions.revealed = true;
              }
              if (command.kind === 'pause') {
                value.state = 'paused';
                const conditions = value.encounter?.conditions;
                if (conditions && (conditions.delivery === 'pending' || conditions.delivery === 'started'))
                  conditions.delivery = 'interrupted';
              }
              if (command.kind === 'resume') value.state = 'active';
              if (command.kind === 'delivery' && value.encounter) value.encounter.conditions.delivery = command.delivery;
              if (command.kind === 'submit') {
                if (value.encounter) answered.push({ ...value.encounter, kept: command.response.grades });
                value.encounter = null; value.completed++; value.canUndo = true;
                if (value.total !== null && value.completed === value.total) value.state = 'complete';
              }
              if (command.kind === 'next') {
                if (value.encounter?.correction) resume(value);
                else value.encounter = { ...structuredClone(encounter), id: `encounter-${value.completed + 1}` };
              }
              if (command.kind === 'undo') {
                const shown = value.encounter;
                const index = (shown?.correction ? answered.findIndex(item => item.id === shown.id) : answered.length) - 1;
                const earlier = answered[index];
                if (!earlier) return failure('No earlier Review response');
                if (!shown?.correction) suspended = shown;
                value.encounter = { ...earlier, correction: true }; value.state = 'active'; value.canUndo = index > 0;
              }
              if (command.kind === 'correct') {
                const corrected = answered.find(item => item.id === command.response.encounterId);
                if (corrected) corrected.kept = command.response.grades;
                resume(value);
              }
            }
            if (!state.session) return failure('Missing fixture session');
            receipts.set(identity.commandId, { revision: state.session.revision });
            sessionStorage.setItem('review-fixture', JSON.stringify(state.session));
          }
          if (command.kind === 'delivery' && command.delivery === 'started')
            console.debug('review-fixture-delivery-started');
          return JSON.stringify({ type: 'review', commit: {
            commandId: identity.commandId, committedRevision: receipts.get(identity.commandId)?.revision, session: state.session,
          } });
        },
      },
    });
  }, { encounter: audio ? { ...encounter, direction: 'audio', requiredMedia: 'authored-audio',
    conditions: { ...encounter.conditions, delivery: 'pending' } } satisfies ReviewEncounter : encounter,
    theme: dark ? builtInThemes[1] : initialTheme, practice });
  if (!due) await page.addInitScript(() => { window.__reviewTest.due = false; });
  if (fromHome) {
    await page.goto(`${origin}/`);
    await page.getByTestId('home-open-review').press('Enter');
  } else await page.goto(`${origin}/review${practice ? '?sessionId=selected-practice' : ''}`);
  if (practice) {
    // Reader already admitted this native session; entering Review must only resume it.
    await expect(page.getByTestId('review-cue')).toBeVisible();
  } else if (finite) {
    const field = page.getByRole('textbox', { name: 'Finite Review limit', exact: true });
    const button = page.getByRole('button', { name: 'Start finite Review', exact: true });
    await expect(field).toBeHidden();
    await page.getByRole('button', { name: 'Session size', exact: true }).click();
    await field.fill('0'); await expect(button).toBeDisabled();
    await field.fill('129'); await expect(button).toBeDisabled();
    await field.fill('3'); await button.click();
  } else await page.getByRole('button', { name: 'Start Review', exact: true }).click();
  if (due) await expect(page.getByTestId('review-cue')).toBeVisible();
}
const submitCount = (page: Page) => page.evaluate(() => window.__reviewTest.commands.filter(command => command.kind === 'submit').length);
async function playAudio(page: Page) {
  const started = page.waitForEvent('console', {
    predicate: message => message.type() === 'debug' && message.text() === 'review-fixture-delivery-started',
  });
  await Promise.all([started, page.locator('video').evaluate(async element => {
    if (!(element instanceof HTMLVideoElement)) throw new TypeError('Expected audio player');
    await element.play();
  })]);
}

for (const playing of [false, true]) {
  test(`Back retains ${playing ? 'started' : 'ready'} Review audio until its interruption saves and preserves retry @review @home`, async ({ page }, info) => {
    await start(page, playing, false, true, false, true);
    await expect(page.getByRole('button', { name: 'Stop audio', exact: true })).toBeEnabled();
    if (playing) await playAudio(page);
    await expect(page.getByRole('button', { name: 'Home', exact: true })).toBeEnabled();
    const before = await page.evaluate(() => window.__reviewTest.session);
    await page.evaluate(() => { window.__reviewTest.hold = true; window.__reviewTest.fail = true; });
    try {
      await page.goBack();
      await expect(page.getByText('Saving Review…', { exact: true })).toBeVisible();
      await expect(page).toHaveURL(/\/review(?:\?|$)/);
      await expect(page.locator('video')).toHaveCount(0);
      for (const width of [1080, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await page.screenshot({ path: info.outputPath(`back-audio-${playing ? 'started' : 'ready'}-${width}-pending.png`) });
      }
      await page.evaluate(() => { window.__reviewTest.hold = false; window.__reviewTest.release?.(); });
      const retry = page.getByRole('button', { name: 'Retry Review save', exact: true });
      await expect(retry).toBeEnabled();
      await expect(page.getByText('Your Review progress wasn’t saved.', { exact: true })).toBeVisible();
      await expect(page).toHaveURL(/\/review(?:\?|$)/);
      for (const width of [1080, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await page.screenshot({ path: info.outputPath(`back-audio-${playing ? 'started' : 'ready'}-${width}-failure.png`) });
      }
      await retry.click();
      await expect(page.getByRole('button', { name: 'Home', exact: true })).toBeEnabled();
      await page.goBack();
      await expect(page).toHaveURL(`${origin}/`);
      const after = await page.evaluate(() => window.__reviewTest.session);
      expect(after?.encounter?.conditions.delivery).toBe('interrupted');
      expect(after?.encounter?.id).toBe(before?.encounter?.id);
      expect(after?.completed).toBe(before?.completed);
      expect(await submitCount(page)).toBe(0);
      const terminal = await page.evaluate(() => window.__reviewTest.commands.filter(command =>
        command.kind === 'delivery' && command.delivery === 'interrupted'));
      expect(terminal).toHaveLength(2);
      expect(terminal[0]).toEqual(terminal[1]);
    } finally {
      await page.evaluate(() => { window.__reviewTest.hold = false; window.__reviewTest.release?.(); });
    }
  });
}

test('selected Word Practice opens its admitted session and resumes without starting scheduled Review @practice @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'), false, false, true);
  await expect(page.getByRole('heading', { name: 'Word Practice', exact: true })).toBeVisible();
  await expect(page.getByText('0 / 1', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Start Review', exact: true })).toHaveCount(0);
  await page.screenshot({ path: info.outputPath('practice-cue.png'), fullPage: true });
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await page.reload();
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(page.getByTestId('review-answer')).toHaveCount(0);
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await page.getByRole('button', { name: 'Fluent', exact: true }).click();
  await expect(page.getByText('1 / 1', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Next', exact: true })).toHaveCount(0);
  expect(await page.evaluate(() => window.__reviewTest.commands.some(command => command.kind === 'start'))).toBe(false);
  const submitted = await page.evaluate(() => window.__reviewTest.commands.find(command => command.kind === 'submit'));
  expect(submitted?.mutation.sessionId).toBe('selected-practice');
  await page.screenshot({ path: info.outputPath('practice-complete.png'), fullPage: true });
});

for (const playing of [false, true]) {
  test(`Home persists interrupted ${playing ? 'started' : 'ready'} audio before removing Review @review @home`, async ({ page }, info) => {
    // Given the exact ready or playing encounter, without a learner response.
    await start(page, playing || info.project.name.endsWith('dark'), false, true);
    await expect(page.getByRole('button', { name: 'Stop audio', exact: true })).toBeEnabled();
    if (playing) {
      await playAudio(page);
      await expect(page.getByRole('button', { name: 'Home', exact: true })).toBeEnabled();
    }
    const before = await page.evaluate(() => window.__reviewTest.session);
    // When Home removes the activity, without first reopening the session.
    await page.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(page).toHaveURL(`${origin}/`);
    // Then interruption is already durable and no retrieval evidence is invented.
    const after = await page.evaluate(() => window.__reviewTest.session);
    expect(after?.encounter?.conditions.delivery).toBe('interrupted');
    expect(after?.id).toBe(before?.id);
    expect(after?.state).toBe('active');
    expect(after?.encounter?.id).toBe(before?.encounter?.id);
    expect(after?.encounter?.conditions.exposureCount).toBe(before?.encounter?.conditions.exposureCount);
    expect(after?.completed).toBe(before?.completed);
    expect(await submitCount(page)).toBe(0);
    expect(await page.evaluate(() => window.__reviewTest.commands.filter(command =>
      command.kind === 'delivery' && command.delivery === 'interrupted').length)).toBe(1);
    await expect(page.locator('video')).toHaveCount(0);
  });

  test(`Home gates ${playing ? 'started' : 'ready'} audio departure on the terminal save and preserves retry @review @home`, async ({ page }, info) => {
    // Given audio whose terminal delivery acknowledgement can be held and failed.
    await start(page, playing || info.project.name.endsWith('dark'), false, true);
    await expect(page.getByRole('button', { name: 'Stop audio', exact: true })).toBeEnabled();
    if (playing) {
      await playAudio(page);
    }
    const home = page.getByRole('button', { name: 'Home', exact: true });
    await expect(home).toBeEnabled();
    const before = await page.evaluate(() => window.__reviewTest.session);
    await page.evaluate(() => { window.__reviewTest.hold = true; window.__reviewTest.fail = true; });
    // When Home requests interruption, the held acknowledgement owns departure.
    await home.click();
    await expect(page.getByText('Saving Review…', { exact: true })).toBeVisible();
    await expect(home).toBeDisabled();
    await expect(page).toHaveURL(/\/review(?:\?|$)/);
    await expect(page.getByTestId('review-cue')).toBeVisible();
    await expect(page.locator('video')).toHaveCount(0);
    expect(await page.evaluate(() => window.__reviewTest.session?.encounter?.conditions.delivery))
      .toBe(playing ? 'started' : 'pending');
    for (const width of [1080, 390]) {
      await page.setViewportSize({ width, height: 900 });
      await page.screenshot({ path: info.outputPath(`home-audio-${playing ? 'dark' : 'light'}-${width}-pending.png`) });
    }
    await page.evaluate(() => { window.__reviewTest.hold = false; window.__reviewTest.release?.(); });
    // Then failure retains the activity and retry reuses the identical command.
    const retry = page.getByRole('button', { name: 'Retry Review save', exact: true });
    await expect(retry).toBeEnabled();
    await expect(page.getByText('Your Review progress wasn’t saved.', { exact: true })).toBeVisible();
    await expect(page).toHaveURL(/\/review(?:\?|$)/);
    await expect(home).toBeDisabled();
    for (const width of [1080, 390]) {
      await page.setViewportSize({ width, height: 900 });
      await page.screenshot({ path: info.outputPath(`home-audio-${playing ? 'dark' : 'light'}-${width}-failure.png`) });
    }
    await retry.click();
    await expect(home).toBeEnabled();
    const terminal = await page.evaluate(() => window.__reviewTest.commands.filter(command =>
      command.kind === 'delivery' && command.delivery === 'interrupted'));
    expect(terminal).toHaveLength(2);
    expect(terminal[0]).toEqual(terminal[1]);
    await home.click();
    await expect(page).toHaveURL(`${origin}/`);
    const after = await page.evaluate(() => window.__reviewTest.session);
    expect(after?.encounter?.conditions.delivery).toBe('interrupted');
    expect(after?.encounter?.id).toBe(before?.encounter?.id);
    expect(after?.encounter?.conditions.exposureCount).toBe(before?.encounter?.conditions.exposureCount);
    expect(after?.completed).toBe(before?.completed);
    expect(await submitCount(page)).toBe(0);
    expect(await page.evaluate(() => window.__reviewTest.commands.filter(command =>
      command.kind === 'delivery' && command.delivery === 'interrupted'))).toEqual(terminal);
  });

  test(`session Pause interrupts ${playing ? 'started' : 'ready'} audio and leaves Resume usable @review`, async ({ page }, info) => {
    await start(page, info.project.name.endsWith('dark'), false, true);
    await expect(page.getByRole('button', { name: 'Stop audio', exact: true })).toBeVisible();
    if (playing) {
      await playAudio(page);
    }
    const pause = page.getByRole('button', { name: 'Pause', exact: true });
    await expect(pause).toBeEnabled();
    await pause.click();
    const resume = page.getByRole('button', { name: 'Resume', exact: true });
    await expect(resume).toBeEnabled();
    await resume.click();
    await expect(page.getByText('Audio playback interrupted.', { exact: true })).toBeVisible();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Retry Review save', exact: true })).toHaveCount(0);
    expect(await page.evaluate(() => window.__reviewTest.session?.encounter?.conditions.delivery)).toBe('interrupted');
    await page.screenshot({ path: info.outputPath(`audio-${playing ? 'started' : 'ready'}-resumed.png`), fullPage: true });
  });
}

test('Close Adjust retains explicit Missed and Untested when rating from the collapsed controls @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'));
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await page.getByRole('button', { name: 'Adjust', exact: true }).click();
  await page.getByRole('button', { name: 'Reading: Missed', exact: true }).click();
  await page.getByRole('button', { name: 'Pitch: Untested', exact: true }).click();
  await page.getByRole('button', { name: 'Close Adjust', exact: true }).click();
  await page.getByRole('button', { name: 'Fluent', exact: true }).click();
  await expect(page.getByTestId('review-answer')).toHaveCount(0);
  const submission = await page.evaluate(() => window.__reviewTest.commands.find(command => command.kind === 'submit'));
  expect(submission?.response.grades).toEqual([
    { targetId: 'reading', quality: 'missed', method: 'remembered', easy: false },
    { targetId: 'meaning', quality: 'fluent', method: 'remembered', easy: false },
    { targetId: 'pitch', quality: null, method: 'remembered', easy: false },
  ]);
});

for (const viewport of [{ width: 1280, height: 900 }, { width: 390, height: 844 }]) {
  test(`a rating stays where it was offered while the revealed card settles, so a quick press is never lost at ${viewport.width}x${viewport.height} @review`, async ({ page }, info) => {
    await page.setViewportSize(viewport);
    await page.addInitScript(() => { window.__holdLookup = true; });
    await start(page, info.project.name.endsWith('dark'));
    // A definition with several senses fills the card at every width, so anything the pronunciation adds grows it.
    await page.evaluate(() => { window.__reviewTest.answer = ['a quality of spirit that enables you to face danger or pain without showing fear; "he showed great courage in the face of the storm"',
      'the strength to do something that frightens one', 'bravery; valour; nerve', 'resolution in the face of opposition', 'heart; spirit; mettle'].join('\n'); });
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    // The learner aims at the rating as soon as it is offered; a pronunciation still being prepared is held here.
    const fluent = page.getByRole('button', { name: 'Fluent', exact: true });
    await expect(fluent).toBeEnabled();
    await fluent.scrollIntoViewIfNeeded();
    const offered = await fluent.boundingBox();
    if (!offered) throw new Error('The rating has no box');
    await page.evaluate(() => window.__reviewTest.settleLookup?.());
    await expect(page.getByText('The pronunciation couldn’t be prepared.', { exact: true })).toBeVisible();
    // Whatever the card settles to, the rating stays where it was offered, so the press lands on it.
    expect(await fluent.boundingBox()).toEqual(offered);
    await page.screenshot({ path: info.outputPath(`settled-rating-${viewport.width}.png`) });
    await page.mouse.click(offered.x + offered.width / 2, offered.y + offered.height / 2);
    await expect.poll(() => submitCount(page)).toBe(1);
  });
}

for (const viewport of [{ width: 1280, height: 800 }, { width: 390, height: 844 }]) {
  test(`what is asked is said before Reveal and stays where it is at ${viewport.width}x${viewport.height} @review`, async ({ page }, info) => {
    await page.setViewportSize(viewport);
    await start(page, info.project.name.endsWith('dark'));
    const asked = page.getByText('Reading · Meaning · Pitch', { exact: true });
    await expect(asked).toBeVisible();
    const place = await asked.boundingBox();
    // An answer that makes the card taller.
    await page.evaluate(() => { window.__reviewTest.answer = Array.from({ length: 6 }, (_, at) => `${at + 1}. a quality of spirit that enables you to face danger`).join('\n'); });
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(page.getByTestId('review-rating')).toBeVisible();
    await expect(asked).toHaveCount(1);
    expect(await asked.boundingBox()).toEqual(place);
  });
}

test('nothing to ask ends without a failure and leaves Start Review as the way in @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'), false, false, false, false, false);
  await expect(page.getByText('There is nothing to review right now.', { exact: true })).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(page.getByRole('button', { name: /Retry/ })).toHaveCount(0);
  await page.screenshot({ path: info.outputPath('nothing-to-ask.png') });
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  // The finished empty session is not offered to continue, so Start Review stays the primary way in.
  await expect(page.getByRole('button', { name: /^Continue / })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Start Review', exact: true })).toBeEnabled();
});

test('a Review that could not start says so, and Retry starts it @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'), false, false, false, false, false);
  await page.getByRole('button', { name: 'Done', exact: true }).click();
  await page.evaluate(() => { window.__reviewTest.fail = true; window.__reviewTest.due = true; });
  await page.getByRole('button', { name: 'Start Review', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('This couldn’t be started.');
  await expect(page.getByText(/progress wasn’t saved/)).toHaveCount(0);
  await page.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(page.getByTestId('review-cue')).toBeVisible();
});

for (const viewport of [{ width: 1280, height: 900 }, { width: 390, height: 844 }]) {
  test(`a failed rating save shows its reason and Retry in view at ${viewport.width}x${viewport.height} @review`, async ({ page }, info) => {
    await page.setViewportSize(viewport);
    await start(page, info.project.name.endsWith('dark'));
    // A dictionary definition, as English Review answers are, rather than a one-word gloss.
    await page.evaluate(() => { window.__reviewTest.answer = 'a quality of spirit that enables you to face danger or pain without showing fear; "he showed great courage in the face of the storm"'; });
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await page.evaluate(() => { window.__reviewTest.fail = true; });
    await page.getByRole('button', { name: 'Fluent', exact: true }).click();
    const failure = page.getByRole('alert').filter({ hasText: 'Review progress' });
    await expect(failure).toHaveText('Your Review progress wasn’t saved.');
    await expect(failure).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole('button', { name: 'Retry Review save', exact: true })).toBeInViewport({ ratio: 1 });
    await page.screenshot({ path: info.outputPath(`failed-save-${viewport.width}.png`) });
  });
}

test('Practice chosen from Knowledge says why it is assisted without claiming a source was opened @practice @review', async ({ page }, info) => {
  // Knowledge Practice draws target-based items, which the runtime admits as chosen with their answer in view.
  // JSON drops the undefined Material identity, leaving a target subject.
  const item = { ...encounter, materialId: undefined, materialRevision: undefined };
  await page.addInitScript(selected => sessionStorage.setItem('review-fixture', JSON.stringify(selected)), {
    id: 'selected-practice', revision: 1, mode: { kind: 'collection_practice', selectionId: 'selection-1', capabilities: ['package:meaning'] },
    state: 'active', completed: 0, total: null, canUndo: false, message: null,
    encounter: { ...item, targetId: 'courage', targets: [{ id: 'meaning', label: 'Meaning', mnemonic: 'm', link: 'courage/meaning>sense', ability: 'package:meaning' }],
      task: { responseSpec: { kind: 'self_report' }, attribution: 'Package content', limitations: 'Recall only' },
      conditions: { ...item.conditions, assistance: ['source'] } },
  });
  await start(page, info.project.name.endsWith('dark'), false, false, true);
  await expect(page.getByTestId('review-assistance')).toHaveText('Assisted · chosen by you');
  await expect(page.getByText(/source/)).toHaveCount(0);
});

test('unavailable native host keeps Home recovery reachable from the direct Review route @review @home', async ({ page }) => {
  await page.goto(`${origin}/review`);
  await expect(page.getByRole('alert')).toBeVisible();
  await page.getByRole('button', { name: 'Home', exact: true }).click();
  await expect(page).toHaveURL(`${origin}/`);
});

test('explicit finite membership stays visible and completes only after its admitted work @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'), true);
  await expect(page.getByText('0 / 3', { exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.__reviewTest.commands.find(command => command.kind === 'start')?.start.mode))
    .toEqual({ kind: 'finite', limit: 3 });
  for (let index = 0; index < 3; index++) {
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await page.getByRole('button', { name: 'Fluent', exact: true }).click();
  }
  await expect(page.getByText('Review complete', { exact: true })).toBeVisible();
  await expect(page.getByText('3 / 3', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Next', exact: true })).toHaveCount(0);
});

test('Reveal is durable, and text, IME, selection, modal and held keys retain input ownership @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'));
  await expect(page.getByTestId('review-answer')).toHaveCount(0);
  await page.keyboard.press('1');
  expect(await submitCount(page)).toBe(0);
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await expect(page.getByTestId('review-answer')).toHaveText('Courage');
  // The rating's capability line must follow the accepted theme just like other muted content.
  // This protects the asynchronous light-to-dark startup subscription boundary.
  const muted = await page.getByText('0 reviewed', { exact: true }).evaluate(node => getComputedStyle(node).color);
  await expect(page.getByText('Reading · Meaning · Pitch', { exact: true })).toHaveCSS('color', muted);
  await page.screenshot({ path: info.outputPath('revealed.png'), fullPage: true });
  await page.evaluate(() => {
    document.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    document.dispatchEvent(new KeyboardEvent('keydown', { key: '1', bubbles: true, cancelable: true }));
    document.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
    document.dispatchEvent(new KeyboardEvent('keydown', { key: '1', repeat: true, bubbles: true, cancelable: true }));
    const input = document.createElement('input'); input.id = 'unrelated-input'; document.body.append(input); input.focus();
    input.dispatchEvent(new KeyboardEvent('keydown', { key: '2', bubbles: true, cancelable: true }));
    const editable = document.createElement('div'); editable.contentEditable = 'true'; editable.id = 'unrelated-editable';
    document.body.append(editable); editable.focus();
    editable.dispatchEvent(new KeyboardEvent('keydown', { key: '2', bubbles: true, cancelable: true }));
    editable.remove(); input.remove();
    const answer = document.querySelector('[data-testid="review-answer"]');
    if (!answer) throw new Error('Missing revealed answer');
    const selection = document.getSelection(); const range = document.createRange(); range.selectNodeContents(answer);
    selection?.removeAllRanges(); selection?.addRange(range);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: '3', bubbles: true, cancelable: true }));
    selection?.removeAllRanges();
    const dialog = document.createElement('div'); dialog.setAttribute('aria-modal', 'true'); document.body.append(dialog);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: '4', bubbles: true, cancelable: true }));
    dialog.remove();
  });
  expect(await submitCount(page)).toBe(0);
  await page.keyboard.press('3');
  await expect(page.getByTestId('review-answer')).toHaveCount(0);
  expect(await submitCount(page)).toBe(1);
});

test('Adjust preserves exceptions and untested outcomes; failed saves retry identity and Undo corrects the original attempt @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'));
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await page.getByRole('button', { name: 'Adjust', exact: true }).click();
  await page.getByRole('button', { name: 'Reading: Missed', exact: true }).click();
  await page.getByRole('button', { name: 'Pitch: Untested', exact: true }).click();
  await page.screenshot({ path: info.outputPath('adjust.png'), fullPage: true });
  await page.evaluate(() => { window.__reviewTest.fail = true; });
  await page.keyboard.press('4'); await page.keyboard.press('4');
  // The mock has no dictionary, so the revealed card's pronunciation notice is a second alert.
  await expect(page.getByRole('alert').filter({ hasText: 'Review progress' })).toHaveText('Your Review progress wasn’t saved.');
  await page.screenshot({ path: info.outputPath('failed-save.png'), fullPage: true });
  await page.getByRole('button', { name: 'Retry Review save', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Reveal', exact: true })).toBeVisible();
  const submissions = await page.evaluate(() => window.__reviewTest.commands.filter(command => command.kind === 'submit'));
  expect(submissions).toHaveLength(2);
  expect(submissions[0]).toEqual(submissions[1]);
  expect(submissions[0].response.grades).toEqual([
    { targetId: 'reading', quality: 'missed', method: 'remembered', easy: false },
    { targetId: 'meaning', quality: 'fluent', method: 'remembered', easy: true },
    { targetId: 'pitch', quality: null, method: 'remembered', easy: false },
  ]);
  await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect(page.getByTestId('review-answer')).toHaveText('Courage');
  await expect(page.getByRole('button', { name: /^Keep / })).toBeVisible();
  // Going back takes nothing away: the answer still counts until it is corrected.
  await expect(page.getByText('1 reviewed', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Struggled', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Reveal', exact: true })).toBeVisible();
  await expect(page.getByText('1 reviewed', { exact: true })).toBeVisible();
  const corrections = await page.evaluate(() => window.__reviewTest.commands.filter(command => command.kind === 'correct'));
  expect(corrections.map(command => command.response.encounterId)).toEqual(['encounter-1']);
});

test('Undo that switches off under a resting pointer says why @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'));
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await page.getByRole('button', { name: 'Fluent', exact: true }).click();
  await expect(page.getByText('1 reviewed', { exact: true })).toBeVisible();
  const undo = page.getByRole('button', { name: 'Undo', exact: true });
  await undo.click();
  await expect(undo).toBeDisabled();
  await expect(page.getByTestId('tooltip')).toContainText('This is the first answer of the session.');
});

test('Undo goes back through the whole session and Keep, which names the answer, returns to the open item @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'));
  for (const [index, grade] of ['Struggled', 'Easy'].entries()) {
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await page.getByRole('button', { name: grade, exact: true }).click();
    await expect(page.getByText(`${index + 1} reviewed`, { exact: true })).toBeVisible();
  }
  await expect(page.getByRole('button', { name: 'Reveal', exact: true })).toBeEnabled();
  const open = await page.evaluate(() => window.__reviewTest.session?.encounter?.id);
  const undo = page.getByRole('button', { name: 'Undo', exact: true });
  await undo.click();
  await expect(page.getByRole('button', { name: 'Keep Easy', exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.__reviewTest.session?.encounter?.id)).toBe('encounter-2');
  await undo.click();
  // The first answer of the session is as far back as Undo goes.
  await expect(undo).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Keep Struggled', exact: true })).toBeEnabled();
  expect(await page.evaluate(() => window.__reviewTest.session?.encounter?.id)).toBe('encounter-1');
  await expect(page.getByText('2 reviewed', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Keep Struggled', exact: true }).click();
  await expect(page.getByRole('button', { name: /^Keep / })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Reveal', exact: true })).toBeEnabled();
  await expect(page.getByText('2 reviewed', { exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.__reviewTest.session?.encounter?.id)).toBe(open);
  expect(await page.evaluate(() => window.__reviewTest.commands.some(command => command.kind === 'correct'))).toBe(false);
});

test('pending writes do not show committed answers; pause and restart preserve exact exposure @review', async ({ page }, info) => {
  await start(page, info.project.name.endsWith('dark'));
  await page.screenshot({ path: info.outputPath('cue.png'), fullPage: true });
  await page.evaluate(() => { window.__reviewTest.hold = true; });
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await expect(page.getByText('Saving Review…', { exact: true })).toBeVisible();
  await expect(page.getByTestId('review-answer')).toHaveCount(0);
  await page.screenshot({ path: info.outputPath('pending-save.png'), fullPage: true });
  await page.evaluate(() => { window.__reviewTest.hold = false; window.__reviewTest.release?.(); });
  await expect(page.getByTestId('review-answer')).toHaveText('Courage');
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
  await page.screenshot({ path: info.outputPath('paused.png'), fullPage: true });
  await page.reload();
  await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(page.getByTestId('review-answer')).toHaveText('Courage');
  expect(await page.evaluate(() => window.__reviewTest.commands.some(command => command.kind === 'reveal'))).toBe(false);
  const bounds = await page.getByTestId('review-cue').boundingBox();
  expect(bounds).not.toBeNull();
  // The card is a 500 px column below tablet widths and at most 760 px from 768 px up.
  expect(bounds?.width).toBeLessThanOrEqual(760);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});
