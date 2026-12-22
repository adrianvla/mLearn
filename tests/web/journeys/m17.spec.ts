import { randomUUID } from 'node:crypto';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { createRuntimeClient, type RuntimeClient } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../../apps/client/src/features/material/content';
import { startRuntimeBrowserQa } from '../../../tools/runtime-browser-qa.mjs';
import { startSyncRelay } from '../../../tools/sync-relay.mjs';
import { test, expect, installPackage, attachNativeCore, type NativeCore } from './fixture';
import { closeInspector } from '../inspector-knowledge';

const packageId = 'org.mlearn.english';
const client = (core: NativeCore) =>
  createRuntimeClient({ commandId: randomUUID, execute: request => core.invoke('runtime_execute', { request }) });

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

const learnerState = async (c: RuntimeClient, sessionId: string) => {
  const session = await c.reviewSession(sessionId);
  return { state: session.state, completed: session.completed, revision: session.revision,
    encounter: session.encounter?.conditions ?? null };
};

// PLAN M17 Review: pause Review on one device and resume on the other; Material created on the
// second device reaches the first through the relay; concurrent offline edits reconcile without
// double admission or resurrection; a previously unpaired device reconnects; a book missing on
// the resuming device gets an explicit Locate or Skip prompt instead of a blank task.
test('M17 pair devices, continue Review, relay Material, reconcile offline edits @settings @review @material @knowledge @reader @m17', async ({ page, browser, nativeCore }, info) => {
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
    const a = client(nativeCore);
    const b = client(guest);

    // Desktop: capture from a book, start Review, reveal, then pause.
    const book = await a.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), packageId);
    await page.goto(`/reader?id=${book.source.id}`);
    const inspector = page.getByTestId('inspector-panel');
    await page.getByTestId('reader-document-ready').getByRole('button', { name: /^Children: / }).first().click();
    await inspector.getByRole('button', { name: 'Capture Children', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'Open saved Children: revision 1', exact: true })).toBeVisible();
    await closeInspector(page);
    await page.goto('/');
    await page.getByTestId('home-open-review').click();
    await page.getByRole('button', { name: 'Session size', exact: true }).click();
    await page.getByRole('textbox', { name: 'Finite Review limit', exact: true }).fill('1');
    await page.getByRole('button', { name: 'Start finite Review', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Sessions', exact: true })).toBeVisible();
    if (!(await a.reviewSessions())[0]?.encounter) await page.getByRole('button', { name: 'Next', exact: true }).click();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Resume', exact: true })).toBeVisible();
    const [paused] = await a.reviewSessions();
    expect(paused.state).toBe('paused');

    // First pairing carries the paused session and its Material to the phone.
    await pairWithPin(page, phone, a, info.outputPath('devices-pin-desktop.png'));
    await page.screenshot({ path: info.outputPath('devices-desktop.png') });
    await phone.screenshot({ path: info.outputPath('devices-phone.png') });
    expect(await learnerState(b, paused.id)).toEqual(await learnerState(a, paused.id));

    // Phone: resume where the desktop paused; the book is not on this device.
    await phone.goto(`/review?sessionId=${paused.id}`);
    await phone.getByRole('button', { name: 'Resume', exact: true }).click();
    await phone.getByRole('button', { name: 'Return to source', exact: true }).click();
    const missing = phone.getByTestId('missing-source');
    await expect(missing.getByText('Book not found on this device', { exact: true })).toBeVisible();
    await expect(missing.getByRole('button', { name: 'Locate', exact: true })).toBeVisible();
    await missing.scrollIntoViewIfNeeded();
    await expect(missing).toBeInViewport();
    await phone.screenshot({ path: info.outputPath('missing-book-phone.png') });
    await missing.getByRole('button', { name: 'Skip', exact: true }).click();
    await expect(missing).toHaveCount(0);
    const resumed = await b.reviewSession(paused.id);
    const encounter = resumed.encounter;
    if (!encounter) throw new Error('Resumed session has no encounter');
    await b.review(b.prepareReviewMutation(resumed, { kind: 'submit', response: {
      encounterId: encounter.id,
      grades: encounter.targets.map(target => ({ targetId: target.id, quality: 'fluent', method: 'remembered', easy: false })),
    } }));
    const finished = await learnerState(b, paused.id);

    // Back on the desktop: the phone's answer arrives once, however often the devices sync.
    await syncNow(a, b);
    expect(await learnerState(a, paused.id)).toEqual(finished);
    await syncNow(a, b);
    await syncNow(a, b);
    expect(await learnerState(a, paused.id)).toEqual(finished);
    expect(await learnerState(b, paused.id)).toEqual(finished);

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
    // The desktop collected the phone's mailbox and posted its own changes to the other one.
    expect(held()).not.toContain(fromPhone);
    expect(held()).toHaveLength(1);
    await b.devices({ kind: 'relay_sync' });
    expect(held()).toEqual([]);

    // Offline on both devices: the desktop edits what the phone removes, and both change one claim.
    const analysis = await a.analyzeDocument(book.source.id, null);
    const language = await a.describeLanguage(packageId);
    const key = analysis.knowledge.find(item => item.key.capability === language.annotationCapability)?.key;
    if (!key) throw new Error('Missing annotated word');
    await a.changeClaim(a.prepareClaim(key, true));
    await syncNow(a, b);
    const onPhone = await b.material(created.id);
    await b.removeMaterial({ commandId: randomUUID(), id: onPhone.id, expectedRevision: onPhone.revision });
    const kept = await a.material(created.id);
    await a.updateMaterial(a.prepareMaterialEdit(kept, { ...kept.content, notes: 'edited offline' }, false));
    await a.changeClaim({ key, commandId: 'offline-a', claim: false });
    await b.changeClaim({ key, commandId: 'offline-b', claim: null });
    await syncNow(a, b);
    await expect(a.material(created.id)).rejects.toThrow();
    await expect(b.material(created.id)).rejects.toThrow();
    const [onA] = await a.knowledge([key]);
    const [onB] = await b.knowledge([key]);
    expect([onA.claim, onA.status]).toEqual([onB.claim, onB.status]);
    expect(onA.claim).toBeNull();
    // Equal device clocks after the full sync: the larger command identity (the phone's) wins the claim,
    // so only the phone lists the losing claim. The desktop's offline edit lost to the removal, so both
    // devices list it instead of dropping it silently.
    await phone.goto('/settings?section=devices');
    await expect(phone.getByText('Sync conflicts', { exact: true })).toBeVisible();
    await expect(phone.getByText(/^Changed on both devices; the newer change was kept · /)).toHaveCount(2);
    await phone.getByText('Sync conflicts', { exact: true }).scrollIntoViewIfNeeded();
    await phone.screenshot({ path: info.outputPath('devices-conflicts-phone.png') });
    expect((await a.devices({ kind: 'status' })).conflicts.map(c => [c.kind, c.reason])).toEqual([['material', 'superseded']]);

    // A device that was unpaired pairs again with a new PIN; nothing is admitted twice.
    await phone.goto('/settings?section=devices');
    await phone.getByRole('button', { name: 'Unpair', exact: true }).click();
    await expect(phone.getByText('Paired devices', { exact: true })).toHaveCount(0);
    for (const old of (await a.devices({ kind: 'status' })).peers) await a.devices({ kind: 'unpair', peer: old.id });
    await pairWithPin(page, phone, a);
    expect(await learnerState(a, paused.id)).toEqual(finished);
    expect(await learnerState(b, paused.id)).toEqual(finished);
    expect((await b.knowledge([key]))[0].claim).toBeNull();
    await expect(b.material(created.id)).rejects.toThrow();
    expect(phoneErrors).toEqual([]);
  } finally {
    await phone.close();
    await relay.close();
    await guest.close();
  }
});
