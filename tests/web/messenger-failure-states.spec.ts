/// <reference types="node" />
import { expect } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { test, loseRequests, openNativeConversation, withoutProvider } from './messenger-native-fixture';

const failedReply = 'This reply couldn’t be generated.';

test('sending with no provider names the missing provider and opens its setup in place @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Is anyone there?');
  await composer.press('Enter');
  await expect(page.getByText('No AI provider is set up.', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Retry action', exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Set up provider', exact: true }).click();
  const provider = page.getByRole('dialog', { name: 'Conversation provider', exact: true });
  await provider.getByRole('textbox', { name: 'Chat completions endpoint', exact: true }).fill(`${nativeCore.url}/v1`);
  await provider.getByRole('textbox', { name: 'Model', exact: true }).fill('fixture-local');
  await provider.getByRole('button', { name: 'Save endpoint and model', exact: true }).click();
  await expect(provider.getByRole('button', { name: 'Save endpoint and model', exact: true })).toBeEnabled();
  await expect(provider.getByRole('alert')).toHaveCount(0);
  await provider.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(page.getByText('No AI provider is set up.', { exact: true })).toHaveCount(0);
  await expect(composer).toHaveValue('Is anyone there?');
  await composer.press('Enter');
  await expect(page.getByTestId('conversation-history').getByText('Children walked home.', { exact: true })).toBeVisible();
  expect(nativeCore.metadata().providerRequests).toBe(1);
});

test('a failed reply offers Retry beside it after reopening and leaves no empty reply once retried @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  nativeCore.providerMode('fail');
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Will this reply arrive?');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByText(failedReply, { exact: true })).toBeVisible();
  await expect(history.getByRole('button', { name: 'Retry response', exact: true })).toBeVisible();
  await page.reload();
  await page.getByRole('button', { name: 'Coach', exact: true }).click();
  await expect(history.getByText(failedReply, { exact: true })).toBeVisible();
  nativeCore.providerMode('complete');
  await history.getByRole('button', { name: 'Retry response', exact: true }).click();
  await expect(history.getByText('Children walked home.', { exact: true })).toBeVisible();
  await expect(history.getByRole('button', { name: 'Retry response', exact: true })).toHaveCount(0);
  await expect(history.getByText(failedReply, { exact: true })).toHaveCount(0);
  // One reply remains: the failed attempt it replaced leaves no empty bubble behind.
  await expect(history.getByText('Coach', { exact: true })).toHaveCount(1);
});

for (const width of [1280, 390]) {
test(`a failed reply keeps its sentence and Retry in view when the words cannot be analyzed either, at ${width}px @messenger`, async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('How was your walk?');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByRole('button', { name: 'Show analysis', exact: true })).toBeEnabled();
  nativeCore.providerMode('fail');
  await expect(composer).toHaveValue('');
  await composer.fill('Will this reply arrive?');
  await composer.press('Enter');
  await expect(history.getByText(failedReply, { exact: true })).toBeVisible();
  // The analysis fails after the history was drawn, so its notice takes room from messages already in view.
  let refuse = () => {};
  const refused = new Promise<void>(resolve => { refuse = resolve; });
  await page.route(`${nativeCore.url}/invoke`, async route => {
    const request = route.request().postDataJSON()?.args?.request;
    if (typeof request !== 'string' || JSON.parse(request).command?.action !== 'analyze_visible_messages') { await route.fallback(); return; }
    await refused;
    await route.abort('failed');
  });
  // Lower than the messages are tall, as a longer conversation is on any screen.
  await page.setViewportSize({ width, height: 520 });
  await page.goto('/messenger');
  await page.getByRole('button', { name: 'Coach', exact: true }).click();
  const sentence = history.getByText(failedReply, { exact: true });
  const retry = history.getByRole('button', { name: 'Retry response', exact: true });
  await expect(retry).toBeInViewport({ ratio: 1 });
  refuse();
  await expect(page.getByText('Words in these messages couldn’t be analyzed.', { exact: true })).toBeVisible();
  await expect(sentence).toBeInViewport({ ratio: 1 });
  await expect(retry).toBeInViewport({ ratio: 1 });
  await page.unrouteAll({ behavior: 'wait' });
});
}

