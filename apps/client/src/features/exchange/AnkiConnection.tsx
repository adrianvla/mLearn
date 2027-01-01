import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { AnkiSettings, AnkiStatus, ExchangeIssue, MaterialId } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { SettingField } from '@mlearn/ui/text-field';
import { Select } from '@mlearn/ui/select';
import { Row, SettingRow } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase, type Said } from '@mlearn/texts';
import type { Failure } from '../failure';
import { ImportedSetups } from './ImportedSetups';
import { StagedCards } from './StagedCards';
import { IssueList } from './IssueList';
import { exchangeFailure, peerMessage } from './copy';
import type { LanguageOption } from '../linguistic';

type Form = Omit<AnkiSettings, 'revision'>;
const addressHelp = text('anki.addressHelp');
type Busy = 'load' | 'save' | 'check' | 'pull' | 'send' | null;
const fields: readonly { key: keyof Form; label: Phrase }[] = [
  { key: 'endpoint', label: text('anki.address') }, { key: 'deck', label: text('anki.deck') }, { key: 'noteType', label: text('anki.noteType') },
];

export function AnkiConnection({ client, packages, taken = 0 }: {
  readonly client: RuntimeClient; readonly packages: readonly LanguageOption<Said>[] | null;
  /** How many times notes were taken in from a file. */
  readonly taken?: number;
}) {
  const [settings, setSettings] = useState<AnkiSettings | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const [status, setStatus] = useState<AnkiStatus | null>(null);
  const [busy, setBusy] = useState<Busy>('load');
  const [error, setError] = useState<{ target: Busy; failure: Failure } | null>(null);
  const [pulled, setPulled] = useState<{ processed: number; total: number; source: string | null } | null>(null);
  // Counts the imports, so that the note types that are here are read again after one.
  const [imported, setImported] = useState(0);
  const [sent, setSent] = useState<{ sent: number; issues: ExchangeIssue[] } | null>(null);
  const alive = useRef(true);
  const staged = useRef<string | null>(null);
  async function release() {
    const source = staged.current;
    staged.current = null;
    setPulled(null);
    if (source) await client.releaseExchange(source).catch(() => undefined);
  }

  async function act(target: Busy, action: () => Promise<void>, message: Phrase) {
    setBusy(target); setError(null);
    try { await action(); }
    catch (cause) { if (alive.current) setError({ target, failure: exchangeFailure(cause, message) }); }
    finally { if (alive.current) setBusy(null); }
  }
  const check = () => act('check', async () => { const value = await client.checkAnki(); if (alive.current) setStatus(value); },
    text('anki.notChecked'));
  const load = (left?: AbortSignal) => act('load', async () => {
    const value = await client.ankiSettings(left);
    if (!alive.current) return;
    setSettings(value); setForm(value);
    const peer = await client.checkAnki(left);
    if (alive.current) setStatus(peer);
  }, text('anki.lost'));
  useEffect(() => {
    const left = new AbortController();
    alive.current = true;
    void load(left.signal);
    return () => { alive.current = false; left.abort(); void release(); };
  }, [client]);

  const changed = !!settings && !!form && fields.some(({ key }) => form[key].trim() !== settings[key]);
  const save = () => act('save', async () => {
    if (!settings || !form) return;
    const value = await client.saveAnkiSettings(settings, Object.fromEntries(fields.map(({ key }) => [key, form[key].trim()])) as Form);
    if (!alive.current) return;
    setSettings(value); setForm(value);
    setStatus(await client.checkAnki());
  }, text('anki.notSaved'));
  const pull = () => act('pull', async () => {
    await release();
    let offset: number | null = 0;
    while (offset !== null) {
      const progress = await client.pullAnki(offset);
      offset = progress.next;
      if (!alive.current) { if (progress.source) await client.releaseExchange(progress.source).catch(() => undefined); return; }
      staged.current = progress.source;
      setPulled({ processed: progress.processed, total: progress.total, source: progress.source });
    }
  }, text('anki.readingStopped'));
  const send = () => act('send', async () => {
    let after: MaterialId | null = null;
    let total = { sent: 0, issues: [] as ExchangeIssue[] };
    do {
      const result: { sent: { sent: number; issues: ExchangeIssue[] }; next: MaterialId | null } = await client.sendToAnki(after);
      total = { sent: total.sent + result.sent.sent, issues: [...total.issues, ...result.sent.issues].slice(0, 200) };
      after = result.next;
      if (alive.current) setSent(total);
    } while (after !== null && alive.current);
    if (alive.current) setStatus(await client.checkAnki());
  }, text('anki.sendingStopped'));

  const peer = status?.peer;
  const connected = peer?.state === 'connected';
  const canRead = connected && !changed && busy === null;
  const ready = canRead && !!settings?.deck && !!settings.noteType;
  const choices = (key: keyof Form) => !connected || key === 'endpoint' ? [] : key === 'deck' ? peer.decks : peer.noteTypes;
  const notice = (target: Busy) => error?.target === target ? <FailureNotice message={error.failure.message} detail={error.failure.detail} /> : null;
  // Why Anki is unreachable, and what stays usable, is said in place with the check beside it.
  const reason = peer?.state === 'unavailable' ? peer.reason : null;
  const unreachable = reason !== null && reason !== 'not_configured';
  const why = unreachable ? peerMessage[reason] ?? peerMessage.not_running! : null;
  const unreachableText = why && status?.linked
    ? text('exchange.unreachableLinked', { reason: why, linked: text('exchange.linkedStay', { count: status.linked }) }) : why;
  const checkHint = changed ? text('anki.saveFirst') : undefined;
  const unready = changed ? text('anki.saveFirst') : !connected ? text('anki.connectFirst') : undefined;
  // A disabled action says why beside it; a running action is its own reason.
  const pullReason = busy !== null ? null : unready ?? null;
  const sendReason = busy !== null ? null : unready ?? (ready ? null : text('anki.chooseFirst'));

  return <View style={styles.root}>
    {error?.target === 'load' ? <FailureNotice message={error.failure.message} detail={error.failure.detail}>
      <Button label={text('action.retry')} accessibilityLabel={text('anki.retry')} variant="secondary" onPress={() => void load()} />
    </FailureNotice> : null}
    {form ? <View style={styles.form}>
      <View>{fields.map(({ key, label }) => choices(key).length
        ? <SettingRow key={key} label={label}>
          <Select label={label} value={form[key]} placeholder={text('action.choose')} disabled={busy !== null}
            options={choices(key).map(name => ({ value: name, label: name, quotes: null }))} onValueChange={name => setForm({ ...form, [key]: name })} /></SettingRow>
        : <SettingField key={key} label={label} value={form[key]} editable={busy === null} autoCapitalize="none" autoCorrect={false}
          help={key === 'endpoint' ? addressHelp : undefined}
          maxLength={key === 'endpoint' ? 2048 : 512} onChangeText={value => setForm({ ...form, [key]: value })} />)}</View>
      <Row>
        <Button label={text('anki.save')} variant="secondary" busy={busy === 'save'} disabled={!changed || busy !== null}
          accessibilityHint={changed ? undefined : text('settings.nothingToSave')} onPress={() => void save()} />
        {unreachable ? null : <Button label={text('anki.check')} variant="secondary" busy={busy === 'check'}
          disabled={busy !== null || changed} tooltip={checkHint} accessibilityHint={checkHint} onPress={() => void check()} />}
        {connected ? <Text testID="anki-status" variant="detail" tone="success">{text('provider.connected')}</Text> : null}
      </Row>
      {unreachableText ? <FailureNotice testID="anki-status" message={unreachableText}>
        <Button label={text('anki.checkAgain')} variant="secondary" busy={busy === 'check'} disabled={busy !== null || changed}
          tooltip={checkHint} accessibilityHint={checkHint} onPress={() => void check()} />
      </FailureNotice> : null}
      {notice('save')}{notice('check')}
    </View> : null}
    <SettingRow label={text('anki.getTitle')} description={busy === 'pull' || error?.target === 'pull' || pullReason ? <>
      {pullReason ? <Text variant="detail" muted>{pullReason}</Text> : null}
      {busy === 'pull' && pulled ? <Text variant="detail" accessibilityLiveRegion="polite">{text('exchange.progress', { done: pulled.processed, all: pulled.total })}</Text> : null}
      {notice('pull')}
    </> : undefined}>
      <Button label={text('anki.get')} variant="secondary" busy={busy === 'pull'} disabled={!canRead} onPress={() => void pull()}
        accessibilityHint={canRead ? undefined : unready} />
    </SettingRow>
    {pulled?.source ? <StagedCards key={pulled.source} client={client} source={pulled.source} packages={packages}
      onImported={() => { setImported(value => value + 1); void check(); }} />
      : <ImportedSetups key={`${imported} ${taken}`} client={client} packages={packages} />}
    <SettingRow label={text('anki.sendTitle')} description={sent || error?.target === 'send' || sendReason ? <>
      {sendReason ? <Text variant="detail" muted>{sendReason}</Text> : null}
      {sent ? <Text variant="detail" accessibilityLiveRegion="polite">{text('exchange.sent', { count: sent.sent })}</Text> : null}
      {sent ? <IssueList issues={sent.issues} /> : null}
      {notice('send')}
    </> : undefined}>
      <Button label={text('anki.send')} variant="secondary" busy={busy === 'send'} disabled={!ready} onPress={() => void send()}
        tooltip={ready ? text('anki.sendHelp') : undefined}
        accessibilityHint={sendReason ?? undefined} />
    </SettingRow>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.medium, minWidth: 0 },
  form: { gap: theme.spacing.compact, minWidth: 0 },
}));
