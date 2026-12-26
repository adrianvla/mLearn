import { randomUUID } from 'node:crypto';
import { copyFile, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import path from 'node:path';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../../apps/client/src/features/material/content';
import { test, expect, anHourLater, installPackage, execute } from './fixture';
import { closeInspector } from '../inspector-knowledge';

/** One second of a quiet 440 Hz tone as 8 kHz mono 16-bit PCM WAV. */
function tone(): Buffer {
  const samples = 8000, data = Buffer.alloc(samples * 2);
  for (let index = 0; index < samples; index++)
    data.writeInt16LE(Math.round(Math.sin(2 * Math.PI * 440 * index / 8000) * 6000), index * 2);
  const header = Buffer.alloc(44);
  header.write('RIFF', 0); header.writeUInt32LE(36 + data.length, 4); header.write('WAVE', 8);
  header.write('fmt ', 12); header.writeUInt32LE(16, 16); header.writeUInt16LE(1, 20); header.writeUInt16LE(1, 22);
  header.writeUInt32LE(8000, 24); header.writeUInt32LE(16000, 28); header.writeUInt16LE(2, 32); header.writeUInt16LE(16, 34);
  header.write('data', 36); header.writeUInt32LE(data.length, 40);
  return Buffer.concat([header, data]);
}

// PLAN M04 Review (audio probe): Material with authored audio bound to its phrase is reviewed as a
// listening encounter on the real runtime; where its recording cannot be read, recovery stays plain.
test('M04 authored audio probe is presented as a listening encounter in Review @review @material @home', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(20_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-m04-audio-'));
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  try {
    await installPackage(page);
    const packageId = 'org.mlearn.english';
    const recording = path.join(directory, 'harbour.wav');
    await writeFile(recording, tone());
    const saved = await client.createMaterial({
      ...client.prepareMaterial({ ...emptyMaterial(packageId), phrase: 'harbour', meaning: 'a sheltered port' }),
      mediaImports: [{ path: recording, kind: 'audio', name: 'harbour.wav', segment: null,
        audioBinding: { packageId, targetId: null, phrase: 'harbour' } }],
    });
    expect(saved.status).toBe('saved');
    const stored = (await client.materials({ after: null, query: 'harbour', sourceId: null, includeExcluded: true })).items;
    expect(stored.flatMap(item => item.content.attachments.map(attachment => attachment.audioBinding?.phrase ?? null)))
      .toEqual(['harbour']);
    let readable = false;
    await page.route('**/invoke', route => !readable && route.request().postData()?.includes('authored_media_uri')
      ? route.abort('internetdisconnected') : route.fallback());
    const review = async () => {
      const earlier = (await client.reviewSessions()).map(session => session.id);
      await page.goto('/');
      await page.getByTestId('home-open-review').click();
      await page.getByRole('button', { name: 'Session size', exact: true }).click();
      await page.getByRole('textbox', { name: 'Finite Review limit', exact: true }).fill('3');
      await page.getByRole('button', { name: 'Start finite Review', exact: true }).click();
      await expect(page.getByTestId('review-cue')).toBeVisible();
      const started = (await client.reviewSessions()).find(session => !earlier.includes(session.id));
      if (!started) throw new Error('No Review session was admitted');
      return started;
    };
    let session = await review();
    const seen: string[] = [];
    // The card is equally new in each of its three directions, so any of them can come first.
    for (let turn = 0; turn < 2 && session.encounter?.direction !== 'audio'; turn++) {
      const direction = session.encounter?.direction;
      seen.push(direction ?? 'nothing');
      await page.getByRole('button', { name: 'Reveal', exact: true }).click();
      // Why an answer counts as assisted is stated in plain words, never as an internal id.
      expect(await page.locator('body').innerText()).not.toMatch(/\b(prior_disclosure|repeated_exposure)\b/);
      // Focused recall opens with per-capability ratings, so its whole-item action reads "All Fluent".
      await page.getByRole('button', { name: /^(All )?Fluent$/ }).first().click();
      // The next encounter is admitted asynchronously, so wait for it or for the end of the session.
      const { id } = session;
      await expect.poll(async () => {
        session = await client.reviewSession(id);
        return session.completed === 1 && (session.encounter !== null || session.total === 1);
      }, { timeout: 20_000 }).toBe(true);
      // The written word and its meaning say nothing about the sound, so listening may follow.
      // From the meaning, the answer showed every direction, so Review ends and asks an hour later.
      expect(session.encounter?.direction ?? 'nothing').toBe(direction === 'written' ? 'audio' : 'nothing');
      if (session.encounter) break;
      await anHourLater(nativeCore, 'answer/1');
      session = await review();
    }
    expect(session.encounter?.direction, `presented before: ${seen.join(', ')}`).toBe('audio');
    expect(session.encounter?.requiredMedia).not.toBeNull();
    await expect(page.getByText('Authored audio', { exact: true })).toBeVisible();
    // A recording that cannot be read is one plain sentence with Retry; raw detail stays behind Details.
    // Actual playback is checked in the native desktop app.
    await expect(page.getByText('This audio couldn’t be played.', { exact: true })).toBeVisible();
    const retry = page.getByRole('button', { name: 'Retry audio', exact: true });
    await expect(retry).toBeVisible();
    expect(await page.locator('body').innerText()).not.toMatch(/unsupported-media|HTTP|Failed to fetch|MEDIA_ERR/);
    readable = true;
    await retry.click();
    await expect(page.getByRole('button', { name: 'Stop audio', exact: true })).toBeVisible();
    await expect(page.getByText('This audio couldn’t be played.', { exact: true })).toHaveCount(0);
    await page.screenshot({ path: info.outputPath('m04-audio-probe.png') });
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

// PLAN M04 Review: use material captured in M03; rate mixed capabilities, Undo/correct, force a
// recoverable write failure, retry/restart, resume the exact revealed state, and return to the
// original video.
test('M04 Review with mixed ratings, correction, failed write recovery, restart and source return @review @material @watch @home @corpus', async ({ page, nativeCore }, info) => {
  test.setTimeout(420_000);
  page.setDefaultTimeout(20_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-m04-'));
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  try {
    const video = path.join(directory, 'Rival.webm');
    await copyFile(path.join(homedir(), 'mlearn-test-corpus', 'HERO_-_Blender_Open_Movie-full_movie.webm'), video);
    await writeFile(path.join(directory, 'Rival.srt'), '1\n00:00:00,000 --> 00:00:30,000\n昨日(きのう)の俺(おれ)と同じだと思うなよ！\n');
    await installPackage(page, /Japanese/);
    const opened = await execute(nativeCore, { type: 'open_source', path: video, packageId: 'org.mlearn.japanese' });
    await execute(nativeCore, { type: 'attach_subtitles', sourceId: opened.window.source.id, path: path.join(directory, 'Rival.srt') });
    await page.goto('/');
    await page.getByRole('button', { name: `Continue ${opened.window.source.title}`, exact: true }).click();
    const inspector = page.getByTestId('inspector-panel');
    for (const word of ['昨日', '俺']) {
      await page.getByTestId('subtitle-window').getByRole('button', { name: new RegExp(`^${word}: `) }).click();
      await inspector.getByRole('button', { name: `Capture ${word}`, exact: true }).click();
      await expect(inspector.getByRole('button', { name: 'mLearn card', exact: true })).toBeVisible();
      await closeInspector(page);
    }
    // A whole-subtitle capture starts from the cue as it reads, without authored reading notation.
    await page.getByRole('button', { name: 'More', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Capture subtitle', exact: true }).click();
    const capture = page.getByRole('dialog', { name: 'Capture source', exact: true });
    await expect(capture.getByTestId('material-phrase')).toHaveValue('昨日の俺と同じだと思うなよ！');
    // Closing with unsaved edits asks before discarding them.
    await capture.getByTestId('material-phrase').fill('昨日の俺');
    await capture.getByRole('button', { name: 'Close', exact: true }).click();
    await expect(capture.getByRole('alert').filter({ hasText: 'Save changes before leaving this Material?' })).toBeVisible();
    await capture.getByRole('button', { name: 'Discard', exact: true }).click();
    await expect(capture).toHaveCount(0);
    // A vocabulary card keeps the reading the subtitle authored for its word.
    await page.getByRole('button', { name: 'More', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Vocabulary', exact: true }).click();
    const vocabulary = page.getByRole('dialog', { name: 'Vocabulary', exact: true });
    await expect(vocabulary.getByRole('button', { name: /^昨日: / }).first()).toContainText('きのう');
    await page.keyboard.press('Escape');
    await expect(vocabulary).toHaveCount(0);

    await page.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(page.getByTestId('home-open-review')).toBeVisible();
    await anHourLater(nativeCore);
    await page.goto('/');
    await page.getByTestId('home-open-review').click();
    await page.getByRole('button', { name: 'Session size', exact: true }).click();
    await page.getByRole('textbox', { name: 'Finite Review limit', exact: true }).fill('2');
    await page.getByRole('button', { name: 'Start finite Review', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Sessions', exact: true })).toBeVisible();
    const [started] = await client.reviewSessions();
    if (!started) throw new Error('No Review session was admitted');
    await expect(page.getByTestId('review-cue')).toBeVisible();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();

    // Mixed capabilities: the first capability is missed, the others are fluent; the save
    // fails once in transport and Retry resubmits the same answer, recorded once.
    let failed = false;
    await page.route(`${nativeCore.url}/invoke`, async route => {
      const body = route.request().postDataJSON();
      const request = typeof body.args?.request === 'string' ? JSON.parse(body.args.request) : null;
      if (!failed && request?.type === 'review' && request.command?.kind === 'submit') {
        failed = true;
        await route.abort('failed');
        return;
      }
      await route.continue();
    });
    // Both directions of a new card are equally good, so chance decides which one is asked. From the
    // meaning, the ratings of the capabilities are open from the start.
    if (started.encounter?.direction === 'written') await page.getByRole('button', { name: 'Adjust', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Close Adjust', exact: true })).toBeVisible();
    const capabilities = await page.getByRole('button', { name: /: Missed$/ }).evaluateAll(nodes =>
      nodes.map(node => (node.getAttribute('aria-label') ?? '').replace(/: Missed$/, '')));
    expect(capabilities.length).toBeGreaterThan(1);
    await page.getByRole('button', { name: `${capabilities[0]}: Missed`, exact: true }).click();
    await page.screenshot({ path: info.outputPath('m04-adjust.png') });
    for (const capability of capabilities.slice(1))
      await page.getByRole('button', { name: `${capability}: Fluent`, exact: true }).click();
    await expect(page.getByRole('button', { name: 'Retry Review save', exact: true })).toBeVisible();
    expect(failed).toBe(true);
    await page.screenshot({ path: info.outputPath('m04-save-failed.png') });
    await page.getByRole('button', { name: 'Retry Review save', exact: true }).click();
    await page.unroute(`${nativeCore.url}/invoke`);
    await expect.poll(async () => (await client.reviewSession(started.id)).completed).toBe(1);

    // Undo returns to the rated item and takes nothing away; the correction replaces, not doubles, the response.
    const correcting = page.getByRole('button', { name: /^Keep / });
    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    await expect(correcting).toBeVisible();
    expect((await client.reviewSession(started.id)).completed).toBe(1);
    await expect(page.getByTestId('review-answer')).toBeVisible();
    await page.getByRole('button', { name: /^(All )?Fluent$/ }).click();
    await expect(correcting).toHaveCount(0);
    expect((await client.reviewSession(started.id)).completed).toBe(1);

    // Reveal the second item, restart the native owner and resume the exact revealed state.
    await expect(page.getByTestId('review-cue')).toBeVisible();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    const revealed = (await client.reviewSession(started.id)).encounter;
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
    await nativeCore.crashRestart();
    await page.reload();
    await page.getByRole('button', { name: 'Resume', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    expect((await client.reviewSession(started.id)).encounter).toEqual(revealed);

    // Return to the original video occurrence of the reviewed item.
    await page.getByRole('button', { name: 'Return to source', exact: true }).click();
    await expect(page).toHaveURL(/\/watch/);
    await expect(page.getByTestId('subtitle-window')).toContainText('昨日');
    await page.screenshot({ path: info.outputPath('m04-returned.png') });
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