test('on a phone the way back is in the header and the message field has the full width @messenger', async ({ page, nativeCore, browser }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const context = await browser.newContext({ baseURL: new URL(page.url()).origin, viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    const phone = await context.newPage();
    await attachRuntimeBrowserQa(phone, nativeCore.url);
    await phone.goto('/messenger');
    await phone.getByRole('button', { name: 'Coach', exact: true }).click();
    const back = phone.getByRole('button', { name: 'Chats and contacts', exact: true });
    await expect(back).toHaveCount(1);
    const [button, history, field] = await Promise.all([back.boundingBox(),
      phone.getByTestId('conversation-history').boundingBox(),
      phone.getByRole('textbox', { name: 'Message', exact: true }).boundingBox()]);
    expect(button!.y + button!.height).toBeLessThanOrEqual(history!.y);
    expect(Math.min(button!.width, button!.height)).toBeGreaterThanOrEqual(44);
    // Send stands inside the field, at its right end.
    expect(field!.x).toBeLessThan(40);
    await back.click();
    await expect(phone.getByRole('button', { name: 'New Thread', exact: true })).toBeVisible();
  } finally { await context.close(); }
});

test('reopening a long conversation lands on the latest reply and keeps a new send in view @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  for (let index = 0; index < 8; index++) {
    await composer.fill(`History question ${index}`);
    await composer.press('Enter');
    await expect(page.getByText(`History question ${index}`, { exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Show analysis', exact: true }).last()).toBeEnabled();
    await expect(composer).toHaveValue('');
  }
  await page.reload();
  await page.getByRole('button', { name: 'Coach', exact: true }).click();
  await expect(page.getByText('History question 7', { exact: true })).toBeInViewport();
  await expect(page.getByRole('button', { name: 'Latest', exact: true })).toHaveCount(0);
  nativeCore.providerMode('fail');
  await composer.fill('One more question');
  await composer.press('Enter');
  await expect(page.getByText('One more question', { exact: true })).toBeInViewport();
  await expect(page.getByText(failedReply, { exact: true })).toBeInViewport();
});

test('a failed copy says so inside the message dialog, offers no futile retry and leaves the history untouched @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Copy me, please.');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByText('Children walked home.', { exact: true })).toBeVisible();
  await page.route(`${nativeCore.url}/invoke`, async route => {
    if (route.request().postDataJSON()?.command === 'copy_text') await route.abort('failed');
    else await route.continue();
  });
  const meta = history.getByRole('button', { name: 'Show analysis', exact: true }).first();
  const before = await meta.boundingBox();
  await history.getByRole('button', { name: 'Message actions', exact: true }).first().click();
  const dialog = page.getByRole('dialog', { name: 'Your message', exact: true });
  await expect(dialog.getByRole('button', { name: 'Explain', exact: true })).toBeEnabled();
  // Everything a copy could take here is the same text, so one action copies it.
  await expect(dialog.getByRole('button', { name: /^Copy/ })).toHaveCount(1);
  await dialog.getByRole('button', { name: 'Copy message', exact: true }).click();
  await expect(dialog.getByText('This message couldn’t be copied. Select its text above to copy it.', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Retry action', exact: true })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('This action didn’t finish.', { exact: true })).toHaveCount(0);
  await expect(page.getByText('This message couldn’t be copied. Select its text above to copy it.', { exact: true })).toHaveCount(0);
  expect(await meta.boundingBox()).toEqual(before);
});

test('a search with no match offers Clear search beside its message and brings the list back @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const search = page.getByTestId('conversation-search');
  await search.fill('zzzz');
  const empty = page.getByText('No matching conversations.', { exact: true });
  await expect(empty).toBeVisible();
  const clear = page.getByRole('button', { name: 'Clear search', exact: true });
  await expect(clear).toBeVisible();
  const [message, action] = await Promise.all([empty.boundingBox(), clear.boundingBox()]);
  expect((action?.y ?? 0) - ((message?.y ?? 0) + (message?.height ?? 0))).toBeLessThan(48);
  await clear.click();
  await expect(search).toHaveValue('');
  await expect(empty).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Coach', exact: true }).first()).toBeVisible();
});

