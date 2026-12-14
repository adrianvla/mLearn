import { execFile } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { appendFile, copyFile, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import type { Page } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { startRuntimeBrowserQa } from '../../../tools/runtime-browser-qa.mjs';
import { startWatchRelay } from '../../../tools/watch-relay.mjs';
import { test, expect, installPackage, execute, attachNativeCore } from './fixture';
import { closeInspector } from '../inspector-knowledge';

// A generated one-minute VP8/Opus clip: playable in Playwright's Chromium, no private media.
async function createVideo(file: string) {
  await promisify(execFile)('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y',
    '-f', 'lavfi', '-i', 'color=c=navy:s=320x180:r=15:d=60', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000:duration=60',
    '-c:v', 'libvpx', '-deadline', 'realtime', '-b:v', '150k', '-c:a', 'libopus', '-shortest', file], { timeout: 90_000 });
}
let relay: Awaited<ReturnType<typeof startWatchRelay>>;

// Both runtimes of the journey inherit the development relay's address.
test.beforeAll(async () => {
  relay = await startWatchRelay();
  process.env.MLEARN_WATCH_TOGETHER_RELAY = relay.address;
});
test.afterAll(async () => {
  delete process.env.MLEARN_WATCH_TOGETHER_RELAY;
  await relay.close();
});

const playback = (page: Page) => page.getByLabel('Local video player', { exact: true })
  .evaluate((video: HTMLVideoElement) => ({ paused: video.paused, seconds: video.currentTime }));
const panel = (page: Page) => page.getByTestId('watch-together');

