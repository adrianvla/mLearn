/// <reference types="node" />
import { expect, test } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { attachRuntimeBrowserQa, startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { startSyncRelay } from '../../tools/sync-relay.mjs';

type Core = Awaited<ReturnType<typeof startRuntimeBrowserQa>>;

const send = async (core: Core, request: object) =>
  JSON.parse(await core.invoke('runtime_execute', { request: JSON.stringify(request) }));
const devices = (core: Core, command: object) => send(core, { type: 'devices', command });

async function save(core: Core, phrase: string): Promise<string> {
  const reply = await send(core, { type: 'create_material', command: { commandId: randomUUID(), distinct: true, content: {
    packageId: 'org.mlearn.english', targetId: null, packageRevision: null, sense: null, phrase, sound: '',
    meaning: 'invented', context: '', notes: '', examples: [], source: null, attachments: [] } } });
  expect(reply.type).toBe('material_written');
  return reply.outcome.material.id;
}

async function pair(host: Core, guest: Core, known = false) {
  const peer = async (core: Core) => known ? (await devices(core, { kind: 'status' })).status.peers[0].id : null;
  const { status } = await devices(host, { kind: 'receive', peer: await peer(host) });
  const reply = await devices(guest, { kind: 'connect', peer: await peer(guest), pin: status.pin, address: `127.0.0.1:${status.port}` });
  expect(reply.type).toBe('devices');
  await expect.poll(async () => (await devices(host, { kind: 'status' })).status.port).toBeNull();
}

const has = async (core: Core, id: string) => (await send(core, { type: 'material', id })).type !== 'error';

test('a lost device and full mailboxes never stop the relay for the others @settings @m17', async () => {
  test.setTimeout(90_000);
  const root = path.resolve('.mlearn/m01-m11/profiles', `relay-${randomUUID()}`);
  // A mailbox of two messages fills as quickly as a real one does after months.
  const relay = await startSyncRelay({ capacity: 2 });
  const cores: Core[] = [];
  try {
    for (const name of ['laptop', 'tablet', 'lost']) cores.push(await startRuntimeBrowserQa({ profile: path.join(root, name) }));
    const [laptop, tablet, lost] = cores as [Core, Core, Core];
    await pair(laptop, tablet);
    await pair(laptop, lost);
    for (const core of [laptop, tablet]) await devices(core, { kind: 'set_relay', address: relay.address });

    // Both have more to send than a mailbox holds, and the lost phone never reads its own.
    const last = new Map<Core, string>();
    for (const core of [laptop, tablet]) {
      for (let index = 0; index < 60; index++) last.set(core, await save(core, `phrase ${index}`));
    }
    for (let round = 0; round < 6; round++) {
      for (const core of [laptop, tablet]) expect((await devices(core, { kind: 'relay_sync' })).type).toBe('devices');
    }
    expect(await has(tablet, last.get(laptop)!)).toBe(true);
    expect(await has(laptop, last.get(tablet)!)).toBe(true);
  } finally {
    for (const core of cores) await core.close();
    await relay.close();
    await rm(root, { recursive: true, force: true });
  }
});

test('what a relay lost is sent again, and is not called synced before the other device confirms it @settings @m17', async () => {
  test.setTimeout(90_000);
  const root = path.resolve('.mlearn/m01-m11/profiles', `lost-${randomUUID()}`);
  let relay = await startSyncRelay();
  const cores: Core[] = [];
  try {
    for (const name of ['laptop', 'tablet']) cores.push(await startRuntimeBrowserQa({ profile: path.join(root, name) }));
    const [laptop, tablet] = cores as [Core, Core];
    await pair(laptop, tablet);
    for (const core of [laptop, tablet]) await devices(core, { kind: 'set_relay', address: relay.address });
    const waits = async () => (await devices(laptop, { kind: 'status' })).status.peers[0].unconfirmed;
    const id = await save(laptop, 'lantern');
    await devices(laptop, { kind: 'relay_sync' });
    expect(await waits()).toBe(true);
    // Without a folder the relay forgets everything when it stops, as it does after 14 days.
    const { port } = relay;
    await relay.close();
    relay = await startSyncRelay({ port });
    await devices(tablet, { kind: 'relay_sync' });
    expect(await has(tablet, id)).toBe(false);
    await devices(laptop, { kind: 'relay_sync' });
    await devices(tablet, { kind: 'relay_sync' });
    expect(await has(tablet, id)).toBe(true);
    await devices(laptop, { kind: 'relay_sync' });
    expect(await waits()).toBe(false);
  } finally {
    for (const core of cores) await core.close();
    await relay.close();
    await rm(root, { recursive: true, force: true });
  }
});

test('a picture is named as missing after the relay and comes by itself with the next direct sync @settings @material @m17', async ({ page }, info) => {
  test.setTimeout(90_000);
  const root = path.resolve('.mlearn/m01-m11/profiles', `files-${randomUUID()}`);
  const relay = await startSyncRelay();
  const cores: Core[] = [];
  try {
    for (const name of ['laptop', 'tablet']) cores.push(await startRuntimeBrowserQa({ profile: path.join(root, name) }));
    const [laptop, tablet] = cores as [Core, Core];
    await pair(laptop, tablet);
    for (const core of [laptop, tablet]) await devices(core, { kind: 'set_relay', address: relay.address });
    // One pixel, and then enough behind it for several parts.
    const picture = Buffer.concat([Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64'),
      Buffer.alloc(600_000, 7)]);
    await mkdir(root, { recursive: true });
    const file = path.join(root, 'lantern.png');
    await writeFile(file, picture);
    const reply = await send(laptop, { type: 'create_material', command: { commandId: randomUUID(), distinct: true, content: {
      packageId: 'org.mlearn.english', targetId: null, packageRevision: null, sense: null, phrase: 'lantern', sound: '',
      meaning: 'invented', context: '', notes: '', examples: [], source: null, attachments: [] },
      mediaImports: [{ path: file, kind: 'image', name: 'lantern.png', segment: null }] } });
    const { id, media } = reply.outcome.material;
    for (const core of [laptop, tablet]) await devices(core, { kind: 'relay_sync' });

    await attachRuntimeBrowserQa(page, tablet.url);
    await page.goto(`/materials?id=${id}`);
    const missing = page.getByText('This file isn’t on this device yet. It comes with the next direct sync.', { exact: true });
    await expect(missing).toBeVisible();
    await expect(page.getByRole('button', { name: 'Preview lantern.png', exact: true })).toHaveCount(0);
    await missing.scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath('missing-file-desktop.png') });
    await page.setViewportSize({ width: 390, height: 844 });
    await missing.scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath('missing-file-phone.png') });

    // The learner leaves the item open and does nothing there.
    await pair(laptop, tablet, true);
    await expect(page.getByRole('button', { name: 'Preview lantern.png', exact: true })).toBeVisible();
    await expect(missing).toHaveCount(0);
    const { location } = await send(tablet, { type: 'material_media', id: media[0].id });
    expect(picture.equals(await readFile(location.path))).toBe(true);
  } finally {
    for (const core of cores) await core.close();
    await relay.close();
    await rm(root, { recursive: true, force: true });
  }
});
