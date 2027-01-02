/// <reference types="node" />
import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { initialTheme } from '../../packages/theme/src/theme';

// Preserve the actual native response, rather than inventing its transport shape.
const nativeModelTest: unknown = JSON.parse(readFileSync(join(__dirname, '../fixtures/ocr/native-model-test.json'), 'utf8'));
declare global { interface Window {
  __ocrModelNative: { complete?: () => void; installed: boolean; calls: string[] };
} }
async function start(page: Page, offline = false) {
  await page.addInitScript(({ theme, offline, modelTest }) => {
    const state: Window['__ocrModelNative'] = { installed: offline, calls: [] };
    let status: null | { command: { commandId: string; packageId: string }; phase: string;
      downloadedBytes: number; totalBytes: number; failure: { kind: string } | null } = null;
    let rejectInstall: ((cause: Error) => void) | undefined;
    let identity = 0;
    let count = 0;
    let waiting: (() => void)[] = [];
    const tell = () => { count++; for (const answer of waiting) answer(); waiting = []; };
    const label = 'Native detector and recognizer';
    const response = () => ({ type: 'package_install_status', status });
    Object.assign(window, {
      isTauri: true, __MLEARN_MEDIA_BASE__: 'http://127.0.0.1/fixture-media/', __ocrModelNative: state,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: () => 1, unregisterCallback: () => {},
        invoke: async (command: string, args: Record<string, unknown>) => {
          state.calls.push(command);
          if (command === 'plugin:event|listen') return 1;
          if (command === 'window_material_active') return false;
          if (command === 'ocr_models') return { models: [{
            profile: { id: 'profile', label, target: 'macos-aarch64',
              runtime: { byteLength: 875274349 }, models: { byteLength: 453587427 } },
            profileRevision: 'a'.repeat(64), installed: state.installed,
            installedRevision: state.installed ? 'a'.repeat(64) : null,
          }], catalogReason: offline ? { kind: 'bug', number: 4 } : null, installation: response() };
          if (command === 'ocr_model_install_status') return response();
          if (command === 'install_ocr_model') {
            status = { command: { commandId: `install-${++identity}`, packageId: 'profile' }, phase: 'downloading',
              downloadedBytes: 800000000, totalBytes: 1328861776, failure: null };
            tell();
            return new Promise<null>((resolve, reject) => {
              rejectInstall = reject;
              state.complete = () => {
                state.installed = true;
                if (!status) throw new Error('No admitted model installation');
                status.phase = 'succeeded'; status.downloadedBytes = status.totalBytes;
                tell();
                resolve(null);
              };
            });
          }
          if (command === 'cancel_ocr_model_install') {
            if (!status || !rejectInstall) throw new Error('No native install to cancel');
            status.phase = 'cancelled'; status.failure = { kind: 'cancelled' };
            tell();
            rejectInstall(new Error('Installation cancelled'));
            return response();
          }
          if (command === 'remove_ocr_model') { state.installed = false; return null; }
          if (command === 'test_ocr_model') return modelTest;
          if (command !== 'runtime_execute') throw new Error(`Unexpected native action ${command}`);
          const request = JSON.parse(String(args.request));
          if (request.type === 'snapshot') return JSON.stringify({ type: 'snapshot', snapshot: {
            protocolVersion: 1, revision: 1, theme, installedPackages: [], 
            codePolicy: 'desktop-downloaded', catalogConfigured: true, packageIssues: [],
          } });
          if (request.type === 'next_change') {
            if (request.after === count) await new Promise<void>(resolve => { waiting.push(resolve); });
            return JSON.stringify({ type: 'change', topic: request.topic, count });
          }
          if (request.type === 'current_package_install') return JSON.stringify({ type: 'package_install_status', status: null });
          throw new Error(`Unexpected runtime action ${request.type}`);
        },
      },
    });
  }, { theme: initialTheme, offline, modelTest: nativeModelTest });
  await page.goto('/settings?section=components');
  await expect(page.getByText('OCR models', { exact: true })).toBeVisible();
  await expect(page.getByText('Text recognition model', { exact: true }).first()).toBeVisible();
}

for (const viewport of [{ name: 'desktop', width: 1280, height: 900 }, { name: 'narrow', width: 390, height: 844 }]) {
test(`native OCR models install, cancel, test and remove through their genuine host owner on ${viewport.name} @ocr @settings`, async ({ page }, testInfo) => {
  await page.setViewportSize(viewport);
  await start(page);
  const install = page.getByRole('button', { name: 'Install model: Install Text recognition model', exact: true });
  await install.click();
  await expect(page.getByRole('progressbar', { name: 'Model installation', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Cancel OCR model installation', exact: true }).click();
  await expect(page.getByText('Cancelled', { exact: true })).toBeVisible();
  await expect(install).toBeEnabled();
  await install.click();
  await expect(page.getByRole('progressbar', { name: 'Model installation', exact: true })).toBeVisible();
  await page.evaluate(() => {
    if (!window.__ocrModelNative.complete) throw new Error('Native installation was not admitted');
    window.__ocrModelNative.complete();
  });
  await expect(page.getByRole('button', { name: 'Test model: Test Text recognition model', exact: true })).toBeVisible();
  // Engine diagnostics are a Developer-mode surface; the recognized text is not.
  // Narrow Settings switch sections with one selector beside the search field.
  const openSection = async (name: string) => {
    if (viewport.width >= 700) return page.getByRole('button', { name, exact: true }).click();
    await page.getByRole('combobox', { name: /^Settings section/ }).click();
    await page.getByRole('option', { name, exact: true }).click();
  };
  await openSection('General');
  await page.getByRole('switch', { name: 'Developer Mode', exact: true }).click();
  await openSection('Components');
  await page.getByRole('button', { name: 'Test model: Test Native detector and recognizer', exact: true }).click();
  await expect(page.getByText('3 detected regions · 845.2719 ms engine work', { exact: true })).toBeVisible();
  await expect(page.getByText('日本語を読む', { exact: true })).toBeVisible();
  const removal = await page.getByRole('button', { name: 'Remove model: Remove Native detector and recognizer', exact: true }).boundingBox();
  expect(removal).not.toBeNull();
  expect(removal!.x + removal!.width).toBeLessThanOrEqual(viewport.width);
  await page.screenshot({ path: testInfo.outputPath('native-model-settings.png') });
  await page.getByRole('button', { name: 'Remove model: Remove Native detector and recognizer', exact: true }).click();
  await page.getByRole('button', { name: 'Remove model resources', exact: true }).click();
  // Developer mode is on here, so the row names the engine again.
  await expect(page.getByRole('button', { name: 'Install model: Install Native detector and recognizer', exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.__ocrModelNative.installed)).toBe(false);
});
}

test('installed native OCR models stay usable when catalog discovery fails offline @ocr @settings', async ({ page }) => {
  await start(page, true);
  const offline = page.getByRole('alert');
  await expect(offline).toContainText('New models can’t be downloaded right now. Installed models still work.');
  await page.getByRole('button', { name: 'Details', exact: true }).click();
  await expect(page.getByText('Failure 4. The log has more under this number.', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Test model: Test Text recognition model', exact: true }).click();
  await expect(page.getByText('日本語を読む', { exact: true })).toBeVisible();
});