// PLAN M18 Review: two peers seek/pause/reconnect, inspect/capture during playback, and keep
// individual learning state and source availability. Each peer has its own runtime, profile and
// copy of the video; the relay carries room playback only.
test('M18 two learners watch together with their own copies, through pause, seek, reconnect and capture @watch @inspector @material @home @m18', async ({ page, nativeCore, browser }, info) => {
  test.setTimeout(300_000);
  page.setDefaultTimeout(20_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-m18-'));
  const guest = await startRuntimeBrowserQa({ profile: `.mlearn/m18/profiles/guest-${randomUUID()}` });
  const context = await browser.newContext({ viewport: { width: 1080, height: 900 } });
  const peer = await context.newPage();
  peer.setDefaultTimeout(20_000);
  const peerErrors: string[] = [];
  peer.on('pageerror', error => peerErrors.push(`pageerror: ${error.message}`));
  peer.on('console', message => {
    if (message.type() === 'error' && !(message.text().startsWith('Failed to load resource')
      && message.location().url === `${guest.url}/invoke`)) peerErrors.push(message.text());
  });
  try {
    await attachNativeCore(peer, guest);
    await installPackage(page);
    await installPackage(peer);
    // The guest's explanations go to their own runtime's local conversation provider fixture.
    const guestClient = createRuntimeClient({ commandId: randomUUID, execute: request => guest.invoke('runtime_execute', { request }) });
    const provider = await guestClient.conversationProvider();
    await guestClient.saveConversationProvider(guestClient.prepareConversationProvider(provider.revision, `${guest.url}/v1`, 'fixture-local'));
    const subtitles = path.join(directory, 'Harbour.srt');
    await writeFile(subtitles, '1\n00:00:00,000 --> 00:10:00,000\ncat dog book house\n');
    const hostVideo = path.join(directory, 'Harbour.webm');
    await createVideo(hostVideo);
    const hosted = await execute(nativeCore, { type: 'open_source', path: hostVideo, packageId: 'org.mlearn.english' });
    await execute(nativeCore, { type: 'attach_subtitles', sourceId: hosted.window.source.id, path: subtitles });

    // The host opens a room from the video's own menu; the room code is the only thing to share.
    await page.goto(`/watch?id=${hosted.window.source.id}`);
    await expect(page.getByTestId('subtitle-window').getByText('cat', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'More', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Watch together', exact: true }).click();
    await expect(panel(page).getByTestId('watch-together-people')).toHaveText('Only you so far');
    const code = await panel(page).getByTestId('watch-together-code').innerText();
    expect(code).toMatch(/^[A-Z0-9]{6}$/);

    // A guest without the video joins: the room never offers the host's media.
    await peer.goto('/watch');
    await peer.getByRole('textbox', { name: 'Room code', exact: true }).fill(code.toLowerCase());
    await peer.getByRole('button', { name: 'Join room', exact: true }).click();
    await expect(peer.getByTestId('watch-together-unavailable')).toHaveText(/“Harbour” isn’t in your library/);
    await expect(panel(page).getByTestId('watch-together-people')).toHaveText('2 watching');
    await peer.screenshot({ path: info.outputPath('m18-guest-without-copy.png') });

    // A different video is not the room's source, whatever its name.
    const otherVideo = path.join(directory, 'Harbour copy.webm');
    await copyFile(hostVideo, otherVideo);
    await appendFile(otherVideo, 'different content');
    await execute(guest, { type: 'open_source', path: otherVideo, packageId: 'org.mlearn.english' });
    const stillMissing = await execute(guest, { type: 'watch_together', command: { action: 'state' } });
    expect(stillMissing.session).toMatchObject({ roomCode: code, localSourceId: null, hosting: false });
    await expect(peer.getByRole('button', { name: 'Watch “Harbour”', exact: true })).toHaveCount(0);
    await expect(peer.getByTestId('watch-together-unavailable')).toBeVisible();

    // The guest's own copy of the same content becomes the room's source for them.
    const guestVideo = path.join(directory, 'My harbour.webm');
    await copyFile(hostVideo, guestVideo);
    const own = await execute(guest, { type: 'open_source', path: guestVideo, packageId: 'org.mlearn.english' });
    expect(own.window.source.id).toBe(hosted.window.source.id);
    await execute(guest, { type: 'attach_subtitles', sourceId: own.window.source.id, path: subtitles });
    await peer.getByRole('button', { name: 'Watch “Harbour”', exact: true }).click();
    await expect(peer.getByTestId('subtitle-window').getByText('cat', { exact: true })).toBeVisible();
    await expect(panel(peer).getByTestId('watch-together-people')).toHaveText('2 watching');

    // Play and pause follow across peers.
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect.poll(async () => (await playback(peer)).paused, { timeout: 15_000 }).toBe(false);
    await expect.poll(async () => (await playback(peer)).seconds, { timeout: 15_000 }).toBeGreaterThan(0.5);
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    const paused = await playback(page);
    expect(paused.paused).toBe(true);
    await expect.poll(async () => {
      const state = await playback(peer);
      return state.paused && Math.abs(state.seconds - paused.seconds) < 1;
    }, { timeout: 15_000 }).toBe(true);

    // A guest's seek moves the room.
    await peer.getByRole('slider', { name: 'Playback position', exact: true }).fill('20');
    await expect.poll(async () => Math.abs((await playback(page)).seconds - 20), { timeout: 15_000 }).toBeLessThan(1);
    expect((await playback(page)).paused).toBe(true);

    // The relay drops out; both peers say so, then resume the same room and keep following.
    relay.interrupt();
    await expect(panel(page).getByText('Reconnecting…', { exact: true })).toBeVisible();
    await expect(panel(peer).getByText('Reconnecting…', { exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('m18-reconnecting.png') });
    relay.restore();
    await expect(panel(page).getByText('Reconnecting…', { exact: true })).toHaveCount(0, { timeout: 30_000 });
    await expect(panel(peer).getByText('Reconnecting…', { exact: true })).toHaveCount(0, { timeout: 30_000 });
    await expect(panel(page).getByTestId('watch-together-people')).toHaveText('2 watching');
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect.poll(async () => (await playback(peer)).paused, { timeout: 15_000 }).toBe(false);

    // The guest inspects and captures during shared playback: only their own player waits.
    await peer.getByTestId('subtitle-window').getByText('cat', { exact: true }).click();
    const inspector = peer.getByTestId('inspector-panel');
    await expect(inspector).toBeVisible();
    expect((await playback(peer)).paused).toBe(true);
    const before = (await playback(page)).seconds;
    await expect.poll(async () => (await playback(page)).seconds, { timeout: 15_000 }).toBeGreaterThan(before + 1);
    expect((await playback(page)).paused).toBe(false);
    await inspector.getByRole('button', { name: 'Capture cat', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'Open saved cat: revision 1', exact: true })).toBeVisible();
    await peer.screenshot({ path: info.outputPath('m18-guest-capture.png') });

    // Explain from the same Inspector opens the existing explanation conversation, anchored to the
    // watched cue; the guest's player keeps waiting while the room plays on.
    const explained = peer.waitForResponse(response => {
      if (response.url() !== `${guest.url}/invoke` || response.request().method() !== 'POST') return false;
      const payload = response.request().postDataJSON();
      return typeof payload.args?.request === 'string' && JSON.parse(payload.args.request).command?.action === 'explain';
    });
    await inspector.getByRole('button', { name: 'Explain', exact: true }).click();
    const explanation = peer.getByRole('dialog', { name: 'Explain selected text', exact: true });
    await expect(explanation.getByText('Children walked home.', { exact: true }).first()).toBeVisible({ timeout: 30_000 });
    const generation = JSON.parse((await (await explained).json()).value).result.generation;
    const waiting = await playback(peer);
    expect(waiting.paused).toBe(true);
    const roomDuring = (await playback(page)).seconds;
    await expect.poll(async () => (await playback(page)).seconds, { timeout: 15_000 }).toBeGreaterThan(roomDuring + 0.5);
    await peer.screenshot({ path: info.outputPath('m18-guest-explain.png') });
    const asked = await execute(guest, { type: 'conversation', command: { action: 'read_messages',
      conversationId: generation.conversationId, before: null, query: '' } });
    const question = asked.result.page.items.find((message: { id: string }) => message.id === generation.userMessageId);
    expect(question.sources).toHaveLength(1);
    expect(question.sources[0]).toMatchObject({ sourceId: own.window.source.id, text: 'cat dog book house',
      locator: { kind: 'video', selectionStart: 0, selectionEnd: 3 } });
    expect(Math.abs(question.sources[0].locator.positionMs - waiting.seconds * 1000)).toBeLessThan(1500);
    await explanation.getByRole('button', { name: 'Close', exact: true }).click();
    await expect(explanation).toHaveCount(0);
    await closeInspector(peer);
    // Closing the Inspector catches the guest up with the room instead of holding it back.
    await expect.poll(async () => {
      const [mine, room] = await Promise.all([playback(peer), playback(page)]);
      return !mine.paused && Math.abs(mine.seconds - room.seconds) < 1.5;
    }, { timeout: 15_000 }).toBe(true);

    // Learning state stays with each learner.
    const query = { after: null, query: '', sourceId: hosted.window.source.id, includeExcluded: true };
    const guestMaterial = await execute(guest, { type: 'materials', query });
    const hostMaterial = await execute(nativeCore, { type: 'materials', query });
    expect(guestMaterial.page.items.map((item: { content: { phrase: string } }) => item.content.phrase)).toEqual(['cat']);
    expect(hostMaterial.page.items).toEqual([]);

    // Leaving is explicit and visible to the others.
    await panel(peer).getByRole('button', { name: 'Leave room', exact: true }).click();
    await expect(panel(peer)).toHaveCount(0);
    await expect(panel(page).getByTestId('watch-together-people')).toHaveText('Only you so far');
    await page.screenshot({ path: info.outputPath('m18-host-after-leave.png') });
    expect(peerErrors, 'guest renderer console errors').toEqual([]);
  } finally {
    await context.close();
    await guest.close();
    await rm(directory, { recursive: true, force: true });
  }
});
