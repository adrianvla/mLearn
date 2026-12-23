import { useEffect, useRef, useState } from 'react';
import type { BackupCounts } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Section, SettingRow, Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Text } from '@mlearn/ui/text';
import type { ExchangeHost } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';

const refused: Record<string, string> = {
  backup_damaged: 'This backup is incomplete or damaged. Your profile wasn’t changed.',
  backup_newer: 'This backup was made by a newer version of mLearn. Update mLearn, then restore it. Your profile wasn’t changed.',
  backup_unsupported: 'This file isn’t an mLearn backup. Your profile wasn’t changed.',
};

function summary({ items, answers, words, documents, media }: BackupCounts) {
  const parts: [number, string, string][] = [[items, 'item', 'items'], [answers, 'answer', 'answers'],
    [words, 'marked word', 'marked words'], [documents, 'document', 'documents'], [media, 'media file', 'media files']];
  return parts.filter(([count]) => count > 0)
    .map(([count, one, many]) => `${count.toLocaleString()} ${count === 1 ? one : many}`).join(', ') || 'Nothing saved yet';
}

type Work = 'save' | 'restore' | 'undo';
type Picked = { readonly path: string; readonly release: () => Promise<void> };

export function Backup({ client, host, reload }: {
  readonly client: RuntimeClient; readonly host: ExchangeHost; readonly reload: () => Promise<void>;
}) {
  const [previous, setPrevious] = useState<number | null>(null);
  const [busy, setBusy] = useState<Work | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [error, setError] = useState<{ readonly at: Work; readonly failure: Failure } | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [undoing, setUndoing] = useState(false);
  const [restored, setRestored] = useState<string | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    client.backupStatus().then(value => { if (alive.current) setPrevious(value); })
      .catch((cause: unknown) => {
        if (alive.current) setError({ at: 'undo', failure: failure(cause, 'The last restore couldn’t be read.') });
      });
    return () => { alive.current = false; };
  }, [client]);

  async function run(work: Work, action: () => Promise<void>, message: string) {
    setBusy(work); setError(null); setSaved(null);
    try { await action(); } catch (cause) {
      const known = cause instanceof RuntimeError ? refused[cause.code] : undefined;
      if (alive.current) setError({ at: work, failure: failure(cause, known ?? message) });
    } finally { if (alive.current) setBusy(null); }
  }
  const save = () => run('save', async () => {
    const day = new Date();
    const date = [day.getFullYear(), day.getMonth() + 1, day.getDate()].map(part => String(part).padStart(2, '0')).join('-');
    const path = await host.pickDestination(`mLearn Backup ${date}.zip`);
    if (!path) return;
    const { counts, missing } = await client.createBackup(path);
    if (alive.current) setSaved(`Backup saved: ${summary(counts)}.${missing
      ? ` ${missing.toLocaleString()} media ${missing === 1 ? 'file was' : 'files were'} already missing on this device.` : ''}`);
  }, 'The backup wasn’t saved. Check the free space and try again.');
  const choose = () => run('restore', async () => {
    const file = await host.pickSource(false);
    if (file && alive.current) setPicked(file); else await file?.release();
  }, 'The file couldn’t be opened.');
  async function restore(file: Picked | null) {
    setPicked(null); setUndoing(false);
    await run(file ? 'restore' : 'undo', async () => {
      try {
        const counts = await client.restoreBackup(file?.path ?? null);
        if (alive.current) setRestored(summary(counts));
      } finally { await file?.release(); }
    }, 'The backup wasn’t restored. Your profile wasn’t changed.');
  }
  const cancel = () => { void picked?.release(); setPicked(null); };
  const errorAt = (at: Work) => error?.at === at
    ? <FailureNotice message={error.failure.message} detail={error.failure.detail} /> : null;

  return <Section title="Backup">
    <SettingRow label="Back up this device" description={<>
      <Text variant="detail" muted>Knowledge, Review, Material with its media, books and conversations in one file. Videos in
        your own folders and language packages are not included.</Text>
      {saved ? <Text variant="detail" tone="success" accessibilityLiveRegion="polite">{saved}</Text> : null}
      {errorAt('save')}
    </>}>
      <Button label="Save backup" variant="secondary" busy={busy === 'save'} disabled={busy !== null} onPress={() => void save()} />
    </SettingRow>
    <SettingRow label="Restore a backup" description={<>
      <Text variant="detail" muted>Replaces everything on this device</Text>
      {errorAt('restore')}
    </>}>
      <Dialog title="Restore this backup?"
        description="It replaces everything in mLearn on this device. You can undo this afterwards. Paired devices must be paired again."
        open={picked !== null} onOpenChange={open => { if (!open) cancel(); }}
        trigger={<Button label="Choose backup" variant="secondary" busy={busy === 'restore'} disabled={busy !== null}
          onPress={() => void choose()} />}>
        <Row><Button label="Restore backup" tone="negative" onPress={() => void restore(picked)} /></Row>
      </Dialog>
    </SettingRow>
    {previous !== null ? <SettingRow label="Undo the last restore" description={<Text variant="detail" muted>
      {`Puts back what was here before ${new Date(previous).toLocaleString()}`}</Text>}>
      <Dialog title="Undo the last restore?"
        description="It replaces everything in mLearn on this device by what was here before. Paired devices must be paired again."
        open={undoing} onOpenChange={setUndoing}
        trigger={<Button label="Undo restore" variant="secondary" busy={busy === 'undo'} disabled={busy !== null} />}>
        <Row><Button label="Undo restore" tone="negative" onPress={() => void restore(null)} /></Row>
      </Dialog>
    </SettingRow> : null}
    {errorAt('undo')}
    <Dialog title="Profile restored" description={restored ?? undefined} closeLabel="Continue" open={restored !== null}
      onOpenChange={open => { if (!open) void reload(); }} focusTarget={() => null}>
      <Row><Button label="Continue" onPress={() => void reload()} /></Row>
    </Dialog>
  </Section>;
}
