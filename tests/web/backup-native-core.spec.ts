import { randomUUID } from 'node:crypto';
import { mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../apps/client/src/features/material/content';
import { test, expect } from './journeys/fixture';

test('a backup brings the profile back, a damaged one changes nothing, and the restore can be undone @settings @material', async ({ page, nativeCore }, info) => {
  test.setTimeout(90_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-backup-'));
  const file = path.join(work, 'mine.zip');
  let source = file;
  await page.route(`${nativeCore.url}/invoke`, async route => {
    const command = route.request().postDataJSON()?.command;
    if (command === 'pick_exchange_destination') await route.fulfill({ json: { value: file } });
    else if (command === 'pick_exchange_source') await route.fulfill({ json: { value: source } });
    else await route.fallback();
  });
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  const save = async (phrase: string) => {
    const result = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial('org.mlearn.english'), phrase, meaning: 'invented' }));
    if (result.status !== 'saved') throw new Error('Material was not saved');
    return result.material.id;
  };
  const picture = (name: string) => page.screenshot({ path: info.outputPath(`${name}.png`) });
  try {
    const first = await save('harbour');
    await page.goto('/settings?section=data');
    // Saving disables the button that has the focus. It has it again afterwards.
    const saveBackup = page.getByRole('button', { name: 'Save backup', exact: true });
    await saveBackup.focus();
    await expect(saveBackup).toHaveCSS('outline-style', 'solid');
    await page.keyboard.press('Enter');
    await expect(page.getByText('Backup saved: 1 item.', { exact: true })).toBeVisible();
    await expect(saveBackup).toBeEnabled();
    await expect(saveBackup).toBeFocused();
    expect((await stat(file)).size).toBeGreaterThan(1000);
    await picture('backup-saved');
    const later = await save('lantern');

    // A backup that was cut short is refused before anything is replaced.
    source = path.join(work, 'cut.zip');
    await writeFile(source, (await readFile(file)).subarray(0, 2000));
    const choose = page.getByRole('button', { name: 'Choose file', exact: true });
    const place = await choose.boundingBox();
    await choose.click();
    const confirm = page.getByRole('dialog', { name: 'Restore this backup?' });
    await expect(page.getByText('This backup is incomplete or damaged. Your profile wasn’t changed.', { exact: true })).toBeVisible();
    await expect(confirm).toHaveCount(0);
    expect(await choose.boundingBox(), 'the way to try again stays where it was').toEqual(place);
    await picture('backup-damaged');
    expect((await client.material(later)).content.phrase).toBe('lantern');

    source = file;
    await choose.click();
    await expect(confirm).toContainText(/This backup is from .+: 1 item\./);
    await picture('backup-confirm');
    await confirm.getByRole('button', { name: 'Restore backup', exact: true }).click();
    const done = page.getByRole('dialog', { name: 'Profile restored' });
    await expect(done).toBeVisible();
    await picture('backup-restored');
    await done.getByRole('button', { name: 'Continue', exact: true }).click();
    // The interface starts again, and now offers the way back.
    const undo = page.getByRole('button', { name: 'Undo', exact: true });
    await expect(undo).toBeVisible();
    await picture('backup-undo');
    expect((await client.material(first)).content.phrase).toBe('harbour');
    await expect(client.material(later)).rejects.toThrow();

    await undo.click();
    await page.getByRole('dialog', { name: 'Undo the last restore?' }).getByRole('button', { name: 'Undo restore', exact: true }).click();
    const undone = page.getByRole('dialog', { name: 'Restore undone' });
    await expect(undone).toBeVisible();
    expect((await client.material(later)).content.phrase).toBe('lantern');

    await page.setViewportSize({ width: 390, height: 844 });
    await undone.getByRole('button', { name: 'Continue', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Save backup', exact: true })).toBeVisible();
    await picture('backup-phone');
  } finally { await rm(work, { recursive: true, force: true }); }
});