test('an empty chat list offers Start a conversation beside its message at every width @messenger', async ({ page }) => {
  const backend = await startRuntimeBrowserQa({ profile: `.mlearn/m03-m07/m07-messenger/empty-${randomUUID()}` });
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto('/messenger');
      const empty = page.getByText('No conversations.', { exact: true });
      await expect(empty).toBeVisible();
      const start = page.getByRole('button', { name: 'Start a conversation', exact: true });
      await expect(start).toBeVisible();
      const [message, action] = await Promise.all([empty.boundingBox(), start.boundingBox()]);
      expect(Math.abs((action?.x ?? 0) - (message?.x ?? 0))).toBeLessThan(24);
      expect((action?.y ?? 0) - ((message?.y ?? 0) + (message?.height ?? 0))).toBeLessThan(48);
    }
  } finally {
    await backend.close();
  }
});

for (const [part, sentence, lost] of [
  ['lists', 'Your conversations couldn’t be loaded.', 'list_conversations'],
  ['languages', 'Your languages couldn’t be loaded.', 'snapshot'],
] as const) {
test(`the ${part} failure offers a retry that loads the ${part}, and then goes away @messenger`, async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const restore = await loseRequests(page, nativeCore, request => request.type === lost || request.command?.action === lost);
  await page.goto('/messenger');
  const failure = page.getByText(sentence, { exact: true });
  await expect(failure).toBeVisible();
  await restore();
  await page.getByRole('button', { name: /^Retry loading/ }).click();
  await expect(failure).toHaveCount(0);
  await expect(page.getByRole('button', { name: /^Retry loading/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Coach', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'New Thread', exact: true }).click();
  await expect(page.getByRole('combobox', { name: /^Conversation language: English/ })).toBeVisible();
});
}

test('a lost search in a conversation says so in view, shows no message as a match, and recovers @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Where did they go?');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  const [question, reply] = [history.getByText('Where did they go?', { exact: true }), history.getByText('Children walked home.', { exact: true })];
  await expect(reply).toBeVisible();
  await expect(composer).toHaveValue('');
  await page.setViewportSize({ width: 1280, height: 520 });
  await page.getByRole('button', { name: 'Conversation actions', exact: true }).click();
  const searched = (request: { command?: { action?: string; query?: string } }) => request.command?.action === 'read_messages' && !!request.command.query;
  let restore = await loseRequests(page, nativeCore, searched);
  const search = page.getByRole('textbox', { name: 'Search this history', exact: true });
  await search.fill('walked');
  const failure = page.getByText('Messages matching this search couldn’t be loaded.', { exact: true });
  await expect(failure).toBeInViewport({ ratio: 1 });
  await expect(question).toHaveCount(0);
  await expect(reply).toHaveCount(0);
  await restore();
  await page.getByRole('button', { name: 'Retry search', exact: true }).click();
  await expect(reply).toBeVisible();
  await expect(question).toHaveCount(0);
  await expect(failure).toHaveCount(0);
  // The next search that works leaves nothing of the failure before it.
  restore = await loseRequests(page, nativeCore, searched);
  await search.fill('home');
  await expect(failure).toBeInViewport({ ratio: 1 });
  await restore();
  await search.fill('zebra');
  await expect(page.getByText('No messages in this view.', { exact: true })).toBeVisible();
  await expect(failure).toHaveCount(0);
});

test('people that cannot be loaded keep their name above a reply, and a retry brings them back @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Where did they go?');
  await composer.press('Enter');
  const history = page.getByTestId('conversation-history');
  await expect(history.getByText('Children walked home.', { exact: true })).toBeVisible();
  const failure = page.getByText('People in this conversation couldn’t be loaded.', { exact: true });
  // First only the people of this conversation are lost, then every way to learn a name but the header's.
  for (const actions of [['get_contact'], ['get_contact', 'list_contacts']]) {
    const restore = await loseRequests(page, nativeCore, request => actions.includes(request.command?.action ?? ''));
    await page.goto('/messenger');
    if (actions.length === 1) await page.getByRole('button', { name: 'Coach', exact: true }).click();
    else {
      const chat = (await createRuntimeBrowserClient(nativeCore).conversations()).items.find(item => item.title === 'Coach')!;
      await page.goto(`/messenger?id=${chat.id}`);
    }
    await expect(failure).toBeInViewport({ ratio: 1 });
    await expect(history.getByText('Children walked home.', { exact: true })).toBeVisible();
    await expect(history.getByText('Coach', { exact: true })).toBeVisible();
    await expect(history).not.toContainText(/[0-9a-f]{8}-[0-9a-f]{4}/);
    await restore();
    await page.getByRole('button', { name: 'Retry loading people', exact: true }).click();
    await expect(failure).toHaveCount(0);
  }
});

