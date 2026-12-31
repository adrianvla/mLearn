/// <reference types="node" />
import { test as base, expect, type Page, type Route } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';

type NativeCore = Awaited<ReturnType<typeof startRuntimeBrowserQa>>;
export const test = base.extend<{ nativeCore: NativeCore; replyText: string | undefined }>({
  /** What the provider answers, if not its own short sentence. */
  replyText: [undefined, { option: true }],
  nativeCore: async ({ page, replyText }, use, info) => {
    const native = await startRuntimeBrowserQa({
      profile: `.mlearn/m03-m07/m07-messenger/browser-${randomUUID()}`, responseText: replyText,
    });
    try {
      await attachRuntimeBrowserQa(page, native.url);
      await use(native);
    } finally {
      await info.attach('native-transport-final.json', {
        body: JSON.stringify({ profile: native.profile, nativePid: native.pid, activity: native.metadata() }, null, 2),
        contentType: 'application/json',
      });
      await native.close();
    }
  },
});

type NativeRequest = { readonly type: string; readonly command?: { readonly action?: string; readonly query?: string } };
/** Loses the native requests `wanted` names, as a dropped connection does, until the returned function restores them. */
export async function loseRequests(page: Page, native: Pick<NativeCore, 'url'>, wanted: (request: NativeRequest) => boolean) {
  const lose = async (route: Route) => {
    const request = route.request().postDataJSON()?.args?.request;
    if (typeof request === 'string' && wanted(JSON.parse(request))) await route.abort('failed');
    else await route.fallback();
  };
  await page.route(`${native.url}/invoke`, lose);
  return () => page.unroute(`${native.url}/invoke`, lose);
}

/** Reads the provider settings as a profile without a provider has them, until settings are saved. The runtime never
 * stores empty ones, and a reply to explain needs a provider first. */
export async function withoutProvider(page: Page, native: Pick<NativeCore, 'url'>) {
  let saved = false;
  await page.route(`${native.url}/invoke`, async route => {
    const request = route.request().postDataJSON()?.args?.request;
    const action = typeof request === 'string' ? JSON.parse(request).command?.action : null;
    if (action === 'save_provider_settings') saved = true;
    if (action !== 'read_provider_settings' || saved) { await route.fallback(); return; }
    const response = await route.fetch();
    const reply = JSON.parse((await response.json()).value);
    Object.assign(reply.result.settings, { endpoint: '', model: '' });
    await route.fulfill({ response, json: { value: JSON.stringify(reply) } });
  });
}

/** Normal user actions; no native content/SQLite state is mocked or injected. */
export async function openNativeConversation(page: Page, native: NativeCore, name = 'Coach', { withProvider = true } = {}) {
  await page.goto('/');
  await page.getByRole('button', { name: 'Get language packages', exact: true }).click();
  await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
  await page.getByRole('button', { name: /^Install .*English/ }).click();
  await expect(page.getByLabel(/^English.* installed$/)).toBeVisible();
  await page.goto('/');
  await page.getByRole('button', { name: 'Conversation', exact: true }).click();
  await page.getByRole('button', { name: 'Contacts', exact: true }).click();
  await page.getByRole('button', { name: 'New contact', exact: true }).click();
  const person = page.getByRole('dialog', { name: 'New contact', exact: true });
  await person.getByRole('textbox', { name: 'Name', exact: true }).fill(name);
  await person.getByRole('textbox', { name: 'Description', exact: true }).fill('Give a short reply in English.');
  await person.getByRole('button', { name: 'Save contact', exact: true }).click();
  await expect(person).toBeHidden();
  await page.getByRole('button', { name: 'Message', exact: true }).click();
  await page.getByRole('button', { name: 'Open conversation', exact: true }).click();
  await page.getByRole('button', { name: 'Chats', exact: true }).click();
  if (!withProvider) return;
  await page.getByRole('button', { name: 'Conversation actions', exact: true }).click();
  await page.getByRole('button', { name: 'Provider', exact: true }).click();
  const provider = page.getByRole('dialog', { name: 'Conversation provider', exact: true });
  await provider.getByRole('textbox', { name: 'Chat completions endpoint', exact: true }).fill(`${native.url}/v1`);
  await provider.getByRole('textbox', { name: 'Model', exact: true }).fill('fixture-local');
  const savedProvider = page.waitForResponse(response => {
    if (response.url() !== `${native.url}/invoke` || response.request().method() !== 'POST') return false;
    const payload = response.request().postDataJSON();
    return typeof payload.args?.request === 'string'
      && JSON.parse(payload.args.request).command?.action === 'save_provider_settings';
  });
  await provider.getByRole('button', { name: 'Save endpoint and model', exact: true }).click();
  const saved = await (await savedProvider).json();
  expect(JSON.parse(saved.value)).toMatchObject({
    type: 'conversation', result: { kind: 'provider_settings', settings: {
      endpoint: `${native.url}/v1`, model: 'fixture-local',
    } },
  });
  await expect(provider.getByRole('button', { name: 'Save endpoint and model', exact: true })).toBeEnabled();
  await provider.getByRole('button', { name: 'Close', exact: true }).click();
  await page.getByRole('button', { name: 'Conversation actions', exact: true }).click();
}
