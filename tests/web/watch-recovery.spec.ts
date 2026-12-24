/// <reference types="node" />
import { mkdtemp, rename, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Locator, Page, Route } from '@playwright/test';
import { test, expect, attachNativeCore, installPackage, execute, createVideo, type NativeCore } from './journeys/fixture';
import { closeInspector } from './inspector-knowledge';

const packageId = 'org.mlearn.english';
const playback = (page: Page) => page.getByLabel('Local video player', { exact: true })
  .evaluate((video: HTMLVideoElement) => ({ paused: video.paused, seconds: video.currentTime }));

async function watched(page: Page, nativeCore: NativeCore, directory: string, cue = 'cat dog book house') {
  await installPackage(page);
  const video = path.join(directory, 'Harbour.webm');
  const subtitles = path.join(directory, 'Harbour.srt');
  await createVideo(video);
  await writeFile(subtitles, `1\n00:00:00,000 --> 00:10:00,000\n${cue}\n`);
  const opened = await execute(nativeCore, { type: 'open_source', path: video, packageId });
  const attached = await execute(nativeCore, { type: 'attach_subtitles', sourceId: opened.window.source.id, path: subtitles });
  // The runtime keeps its own copy of attached subtitles; that copy is what a resume reads.
  return { sourceId: opened.window.source.id as string, video, subtitles: attached.window.source.subtitlePath as string };
}

