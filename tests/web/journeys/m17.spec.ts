import { randomUUID } from 'node:crypto';
import path from 'node:path';
import type { Page } from '@playwright/test';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { emptyMaterial } from '../../../apps/client/src/features/material/content';
import { startRuntimeBrowserQa } from '../../../tools/runtime-browser-qa.mjs';
import { startSyncRelay } from '../../../tools/sync-relay.mjs';
import { test, expect, anHourLater, installPackage, attachNativeCore, type NativeCore } from './fixture';
import { closeInspector, fromList } from '../inspector-knowledge';
import { testedLink } from '../words';
import { candidatesOf } from '@mlearn/runtime-client';

const packageId = 'org.mlearn.english';

async function pairWithPin(host: Page, guest: Page, hostClient: RuntimeClient, capture?: string) {
  await host.goto('/settings?section=devices');
  await guest.goto('/settings?section=devices');
  await host.getByRole('button', { name: 'Show pairing PIN', exact: true }).click();
  const pin = await host.getByTestId('device-pin').innerText();
  expect(pin).toMatch(/^\d{8}$/);
  const { address, port } = await hostClient.devices({ kind: 'status' });
  await expect(host.getByText(address ?? '', { exact: true })).toBeVisible();
  if (capture) await host.screenshot({ path: capture });
  await guest.getByLabel('Address and port', { exact: true }).fill(`127.0.0.1:${port}`);
  await guest.getByLabel('Pairing PIN', { exact: true }).fill(pin);
  await guest.getByRole('button', { name: 'Pair and sync', exact: true }).click();
  await expect(guest.getByText(/^Last sync /)).toBeVisible();
  // The host follows its open invitation until the other device completes it.
  await expect(host.getByTestId('device-pin')).toHaveCount(0);
}

async function syncNow(host: RuntimeClient, guest: RuntimeClient) {
  const [hostPeer] = (await host.devices({ kind: 'status' })).peers;
  const [guestPeer] = (await guest.devices({ kind: 'status' })).peers;
  const { port } = await host.devices({ kind: 'receive', peer: hostPeer.id });
  await guest.devices({ kind: 'connect', peer: guestPeer.id, address: `127.0.0.1:${port}`, pin: null });
  await expect.poll(async () => (await host.devices({ kind: 'status' })).port).toBeNull();
  expect((await host.devices({ kind: 'status' })).failed).toBe(false);
}

