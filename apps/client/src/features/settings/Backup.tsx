import { useEffect, useRef, useState } from 'react';
import type { BackupCounts } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Section, SettingRow, Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Text } from '@mlearn/ui/text';
import { text, type Phrase } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import type { ExchangeHost } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';

const refused: Record<string, Phrase> = {
  backup_damaged: text('backup.damaged'),
  backup_older: text('backup.older'),
  backup_newer: text('backup.newer'),
  backup_unsupported: text('backup.notABackup'),
};

function summary({ items, answers, links, documents, media }: BackupCounts): Phrase {
  const things = ([['backup.items', items], ['backup.answers', answers], ['backup.words', links], ['backup.documents', documents], ['backup.media', media]] as const)
    .filter(([, count]) => count > 0).map(([key, count]) => text(key, { count }));
  return things.length ? text('backup.contents', { things }) : text('backup.nothing');
}

type Work = 'save' | 'choose' | 'restore' | 'undo';
type Picked = { readonly file: { readonly path: string; readonly release: () => Promise<void> }; readonly at: number; readonly contents: Phrase };

export function Backup({ client, host, reload }: {
  readonly client: RuntimeClient; readonly host: ExchangeHost; readonly reload: () => Promise<void>;
}) {
  const read = useTexts();
  const [previous, setPrevious] = useState<number | null>(null);
  const [busy, setBusy] = useState<Work | null>(null);
  const [saved, setSaved] = useState<Phrase | null>(null);
  const [error, setError] = useState<{ readonly at: Work; readonly failure: Failure } | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [undoing, setUndoing] = useState(false);
  const [done, setDone] = useState<{ readonly title: Phrase; readonly contents: Phrase } | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    client.backupStatus().then(value => { if (alive.current) setPrevious(value); })
      .catch((cause: unknown) => {
        if (alive.current) setError({ at: 'undo', failure: failure(cause, text('backup.lastRestoreLost')) });
      });
    return () => { alive.current = false; };
  }, [client]);

  async function run(work: Work, action: () => Promise<void>, message: Phrase) {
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
    const path = await host.pickDestination(read(text('backup.fileName', { date })));
    if (!path) return;
    const { counts, missing } = await client.createBackup(path);
    if (alive.current) setSaved(missing ? text('backup.savedWithout', { contents: summary(counts), count: missing }) : text('backup.saved', { contents: summary(counts) }));
  }, text('backup.notSaved'));
  const choose = () => run('choose', async () => {
    const file = await host.pickSource();
    if (!file) return;
    let kept = false;
    try {
      const { counts, createdAtMs } = await client.checkBackup(file.path);
      if (alive.current) { setPicked({ file, at: createdAtMs, contents: summary(counts) }); kept = true; }
    } finally { if (!kept) await file.release(); }
  }, text('file.notOpened'));
  async function restore(file: Picked['file'] | null) {
    setPicked(null); setUndoing(false);
    await run(file ? 'restore' : 'undo', async () => {
      try {
        const counts = await client.restoreBackup(file?.path ?? null);
        if (alive.current) setDone({ title: file ? text('backup.restored') : text('backup.undone'), contents: summary(counts) });
      } finally { await file?.release(); }
    }, file ? text('backup.notRestored') : text('backup.notUndone'));
  }
  const cancel = () => { void picked?.file.release(); setPicked(null); };
  const errorAt = (...at: readonly Work[]) => error && at.includes(error.at)
    ? <FailureNotice size="row" message={error.failure.message} detail={error.failure.detail} /> : null;

  return <Section title={text('backup.title')}>
    <SettingRow label={text('backup.thisDevice')}
      description={<Text variant="detail" muted>{text('backup.help')}</Text>}
      notice={saved ? <Text variant="detail" tone="success" accessibilityLiveRegion="polite">{saved}</Text> : errorAt('save')}>
      <Button label={busy === 'save' ? text('state.saving') : text('backup.save')} variant="secondary" busy={busy === 'save'} disabled={busy !== null}
        onPress={() => void save()} />
    </SettingRow>
    <SettingRow label={text('backup.restoreOne')} description={<Text variant="detail" muted>{text('backup.replacesAll')}</Text>}
      notice={errorAt('choose', 'restore')}>
      <Dialog title={text('backup.restoreThis')}
        description={picked ? text('backup.restoreHelpOf', { at: picked.at, contents: picked.contents }) : text('backup.restoreHelp')}
        open={picked !== null} onOpenChange={open => { if (!open) cancel(); }}
        trigger={<Button label={busy === 'restore' ? text('backup.restoring') : text('file.choose')} variant="secondary"
          busy={busy === 'choose' || busy === 'restore'} disabled={busy !== null} onPress={() => void choose()} />}>
        <Row><Button label={text('backup.restore')} tone="negative" onPress={() => void restore(picked?.file ?? null)} /></Row>
      </Dialog>
    </SettingRow>
    {previous !== null ? <SettingRow label={text('backup.undoLast')}
      description={<Text variant="detail" muted>{text('backup.undoHelp', { at: previous })}</Text>} notice={errorAt('undo')}>
      <Dialog title={text('backup.undoLastAsk')}
        description={text('backup.undoLastHelp')}
        open={undoing} onOpenChange={setUndoing}
        trigger={<Button label={busy === 'undo' ? text('backup.undoing') : text('action.undo')} variant="secondary" busy={busy === 'undo'} disabled={busy !== null} />}>
        <Row><Button label={text('backup.undo')} tone="negative" onPress={() => void restore(null)} /></Row>
      </Dialog>
    </SettingRow> : errorAt('undo')}
    <Dialog title={done?.title ?? ''} description={done?.contents} open={done !== null}
      onOpenChange={open => { if (!open) void reload(); }} focusTarget={() => null}>
      <Row><Button label={text('action.continue')} onPress={() => void reload()} /></Row>
    </Dialog>
  </Section>;
}