test.describe('Watch recovery and real-time inspection', () => {
  let directory = '';
  test.beforeEach(async () => { directory = await mkdtemp(path.join(tmpdir(), 'mlearn-watch-recovery-')); });
  test.afterEach(async () => { await rm(directory, { recursive: true, force: true }); });

  // Learner QA M18: inspecting or capturing paused the player (and a watch-together guest drifted from the room).
  test('inspecting, capturing and playback options never pause playback @watch @inspector @material', async ({ page, nativeCore }) => {
    test.setTimeout(180_000);
    page.setDefaultTimeout(20_000);
    const { sourceId } = await watched(page, nativeCore, directory);
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    const word = page.getByTestId('subtitle-window').getByText('cat', { exact: true });
    await expect(word).toBeVisible();
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect.poll(async () => (await playback(page)).paused, { timeout: 15_000 }).toBe(false);
    const advancing = async (from: number) => {
      const state = await playback(page);
      return !state.paused && state.seconds > from + 1;
    };

    await word.click();
    const inspector = page.getByTestId('inspector-panel');
    await expect(inspector).toBeVisible();
    let from = (await playback(page)).seconds;
    await expect.poll(() => advancing(from), { timeout: 15_000 }).toBe(true);
    await inspector.getByRole('button', { name: 'Capture cat', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'mLearn card', exact: true })).toBeVisible();
    from = (await playback(page)).seconds;
    await expect.poll(() => advancing(from), { timeout: 15_000 }).toBe(true);
    await closeInspector(page);

    // Playback options sit beside the video they configure, and opening them keeps it playing.
    await page.getByRole('button', { name: 'More', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Playback options', exact: true }).click();
    const options = page.getByRole('dialog', { name: 'Playback and subtitles', exact: true });
    await expect(options).toBeVisible();
    from = (await playback(page)).seconds;
    await expect.poll(() => advancing(from), { timeout: 15_000 }).toBe(true);
    const [panel, video] = await Promise.all([options.boundingBox(),
      page.getByLabel('Local video player', { exact: true }).boundingBox()]);
    if (!panel || !video) throw new Error('Playback options or the player is not laid out');
    expect(video.x + video.width).toBeLessThanOrEqual(panel.x + 1);

    // An offset beyond the runtime's limit names the limit and keeps the saved value.
    const offset = options.getByRole('textbox', { name: 'Subtitle offset in milliseconds', exact: true });
    await offset.fill('99999999');
    await options.getByRole('button', { name: 'Apply subtitle offset', exact: true }).click();
    await expect(options.getByText('Use an offset within 24 hours.', { exact: true })).toBeVisible();
    await expect(offset).toHaveValue('0');
  });

  // Critic r1 Watch: at 390 the desktop control bar wrapped into two rows and its sliders were 12 px and 32 px tall.
  test('a narrow window keeps the control bar in one row with touch-sized sliders @watch', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    const { sourceId } = await watched(page, nativeCore, directory);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    await expect(page.getByRole('button', { name: 'Play', exact: true })).toBeEnabled();
    const controls = page.getByTestId('media-controls');
    const centres = await controls.getByRole('button').evaluateAll(buttons => buttons
      .map(button => button.getBoundingClientRect()).filter(box => box.height > 0)
      .map(box => box.top + box.height / 2));
    expect(centres.length).toBeGreaterThan(3);
    expect(Math.max(...centres) - Math.min(...centres)).toBeLessThanOrEqual(2);
    const sliders = await controls.getByRole('slider').all();
    expect(sliders.length).toBeGreaterThan(0);
    for (const slider of sliders) expect((await slider.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(44);
  });

  // Learner QA f1 BUG A: a removed package left only a Retry that could never succeed.
  test('a video whose language package was removed leads to installing it @watch @settings', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    const { sourceId } = await watched(page, nativeCore, directory);
    expect(await execute(nativeCore, { type: 'remove_package', pluginId: packageId })).toMatchObject({ type: 'package_removed' });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    const notice = page.getByTestId('watch-package-missing');
    await expect(notice.getByText('This video’s language package isn’t installed.', { exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Retry analysis', exact: true })).toHaveCount(0);
    // The notice sits above the picture, not over it: the player makes room in the frame after the notice is drawn.
    await expect.poll(async () => {
      const [box, video] = await Promise.all([notice.boundingBox(),
        page.getByLabel('Local video player', { exact: true }).boundingBox()]);
      if (!box || !video) throw new Error('The notice or the player is not laid out');
      return box.y + box.height - video.y;
    }).toBeLessThanOrEqual(1);
    await notice.getByRole('button', { name: 'Get language packages', exact: true }).click();
    await expect(page).toHaveURL(/\/settings\?section=languages$/);
  });

  // Critic r1 / learner QA f1: a missing video offered "Reselect subtitles" and lost its title.
  test('a missing video keeps its title and offers to reselect the video @watch @home', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    const { sourceId, video } = await watched(page, nativeCore, directory);
    await rename(video, `${video}.moved`);
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    await expect(page.getByRole('alert').first()).toBeVisible();
    await expect(page.getByTestId('watch-source-title')).toHaveText('Harbour');
    await expect(page.getByRole('button', { name: 'Reselect subtitles', exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: 'Reselect video', exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`/watch\\?packageId=${packageId.replaceAll('.', '\\.')}$`));
  });

  // E2E audit 2026-12-22: a missing subtitle file was reported as an unopenable video with only Reselect video.
  test('missing subtitles lead to reselecting them and the video resumes at its place @watch', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    const { sourceId, subtitles } = await watched(page, nativeCore, directory);
    await execute(nativeCore, { type: 'save_position', sourceId, positionMs: 12_000, durationMs: 60_000 });
    await rename(subtitles, `${subtitles}.moved`);
    const replacement = path.join(directory, 'Harbour again.srt');
    await writeFile(replacement, '1\n00:00:00,000 --> 00:10:00,000\nbird tree book house\n');
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    const notice = page.getByRole('alert').filter({ hasText: 'subtitles' });
    await expect(notice.getByText('This video’s subtitles are missing or changed, and your place is kept.', { exact: true })).toBeVisible();
    await expect(page.getByTestId('watch-source-title')).toHaveText('Harbour');
    await expect(page.getByRole('button', { name: 'Retry source', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Reselect video', exact: true })).toHaveCount(0);
    // The desktop file picker is the only host step this harness lacks; it answers with the new file.
    await page.route('**/invoke', route => route.request().postDataJSON()?.command === 'pick_local_file'
      ? route.fulfill({ json: { value: replacement } }) : route.fallback());
    await page.getByRole('button', { name: 'Reselect subtitles', exact: true }).click();
    await expect(page.getByTestId('subtitle-window').getByText('bird', { exact: true })).toBeVisible();
    await expect(page.getByRole('alert').filter({ hasText: 'subtitles' })).toHaveCount(0);
    const player = page.getByLabel('Local video player', { exact: true });
    await expect.poll(() => player.evaluate((video: HTMLVideoElement) => Math.round(video.currentTime))).toBe(12);
  });

  // Critic r2 Watch: over a cue with no dictionary words the translator showed nothing at all.
  test('the live word translator says when a line has no words to look up @watch', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    const { sourceId } = await watched(page, nativeCore, directory, 'zzkq vrrp');
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    await expect(page.getByTestId('subtitle-window').getByTestId('annotated-text')).toBeVisible();
    await page.getByRole('button', { name: 'More', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Live word translator', exact: true }).click();
    const overlay = page.getByTestId('live-word-cards');
    await expect(overlay.getByText('No words to look up in this line.', { exact: true })).toBeVisible();
  });

  // Critic r2 Watch: a failed position save pushed the picture and subtitle down mid-inspection.
  test('a failed position save leaves the picture and subtitle in place @watch @inspector', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    const { sourceId } = await watched(page, nativeCore, directory);
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    const word = page.getByTestId('subtitle-window').getByText('cat', { exact: true });
    await expect(word).toBeVisible();
    const player = page.getByLabel('Local video player', { exact: true });
    await expect.poll(() => player.evaluate((video: HTMLVideoElement) => video.duration > 0)).toBe(true);
    const subtitle = page.getByTestId('subtitle-window');
    const [videoBefore, subtitleBefore] = await Promise.all([player.boundingBox(), subtitle.boundingBox()]);
    await page.route('**/invoke', route => route.request().postData()?.includes('save_position')
      ? route.abort('internetdisconnected') : route.continue());
    await word.click();
    await expect(page.getByText('Your place in this video wasn’t saved.', { exact: true })).toBeVisible();
    const [videoAfter, subtitleAfter] = await Promise.all([player.boundingBox(), subtitle.boundingBox()]);
    expect(videoAfter).toEqual(videoBefore);
    expect(subtitleAfter).toEqual(subtitleBefore);
  });

  // Critic r3 Watch: one outage gave four sentences, and two of them pushed the picture down.
  test('a runtime lost while seeking shows one notice, leaves the picture in place and recovers @watch @inspector', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    const { sourceId } = await watched(page, nativeCore, directory);
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    await page.getByTestId('subtitle-window').getByText('cat', { exact: true }).click();
    await expect(page.getByTestId('inspector-panel').getByRole('button', { name: 'Capture cat', exact: true })).toBeVisible();
    const player = page.getByLabel('Local video player', { exact: true });
    await expect.poll(() => player.evaluate((video: HTMLVideoElement) => video.duration > 0)).toBe(true);
    const before = await player.boundingBox();
    const offline = (route: Route) => route.abort('internetdisconnected');
    await page.route('**/invoke', offline);
    const lost = ['source_window', 'begin_bounded_read', 'save_position', 'snapshot'].map(type =>
      page.waitForEvent('requestfailed', request => request.postData()?.includes(type) ?? false));
    await player.evaluate((video: HTMLVideoElement) => { video.currentTime = 5; });
    await Promise.all(lost);
    // An open Inspector hides the page behind it from the accessibility tree, so the notices are read from the DOM.
    const notices = page.locator('[role="alert"]');
    await expect(notices).toHaveText(['Subtitles for this moment couldn’t be loaded.']);
    expect(await player.boundingBox()).toEqual(before);
    await page.unroute('**/invoke', offline);
    await page.keyboard.press('Escape');
    const saved = page.waitForResponse(response => response.request().postData()?.includes('save_position') ?? false);
    await page.getByRole('button', { name: 'Retry', exact: true }).click();
    expect((await saved).ok()).toBe(true);
    await expect(notices).toHaveCount(0);
    await expect(page.getByTestId('subtitle-window').getByRole('button', { name: /^cat/ })).toBeVisible();
  });

  // Critic r3 Watch: the footer lost Flashcard after a failed lookup, and Inspect was off without a reason.
  test('a failed lookup keeps the footer whole and says why its actions are off @watch @inspector', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(20_000);
    const { sourceId } = await watched(page, nativeCore, directory);
    const inspector = page.getByTestId('inspector-panel');
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 844 });
      await failedLookup(page, sourceId);
      const actions = ['Known', 'Flashcard', 'Explain', 'More actions'].map(name => inspector.getByRole('button', { name, exact: true }));
      const places = await Promise.all(actions.map(async action => (await action.boundingBox())?.x ?? NaN));
      expect(places).toEqual([...places].sort((left, right) => left - right));
      for (const name of ['Known', 'Flashcard', 'Inspect']) {
        const control = inspector.getByRole('button', { name, exact: true });
        await expect(control).toBeDisabled();
        await control.hover();
        await expectReason(page, name);
        await page.mouse.move(2, 2);
        await expect(page.getByTestId('tooltip')).toHaveCount(0);
      }
    }
    await page.unrouteAll({ behavior: 'wait' });
    await attachNativeCore(page, nativeCore);
    await inspector.getByRole('button', { name: 'Retry lookup', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'Capture cat', exact: true })).toBeEnabled();
    await expect(inspector.getByRole('button', { name: 'Inspect', exact: true })).toBeEnabled();
  });

  test.describe('on a touch screen', () => {
    test.use({ hasTouch: true });
    test('touching a switched-off action says why @watch @inspector', async ({ page, nativeCore }) => {
      test.setTimeout(120_000);
      page.setDefaultTimeout(20_000);
      const { sourceId } = await watched(page, nativeCore, directory);
      await page.setViewportSize({ width: 390, height: 844 });
      const inspector = await failedLookup(page, sourceId);
      for (const name of ['Known', 'Flashcard', 'Inspect']) {
        const box = await inspector.getByRole('button', { name, exact: true }).boundingBox();
        if (!box) throw new Error(`${name} is not laid out`);
        await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
        await expectReason(page, name);
      }
    });

    // faults.md, Weaknesses: the word lost its mark as soon as the page was raised for the drawer.
    test('the looked-up word stays marked while the page is raised for the drawer @watch @inspector', async ({ page, nativeCore }) => {
      test.setTimeout(120_000);
      page.setDefaultTimeout(20_000);
      const { sourceId } = await watched(page, nativeCore, directory);
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
      const word = page.getByTestId('subtitle-window').locator('button', { hasText: /^cat$/ });
      await expect(word).toBeVisible();
      const fill = async () => {
        await word.evaluate(node => Promise.all(node.getAnimations().map(animation => animation.finished)));
        return word.evaluate(node => getComputedStyle(node).backgroundColor);
      };
      const rest = await fill();
      const before = await word.boundingBox();
      if (!before) throw new Error('The word is not laid out');
      await word.tap();
      await expect(page.getByTestId('inspector-panel').getByRole('button', { name: 'Known', exact: true })).toBeEnabled();
      await expect.poll(async () => (await word.boundingBox())?.y ?? before.y, 'the page is raised').toBeLessThan(before.y - 5);
      expect.soft(await fill(), 'the mark on the raised page').not.toBe(rest);
      // The subtitle itself is in view above the drawer, so the drawer does not say it again.
      await expect(page.getByTestId('inspector-panel').getByText('cat dog book house', { exact: true })).toHaveCount(0);
    });
  });
});

