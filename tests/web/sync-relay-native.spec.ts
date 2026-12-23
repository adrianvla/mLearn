/// <reference types="node" />
import { expect, test } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { rm } from 'node:fs/promises';
import path from 'node:path';
import { startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { startSyncRelay } from '../../tools/sync-relay.mjs';

type Core = Awaited<ReturnType<typeof startRuntimeBrowserQa>>;

const send = async (core: Core, request: object) =>
  JSON.parse(await core.invoke('runtime_execute', { request: JSON.stringify(request) }));
const devices = (core: Core, command: object) => send(core, { type: 'devices', command });

async function save(core: Core, phrase: string): Promise<string> {
  const reply = await send(core, { type: 'create_material', command: { commandId: randomUUID(), distinct: true, content: {
    packageId: 'org.mlearn.english', targetId: null, packageRevision: null, sense: null, phrase, reading: '',
    meaning: 'invented', context: '', notes: '', examples: [], source: null, attachments: [] } } });
  expect(reply.type).toBe('material_written');
  return reply.outcome.material.id;
}

async function pair(host: Core, guest: Core) {
  const { status } = await devices(host, { kind: 'receive', peer: null });
  const reply = await devices(guest, { kind: 'connect', peer: null, pin: status.pin, address: `127.0.0.1:${status.port}` });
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