test('contacts that cannot be loaded for a new conversation come back with a retry beside their sentence @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const restore = await loseRequests(page, nativeCore, request => request.command?.action === 'list_contacts');
  await page.getByRole('button', { name: 'New Thread', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'New conversation', exact: true });
  const failure = dialog.getByText('Contacts couldn’t be loaded.', { exact: true });
  await expect(failure).toBeVisible();
  await restore();
  await dialog.getByRole('button', { name: 'Retry loading contacts', exact: true }).click();
  await expect(failure).toHaveCount(0);
  await expect(dialog.getByRole('button', { name: 'Coach', exact: true })).toBeVisible();
});

test('someone chosen for a conversation keeps their name while others are searched for @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  await openNativeConversation(page, nativeCore, 'Coach', { withProvider: false });
  const client = createRuntimeBrowserClient(nativeCore);
  // More people than one page of contacts holds, and the last of them is found by a search.
  for (let index = 0; index < 31; index++) await client.saveConversationContact(client.prepareConversationContact(
    { id: `a-${String(index).padStart(2, '0')}`, name: `Guest ${index}`, description: '', voice: '', archived: false, picture: null }));
  await client.saveConversationContact(client.prepareConversationContact(
    { id: 'z-last', name: 'Zoe', description: '', voice: '', archived: false, picture: null }));
  await page.goto('/messenger');
  await page.getByRole('button', { name: 'New Thread', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'New conversation', exact: true });
  const search = dialog.getByRole('textbox', { name: 'Search contacts', exact: true });
  await search.fill('Zoe');
  await dialog.getByRole('button', { name: 'Zoe', exact: true }).click();
  await search.fill('Guest 3');
  await expect(dialog.getByRole('button', { name: 'Guest 30', exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Remove Zoe', exact: true })).toBeVisible();
  await expect(dialog.getByText('z-last')).toHaveCount(0);
});

test('an empty contact list offers to add someone beside its message @messenger', async ({ page }) => {
  const backend = await startRuntimeBrowserQa({ profile: `.mlearn/m03-m07/m07-messenger/no-contacts-${randomUUID()}` });
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    await page.goto('/messenger');
    await page.getByRole('button', { name: 'Contacts', exact: true }).click();
    await expect(page.getByText('No contacts yet.', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Add a contact', exact: true }).click({ timeout: 5_000 });
    const person = page.getByRole('dialog', { name: 'New contact', exact: true });
    await person.getByRole('textbox', { name: 'Name', exact: true }).fill('Coach');
    await person.getByRole('button', { name: 'Save contact', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Coach', exact: true })).toBeVisible();
  } finally { await backend.close(); }
});

test('without a language the ways to start a chat say why and lead to one, and it is there on the way back @messenger', async ({ page }) => {
  test.setTimeout(90_000);
  const backend = await startRuntimeBrowserQa({ profile: `.mlearn/m03-m07/m07-messenger/no-language-${randomUUID()}` });
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    const client = createRuntimeBrowserClient(backend);
    await client.saveConversationContact(client.prepareConversationContact(
      { name: 'Coach', description: '', voice: '', archived: false, picture: null }));
    await page.goto('/messenger');
    await page.getByRole('button', { name: 'Contacts', exact: true }).click();
    const reason = 'Install a language package to start a conversation.';
    await page.getByRole('button', { name: 'Message', exact: true }).click();
    const message = page.getByRole('dialog', { name: 'Message Coach', exact: true });
    await expect(message.getByText(reason, { exact: true })).toBeVisible();
    await expect(message.getByRole('button', { name: 'Get language packages', exact: true })).toBeVisible();
    await message.getByRole('button', { name: 'Close', exact: true }).click();
    await page.getByRole('button', { name: 'Chats', exact: true }).click();
    await page.getByRole('button', { name: 'New Thread', exact: true }).click();
    const thread = page.getByRole('dialog', { name: 'New conversation', exact: true });
    await expect(thread.getByText(reason, { exact: true })).toBeVisible();
    await thread.getByRole('button', { name: 'Get language packages', exact: true }).click();
    await expect(page).toHaveURL(/\/settings\?section=languages/);
    await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
    await page.getByRole('button', { name: /^Install .*English/ }).click();
    await expect(page.getByLabel(/^English.* installed$/)).toBeVisible();
    await page.goBack();
    await page.getByRole('button', { name: 'New Thread', exact: true }).click();
    await expect(thread.getByRole('combobox', { name: /^Conversation language: English/ })).toBeVisible();
    await expect(thread.getByText(reason, { exact: true })).toHaveCount(0);
  } finally { await backend.close(); }
});

test('Set up provider beside Explain opens the provider in place, and the conversation is still there afterwards @messenger @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Where did they go?');
  await composer.press('Enter');
  const analysis = page.getByRole('button', { name: 'Show analysis', exact: true }).last();
  await expect(analysis).toBeEnabled();
  await analysis.click();
  await withoutProvider(page, nativeCore);
  const provider = page.getByRole('dialog', { name: 'Conversation provider', exact: true });
  const history = page.getByTestId('conversation-history');

  await page.getByRole('button', { name: 'Message actions', exact: true }).last().click();
  const message = page.getByRole('dialog', { name: 'Message', exact: true });
  await message.getByRole('button', { name: 'Explain', exact: true }).click();
  await message.getByRole('button', { name: 'Set up provider', exact: true }).click();
  await expect(provider).toBeVisible();
  await provider.getByRole('button', { name: 'Close', exact: true }).click();
  await message.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(history.getByText('Where did they go?', { exact: true })).toBeVisible();

  await page.getByRole('button', { name: 'Children: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  await inspector.getByRole('button', { name: 'Explain', exact: true }).click();
  await inspector.getByRole('button', { name: 'Set up provider', exact: true }).click();
  await provider.getByRole('textbox', { name: 'Chat completions endpoint', exact: true }).fill(`${nativeCore.url}/v1`);
  await provider.getByRole('textbox', { name: 'Model', exact: true }).fill('fixture-local');
  await provider.getByRole('button', { name: 'Save endpoint and model', exact: true }).click();
  // Once there is a provider, nothing asks for one any more.
  await expect(page.getByText('Explanations need a text provider, and none is set up.', { exact: true })).toHaveCount(0);
  await provider.getByRole('button', { name: 'Close', exact: true }).click();
  await inspector.getByRole('button', { name: 'Explain', exact: true }).click();
  await expect(page.getByTestId('explanation-panel')).toBeVisible();
  await expect(history.getByText('Where did they go?', { exact: true })).toBeVisible();
});

test('the explanation beside a conversation leaves the message field and Send free, also while the field grows @messenger @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Where did they go?');
  await composer.press('Enter');
  const analysis = page.getByRole('button', { name: 'Show analysis', exact: true }).last();
  await expect(analysis).toBeEnabled();
  await analysis.click();
  const panel = page.getByTestId('explanation-panel');
  const word = page.getByRole('button', { name: 'Children: untracked', exact: true });
  const apart = async () => {
    const [shown, ...free] = await Promise.all([panel, word, composer, page.getByRole('button', { name: 'Send', exact: true })].map(item => item.boundingBox()));
    return free.map(box => shown!.x + shown!.width <= box!.x || box!.x + box!.width <= shown!.x
      || shown!.y + shown!.height <= box!.y || box!.y + box!.height <= shown!.y);
  };
  for (const width of [1100, 1280, 1440, 1728]) {
    await page.setViewportSize({ width, height: 900 });
    await word.click();
    await page.getByTestId('inspector-panel').getByRole('button', { name: 'Explain', exact: true }).click();
    await expect(panel.getByText('Generated on this device', { exact: true })).toBeVisible();
    await expect.poll(apart, { message: `${width}px` }).toEqual([true, true, true]);
    await composer.fill(Array.from({ length: 6 }, (_, line) => `Line ${line}`).join('\n'));
    await expect.poll(apart, { message: `${width}px, six lines` }).toEqual([true, true, true]);
    await composer.fill('');
    await panel.getByRole('button', { name: 'Close Explanation', exact: true }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('inspector-panel')).toHaveCount(0);
  }
});

test('on a phone the explanation, its word and the message field are all free, and it gives way to a long reply @messenger @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  await openNativeConversation(page, nativeCore);
  await page.setViewportSize({ width: 390, height: 844 });
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  for (let turn = 1; turn <= 4; turn += 1) {
    await composer.fill('Where did they go?');
    await composer.press('Enter');
    await expect(page.getByRole('button', { name: 'Show analysis', exact: true })).toHaveCount(turn);
    await expect(composer).toBeEnabled();
  }
  const word = page.getByRole('button', { name: 'Children: untracked', exact: true }), panel = page.getByTestId('explanation-panel');
  const send = page.getByRole('button', { name: 'Send', exact: true }), history = page.getByTestId('conversation-history');
  const line = panel.getByRole('button', { name: 'AI Explanation - Children', exact: true });
  const free = async () => {
    const [shown, room, inspected, ...others] = await Promise.all([panel, history, word, composer, send].map(item => item.boundingBox()));
    const { height } = page.viewportSize()!;
    const clear = (box: typeof shown) => shown!.y + shown!.height <= box!.y || box!.y + box!.height <= shown!.y;
    return [inspected!.y >= room!.y && inspected!.y + inspected!.height <= room!.y + room!.height && clear(inspected),
      ...others.map(box => box!.y + box!.height <= height && clear(box))];
  };
  // How much of the first part stands between the heading and the footer.
  const readable = async () => {
    const [part, body] = await Promise.all([panel.getByTestId('explanation-translation'), panel.getByTestId('explanation-body')].map(item => item.boundingBox()));
    return part && body ? Math.min(part.y + part.height, body.y + body.height) - Math.max(part.y, body.y) : 0;
  };
  const lines = (count: number) => Array.from({ length: count }, (_, at) => `Line ${at}`).join('\n');
  // A click of the test would scroll the chat by itself; a finger does not.
  const press = async (control: typeof word) => {
    const box = (await control.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  };
  const analyses = page.getByRole('button', { name: /^(Show|Hide) analysis$/ });
  for (const [message, up] of [[3, 0], [2, 150]] as const) {
    if (up) {
      const room = (await history.boundingBox())!;
      await page.mouse.move(room.x + room.width / 2, room.y + room.height / 2);
      await page.mouse.wheel(0, -up);
      await expect(page.getByRole('button', { name: 'Latest', exact: true })).toBeVisible();
    }
    await expect(analyses.nth(message)).toBeEnabled();
    await press(analyses.nth(message));
    await expect(word).toHaveCount(1);
    await expect.poll(async () => { const at = await word.boundingBox(); return at?.y === (await word.boundingBox())?.y; }).toBe(true);
    await press(word);
    await page.getByTestId('inspector-panel').getByRole('button', { name: 'Explain', exact: true }).click();
    await expect(panel.getByText('Generated on this device', { exact: true })).toBeVisible();
    await expect.poll(free, `message ${message}, nothing written yet`).toEqual([true, true, true]);
    // The keyboard takes the lower part of the window; the learner writes while it is open.
    for (const height of [844, 508]) {
      await page.setViewportSize({ width: 390, height });
      for (const count of [0, 1, 5]) {
        const at = `message ${message}, ${count} lines, window ${height} high`;
        await composer.fill(lines(count));
        await expect(composer).toBeFocused();
        await expect.poll(free, at).toEqual([true, true, true]);
        if (height === 844) await expect.poll(readable, at).toBeGreaterThanOrEqual(64);
      }
    }
    await expect(line).toHaveAttribute('aria-expanded', 'false');
    expect((await panel.boundingBox())!.height).toBeLessThanOrEqual(64);
    await line.click();
    await expect(line).toHaveCount(0);
    await expect.poll(readable, 'brought back').toBeGreaterThanOrEqual(64);
    await expect(composer).toHaveValue(lines(5));
    await panel.getByRole('button', { name: 'Close Explanation', exact: true }).click();
    await expect(panel).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('inspector-panel')).toHaveCount(0);
    await composer.fill('');
    await page.setViewportSize({ width: 390, height: 844 });
    // The list is laid out anew after the keyboard; the key does not depend on where the button is meanwhile.
    await analyses.nth(message).press('Enter');
    await expect(word).toHaveCount(0);
  }
});

test.describe('with a reply of several lines', () => {
  test.use({ replyText: 'Children walked home along the shore, because the last train had already left. They were tired but happy, and nobody spoke until the old bridge.' });
  test('while the learner writes with the keyboard open, the header, the explained word and the field are free, whichever line the word is in @messenger @inspector', async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    await openNativeConversation(page, nativeCore);
    await page.setViewportSize({ width: 390, height: 844 });
    const composer = page.getByRole('textbox', { name: 'Message', exact: true }), panel = page.getByTestId('explanation-panel');
    await composer.fill('Where did they go?');
    await composer.press('Enter');
    const analysis = page.getByRole('button', { name: 'Show analysis', exact: true });
    await expect(analysis).toBeEnabled();
    await analysis.click();
    const header = ['Chats and contacts', 'Call', 'Conversation actions'].map(name => page.getByRole('button', { name, exact: true }));
    for (const text of ['shore', 'tired', 'bridge']) {
      const word = page.getByRole('button', { name: new RegExp(`^${text}: `) });
      await word.click();
      await page.getByTestId('inspector-panel').getByRole('button', { name: 'Explain', exact: true }).click();
      await expect(panel.getByText('Generated on this device', { exact: true })).toBeVisible();
      await page.setViewportSize({ width: 390, height: 508 });
      for (const count of [0, 1, 3, 5, 1]) {
        await composer.fill(Array.from({ length: count }, (_, at) => `Line ${at}`).join('\n'));
        await expect(composer).toBeFocused();
        await expect.poll(async () => {
          const [shown, room, inspected, ...others] = await Promise.all([panel, page.getByTestId('conversation-history'), word, composer, ...header].map(item => item.boundingBox()));
          const covered = [inspected, ...others].filter(box => shown!.y < box!.y + box!.height && box!.y < shown!.y + shown!.height).length;
          return { covered, isWhole: inspected!.y >= room!.y && inspected!.y + inspected!.height <= room!.y + room!.height };
        }, `${text}, ${count} lines`).toEqual({ covered: 0, isWhole: true });
      }
      await composer.fill('');
      await page.setViewportSize({ width: 390, height: 844 });
      await panel.getByRole('button', { name: 'Close Explanation', exact: true }).click();
      await page.keyboard.press('Escape');
      await expect(page.getByTestId('inspector-panel')).toHaveCount(0);
    }
  });
});