/** Whether a hint is the topmost thing where it is drawn; it lets the pointer through, so that is lifted to ask. */
const onTop = (hint: Locator) => hint.evaluate(node => {
  node.style.setProperty('pointer-events', 'auto', 'important');
  const { x, y, width, height } = node.getBoundingClientRect();
  return [0.1, 0.5, 0.9].every(part => node.contains(document.elementFromPoint(x + width * part, y + height / 2)));
});

/** The reason shows on top, and leaves free the line that is looked up and the way out of the failure. */
async function expectReason(page: Page, name: string) {
  const hint = page.getByTestId('tooltip');
  await expect(hint).toHaveText(`${name}This entry couldn’t be looked up.`);
  await expect.poll(() => onTop(hint), `${name}: the reason is visible`).toBe(true);
  const inspector = page.getByTestId('inspector-panel');
  const covered = async () => {
    const box = await hint.boundingBox();
    if (!box) return ['the hint is not laid out'];
    const kept = { subtitle: page.getByTestId('subtitle-window'), 'source line in the panel': inspector.getByText('cat dog book house', { exact: true }),
      'Retry lookup': inspector.getByRole('button', { name: 'Retry lookup', exact: true }) };
    const names: string[] = [];
    for (const [label, target] of Object.entries(kept)) {
      const other = await target.count() ? await target.boundingBox() : null;
      if (other && box.x < other.x + other.width && other.x < box.x + box.width
        && box.y < other.y + other.height && other.y < box.y + box.height) names.push(label);
    }
    return names;
  };
  await expect.poll(covered, `${name} at ${page.viewportSize()?.width}: what its reason covers`).toEqual([]);
}

async function failedLookup(page: Page, sourceId: string) {
  await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
  const word = page.getByTestId('subtitle-window').getByText('cat', { exact: true });
  await expect(word).toBeVisible();
  await page.route('**/invoke', route => route.request().postData()?.includes('look_up')
    ? route.abort('internetdisconnected') : route.fallback());
  await word.click();
  const inspector = page.getByTestId('inspector-panel');
  await expect(inspector.getByRole('button', { name: 'Retry lookup', exact: true })).toBeVisible();
  return inspector;
}
