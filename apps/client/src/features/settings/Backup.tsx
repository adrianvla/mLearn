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
  backup_older: 'This backup was made by an earlier version of mLearn and can’t be restored. Your profile wasn’t changed.',
  backup_newer: 'This backup was made by a newer version of mLearn. Update mLearn, then restore it. Your profile wasn’t changed.',
  backup_unsupported: 'This file isn’t an mLearn backup. Your profile wasn’t changed.',
};

function summary({ items, answers, words, documents, media }: BackupCounts) {
  const parts: [number, string, string][] = [[items, 'item', 'items'], [answers, 'answer', 'answers'],
    [words, 'marked word', 'marked words'], [documents, 'document', 'documents'], [media, 'media file', 'media files']];
  return parts.filter(([count]) => count > 0)
    .map(([count, one, many]) => `${count.toLocaleString()} ${count === 1 ? one : many}`).join(', ') || 'Nothing saved yet';
}

type Work = 'save' | 'choose' | 'restore' | 'undo';
type Picked = { readonly file: { readonly path: string; readonly release: () => Promise<void> }; readonly contents: string };

const when = (at: number) => new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export function Backup({ client, host, reload }: {
  readonly client: RuntimeClient; readonly host: ExchangeHost; readonly reload: () => Promise<void>;
}) {
  const [previous, setPrevious] = useState<number | null>(null);
  const [busy, setBusy] = useState<Work | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [error, setError] = useState<{ readonly at: Work; readonly failure: Failure } | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [undoing, setUndoing] = useState(false);
  const [done, setDone] = useState<{ readonly title: string; readonly contents: string } | null>(null);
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
    setBusy(work); setError(null);
    if (work === 'save') setSaved(null);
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
  }, 'The backup wasn’t saved. Choose another folder or free up some space, then try again.');
  const choose = () => run('choose', async () => {
    const file = await host.pickSource(false);
    if (!file) return;
    let kept = false;
    try {
      const { counts, createdAtMs } = await client.checkBackup(file.path);
      if (alive.current) { setPicked({ file, contents: `This backup is from ${when(createdAtMs)}: ${summary(counts)}.` }); kept = true; }
    } finally { if (!kept) await file.release(); }
  }, 'The file couldn’t be opened.');
  async function restore(file: Picked['file'] | null) {
    setPicked(null); setUndoing(false);
    await run(file ? 'restore' : 'undo', async () => {
      try {
        const counts = await client.restoreBackup(file?.path ?? null);
        if (alive.current) setDone({ title: file ? 'Profile restored' : 'Restore undone', contents: summary(counts) });
      } finally { await file?.release(); }
    }, file ? 'The backup wasn’t restored. Your profile wasn’t changed.' : 'The restore wasn’t undone. Your profile wasn’t changed.');
  }
  const cancel = () => { void picked?.file.release(); setPicked(null); };
  const errorAt = (...at: readonly Work[]) => error && at.includes(error.at)
    ? <FailureNotice size="row" message={error.failure.message} detail={error.failure.detail} /> : null;

  return <Section title="Backup">
    <SettingRow label="Back up this device"
      description={<Text variant="detail" muted>One file with everything except your own videos and language packages</Text>}
      notice={saved ? <Text variant="detail" tone="success" accessibilityLiveRegion="polite">{saved}</Text> : errorAt('save')}>
      <Button label={busy === 'save' ? 'Saving' : 'Save backup'} variant="secondary" busy={busy === 'save'} disabled={busy !== null}
        onPress={() => void save()} />
    </SettingRow>
    <SettingRow label="Restore a backup" description={<Text variant="detail" muted>Replaces everything on this device</Text>}
      notice={errorAt('choose', 'restore')}>
      <Dialog title="Restore this backup?"
        description={`${picked ? `${picked.contents} ` : ''}It replaces everything in mLearn on this device. You can undo this afterwards. Paired devices must be paired again.`}
        open={picked !== null} onOpenChange={open => { if (!open) cancel(); }}
        trigger={<Button label={busy === 'restore' ? 'Restoring' : 'Choose file'} variant="secondary"
          busy={busy === 'choose' || busy === 'restore'} disabled={busy !== null} onPress={() => void choose()} />}>
        <Row><Button label="Restore backup" tone="negative" onPress={() => void restore(picked?.file ?? null)} /></Row>
      </Dialog>
    </SettingRow>
    {previous !== null ? <SettingRow label="Undo the last restore"
      description={<Text variant="detail" muted>{`Puts back what was here before ${when(previous)}`}</Text>} notice={errorAt('undo')}>
      <Dialog title="Undo the last restore?"
        description="It replaces everything in mLearn on this device by what was here before. Paired devices must be paired again."
        open={undoing} onOpenChange={setUndoing}
        trigger={<Button label={busy === 'undo' ? 'Undoing' : 'Undo'} variant="secondary" busy={busy === 'undo'} disabled={busy !== null} />}>
        <Row><Button label="Undo restore" tone="negative" onPress={() => void restore(null)} /></Row>
      </Dialog>
    </SettingRow> : errorAt('undo')}
    <Dialog title={done?.title ?? ''} description={done?.contents} open={done !== null}
      onOpenChange={open => { if (!open) void reload(); }} focusTarget={() => null}>
      <Row><Button label="Continue" onPress={() => void reload()} /></Row>
    </Dialog>
  </Section>;
}