test('an explanation goes with its word when a longer reply pushes the messages up, and stays while the learner scrolls @messenger @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1280, height: 700 });
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true }), history = page.getByTestId('conversation-history');
  for (let turn = 1; turn <= 5; turn += 1) {
    await composer.fill('Where did they go?');
    await composer.press('Enter');
    await expect(page.getByRole('button', { name: 'Show analysis', exact: true })).toHaveCount(turn);
    await expect(composer).toBeEnabled();
  }
  await page.getByRole('button', { name: 'Show analysis', exact: true }).last().click();
  const word = page.getByRole('button', { name: 'Children: untracked', exact: true }), panel = page.getByTestId('explanation-panel');
  for (const width of [1280, 1440, 1728]) {
    await page.setViewportSize({ width, height: 700 });
    await word.click();
    await page.getByTestId('inspector-panel').getByRole('button', { name: 'Explain', exact: true }).click();
    await expect(panel.getByText('Generated on this device', { exact: true })).toBeVisible();
    const before = (await word.boundingBox())!.y;
    await composer.fill(Array.from({ length: 5 }, (_, line) => `Line ${line}`).join('\n'));
    await expect.poll(async () => before - (await word.boundingBox())!.y, { message: `${width}px: the messages move up` }).toBeGreaterThan(40);
    await expect.poll(async () => {
      const [shown, ...free] = await Promise.all([panel, word, composer].map(item => item.boundingBox()));
      return free.map(box => shown!.x + shown!.width <= box!.x || box!.x + box!.width <= shown!.x
        || shown!.y + shown!.height <= box!.y || box!.y + box!.height <= shown!.y);
    }, { message: `${width}px: word and field stay free` }).toEqual([true, true]);
    const placed = await panel.boundingBox(), at = (await word.boundingBox())!.y, room = (await history.boundingBox())!;
    await page.mouse.move(room.x + room.width - 8, room.y + 8);
    await page.mouse.wheel(0, -80);
    await expect.poll(async () => (await word.boundingBox())!.y - at).toBeGreaterThan(20);
    // "Latest" makes the area of the field taller, which is no longer reply either.
    await expect(page.getByRole('button', { name: 'Latest', exact: true })).toBeVisible();
    expect(await panel.boundingBox()).toEqual(placed);
    await page.mouse.wheel(0, 400);
    await expect(page.getByRole('button', { name: 'Latest', exact: true })).toHaveCount(0);
    await composer.fill('');
    await panel.getByRole('button', { name: 'Close Explanation', exact: true }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('inspector-panel')).toHaveCount(0);
  }
});