// PLAN M17 Review: an answer given on one device counts on the other, while an unfinished session stays
// where it was started; Material created on the second device reaches the first through the relay;
// concurrent offline edits reconcile without double admission or resurrection; a previously unpaired
// device reconnects; a book missing on a device gets an explicit Locate or Skip prompt instead of a blank task.
test('M17 pair devices, share Review answers, relay Material, reconcile offline edits @settings @review @material @knowledge @reader @m17', async ({ page, browser, nativeCore }, info) => {
  test.setTimeout(300_000);
  page.setDefaultTimeout(20_000);
  const guest = await startRuntimeBrowserQa({ profile: `.mlearn/m17/profiles/${randomUUID()}` });
  const relay = await startSyncRelay();
  const phone = await browser.newPage({ viewport: { width: 390, height: 844 } });
  phone.setDefaultTimeout(20_000);
  const phoneErrors: string[] = [];
  phone.on('pageerror', error => phoneErrors.push(error.message));
  phone.on('console', message => {
    if (message.type() === 'error' && !(message.text().startsWith('Failed to load resource')
      && message.location().url === `${guest.url}/invoke`)) phoneErrors.push(message.text());
  });
  try {
    await attachNativeCore(phone, guest);
    await installPackage(page);
    await installPackage(phone);
    const a = createRuntimeBrowserClient(nativeCore);
    const b = createRuntimeBrowserClient(guest);

    // Desktop: capture from a book, start Review, reveal, then pause.
    const book = await a.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), packageId);
    await page.goto(`/reader?id=${book.source.id}`);
    const inspector = page.getByTestId('inspector-panel');
    await page.getByTestId('reader-document-ready').getByRole('button', { name: /^Children: / }).first().click();
    await inspector.getByRole('button', { name: 'Save Children', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'mLearn', exact: true })).toBeVisible();
    await closeInspector(page);
    await page.goto('/');
    await expect(page.getByTestId('home-open-review')).toBeVisible();
    await anHourLater(nativeCore);
    await page.goto('/');
    await page.getByTestId('home-open-review').click();
    await page.getByRole('button', { name: 'Session size', exact: true }).click();
    await page.getByRole('textbox', { name: 'Number of questions', exact: true }).fill('1');
    await page.getByRole('button', { name: 'Start with this many', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Sessions', exact: true })).toBeVisible();
    if (!(await a.reviewSessions())[0]?.encounter) await page.getByRole('button', { name: 'Next', exact: true }).click();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Resume', exact: true })).toBeVisible();
    const [paused] = await a.reviewSessions();
    expect(paused.state).toBe('paused');

    // What the desktop showed is known on the phone too, so the phone reviews it an hour later.
    await anHourLater(nativeCore);
    // First pairing carries the Material to the phone; the unfinished session stays on the desktop.
    await pairWithPin(page, phone, a, info.outputPath('devices-pin-desktop.png'));
    await page.screenshot({ path: info.outputPath('devices-desktop.png') });
    await phone.screenshot({ path: info.outputPath('devices-phone.png') });
    expect(await b.reviewSessions()).toEqual([]);

    // Phone: review the same Material; its book is not on this device.
    const started = (await b.review(b.prepareReviewStart({ kind: 'finite', limit: 1 }))).session;
    await phone.goto(`/review?sessionId=${started.id}`);
    if (!started.encounter) await phone.getByRole('button', { name: 'Next', exact: true }).click();
    await phone.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(phone.getByTestId('review-answer')).toBeVisible();
    await phone.getByRole('button', { name: 'Return to source', exact: true }).click();
    const missing = phone.getByTestId('missing-source');
    await expect(missing.getByText('Book not found on this device', { exact: true })).toBeVisible();
    await expect(missing.getByRole('button', { name: 'Locate', exact: true })).toBeVisible();
    await missing.scrollIntoViewIfNeeded();
    await expect(missing).toBeInViewport();
    await phone.screenshot({ path: info.outputPath('missing-book-phone.png') });
    await missing.getByRole('button', { name: 'Skip', exact: true }).click();
    await expect(missing).toHaveCount(0);
    const reviewed = await b.reviewSession(started.id);
    const encounter = reviewed.encounter;
    if (!encounter) throw new Error('The phone has nothing to answer');
    const tested = { link: testedLink(encounter).link, after: null };
    expect((await a.evidence(tested)).items).toEqual([]);
    await b.review(b.prepareReviewMutation(reviewed, { kind: 'submit', response: {
      encounterId: encounter.id,
      grades: encounter.parts.map(target => ({ partId: target.id, quality: 'fluent', way: 'remembered', easy: false })),
    } }));
    const answered = await b.evidence(tested);
    expect(answered.items).toHaveLength(1);
    expect(answered.items[0]?.what.kind).toBe('answered');

    // Back on the desktop: the phone's answer arrives once, however often the devices sync.
    await syncNow(a, b);
    expect(await a.evidence(tested)).toEqual(answered);
    await syncNow(a, b);
    await syncNow(a, b);
    expect(await a.evidence(tested)).toEqual(answered);
    expect(await b.evidence(tested)).toEqual(answered);
    expect(await a.reviewSessions()).toEqual([paused]);

    // Material created on the phone reaches the desktop through a self-hosted relay.
    await phone.goto('/settings?section=devices');
    await phone.getByLabel('Relay address', { exact: true }).fill(relay.address);
    await phone.getByRole('button', { name: 'Save relay', exact: true }).click();
    await a.devices({ kind: 'set_relay', address: relay.address });
    const written = await b.createMaterial(b.prepareMaterial({ ...emptyMaterial(packageId), phrase: 'harbour lantern' }));
    if (written.status !== 'saved') throw new Error('Material was not saved');
    const created = written.material;
    const held = () => relay.mailboxes().filter(box => box.blobs > 0).map(box => box.id);
    // The phone posts its changes, then collects its own mailbox. Its sync must finish before the
    // desktop posts, or the phone would (correctly) collect the desktop's post as well.
    const phoneSynced = phone.waitForResponse(response => response.url() === `${guest.url}/invoke`
      && (response.request().postData() ?? '').includes('relay_sync'));
    await phone.getByRole('button', { name: 'Sync through relay', exact: true }).click();
    expect((await phoneSynced).ok()).toBe(true);
    expect(held()).toHaveLength(1);
    const fromPhone = held()[0];
    await a.devices({ kind: 'relay_sync' });
    expect((await a.material(created.id)).content.phrase).toBe('harbour lantern');
    // The desktop collected the phone's mailbox and left its confirmation in the other one. Its own
    // changes went across directly before.
    expect(held()).not.toContain(fromPhone);
    expect(held()).toHaveLength(1);
    expect((await b.devices({ kind: 'status' })).peers[0]?.unconfirmed).toBe(true);
    await b.devices({ kind: 'relay_sync' });
    expect((await b.devices({ kind: 'status' })).peers[0]?.unconfirmed).toBe(false);
    expect(held()).toEqual([]);

    // Offline on both devices: the desktop edits what the phone removes, and both say something about one word.
    const analysis = await a.analyzeDocument(book.source.id, null);
    const found = analysis.blocks.flatMap(block => block.tokens).flatMap(token => candidatesOf(token)).find(word => word.link);
    if (!found?.link) throw new Error('Missing annotated word');
    const link = found.link;
    const word = { packageId, expectedRevision: null, item: found.item, seen: found.seen, hints: found.hints };
    const untapped = await a.evidence({ link, after: null });
    await a.tap(a.prepareTap(word, link, 'known', fromList));
    await syncNow(a, b);
    const onPhone = await b.material(created.id);
    await b.removeMaterial({ commandId: randomUUID(), id: onPhone.id, expectedRevision: onPhone.revision });
    const kept = await a.material(created.id);
    await a.updateMaterial(a.prepareMaterialEdit(kept, { ...kept.content, notes: 'edited offline' }, false));
    await a.tap(a.prepareTap(word, link, 'unknown', fromList));
    await b.tap(b.prepareTap(word, link, 'withdraw', fromList));
    await syncNow(a, b);
    await expect(a.material(created.id)).rejects.toThrow();
    await expect(b.material(created.id)).rejects.toThrow();
    // What was said last counts on both devices, and everything that was said stays listed on both.
    const onA = await a.evidence({ link, after: null });
    expect(await b.evidence({ link, after: null })).toEqual(onA);
    expect(onA.state).toBe(untapped.state);
    expect(onA.items.map(item => item.what)).toEqual([
      ...['withdraw', 'unknown', 'known'].map(said => ({ kind: 'said', said })), ...untapped.items.map(item => item.what),
    ]);
    // The desktop's offline edit lost to the removal, so both devices list it instead of dropping it silently.
    await phone.goto('/settings?section=devices');
    await expect(phone.getByText('Changes not used', { exact: true })).toBeVisible();
    await expect(phone.getByText(/^Changed on both devices; the newer change was kept · /)).toHaveCount(1);
    await phone.getByText('Changes not used', { exact: true }).scrollIntoViewIfNeeded();
    await phone.screenshot({ path: info.outputPath('devices-conflicts-phone.png') });
    expect((await a.devices({ kind: 'status' })).conflicts.map(c => [c.kind, c.reason])).toEqual([['material', 'superseded']]);

    // A device that was unpaired pairs again with a new PIN; nothing is admitted twice.
    await phone.goto('/settings?section=devices');
    await phone.getByRole('button', { name: 'Unpair', exact: true }).click();
    await expect(phone.getByText('Paired devices', { exact: true })).toHaveCount(0);
    for (const old of (await a.devices({ kind: 'status' })).peers) await a.devices({ kind: 'unpair', peer: old.id });
    await pairWithPin(page, phone, a);
    const [testedOnA, testedOnB] = [await a.evidence(tested), await b.evidence(tested)];
    expect(testedOnB).toEqual(testedOnA);
    expect(testedOnA.items.filter(item => item.id === answered.items[0]?.id)).toHaveLength(1);
    expect(await a.reviewSessions()).toEqual([paused]);
    expect(await a.evidence({ link, after: null })).toEqual(onA);
    expect(await b.evidence({ link, after: null })).toEqual(onA);
    await expect(b.material(created.id)).rejects.toThrow();
    expect(phoneErrors).toEqual([]);
  } finally {
    await phone.close();
    await relay.close();
    await guest.close();
  }
});
