/// <reference types="node" />
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { expect, installPackage, execute, createVideo, type NativeCore } from './journeys/fixture';

export const packageId = 'org.mlearn.english';
export const player = (page: Page) => page.getByLabel('Local video player', { exact: true });
export const line = (page: Page) => page.getByTestId('subtitle-window');
export const nearbyWords = (page: Page) => page.getByTestId('nearby-words').getByRole('button', { name: / · / });

export async function box(target: Locator) {
  const found = await target.boundingBox();
  if (!found) throw new Error('The control is not laid out');
  return found;
}
/** Two subtitles: the first until second 20, the second after it. */
export async function film(page: Page, nativeCore: NativeCore, directory: string, colour?: string, second = 'book house bird') {
  await installPackage(page);
  const video = path.join(directory, 'Harbour.webm');
  const subtitles = path.join(directory, 'Harbour.srt');
  await createVideo(video, colour);
  await writeFile(subtitles, `1\n00:00:00,000 --> 00:00:20,000\ncat dog tree\n\n2\n00:00:20,000 --> 00:01:00,000\n${second}\n`);
  const opened = await execute(nativeCore, { type: 'open_source', path: video, packageId });
  await execute(nativeCore, { type: 'attach_subtitles', sourceId: opened.window.source.id, path: subtitles });
  return opened.window.source.id as string;
}
export async function open(page: Page, sourceId: string) {
  await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
  await expect(line(page).getByRole('button', { name: /^cat: / })).toBeVisible();
  await expect.poll(() => player(page).evaluate((video: HTMLVideoElement) => video.duration > 0)).toBe(true);
}
export const seek = (page: Page, seconds: number) =>
  player(page).evaluate((video: HTMLVideoElement, to) => { video.currentTime = to; }, seconds);
