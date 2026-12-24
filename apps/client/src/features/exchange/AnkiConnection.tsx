import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { AnkiSettings, AnkiStatus, ExchangeIssue, ExchangeTally, MaterialId } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { SettingField } from '@mlearn/ui/text-field';
import { Select } from '@mlearn/ui/select';
import { Row, SettingRow } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import type { Failure } from '../failure';
import { IssueList } from './IssueList';
import { exchangeFailure, items, peerMessage, tallyText, type PackageOption } from './copy';

type Form = Omit<AnkiSettings, 'revision'>;
const addressHelp = 'The address AnkiConnect listens on, usually http://127.0.0.1:8765.';
type Busy = 'load' | 'save' | 'check' | 'pull' | 'send' | null;
const fields: readonly { key: keyof Form; label: string }[] = [
  { key: 'endpoint', label: 'AnkiConnect address' }, { key: 'deck', label: 'Deck' }, { key: 'noteType', label: 'Note type' },
  { key: 'phraseField', label: 'Phrase field' }, { key: 'soundField', label: 'Reading field' }, { key: 'meaningField', label: 'Meaning field' },
];

export function AnkiConnection({ client, packages }: { readonly client: RuntimeClient; readonly packages: readonly PackageOption[] }) {
  const [settings, setSettings] = useState<AnkiSettings | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const [status, setStatus] = useState<AnkiStatus | null>(null);
  const [busy, setBusy] = useState<Busy>('load');
  const [error, setError] = useState<{ target: Busy; failure: Failure } | null>(null);
  const [chosenPackage, setPackageId] = useState('');
  const packageId = chosenPackage || (packages.length === 1 ? packages[0]!.value : '');
  const [pulled, setPulled] = useState<{ processed: number; total: number; tally: ExchangeTally } | null>(null);
  const [sent, setSent] = useState<{ sent: number; issues: ExchangeIssue[] } | null>(null);
  const alive = useRef(true);

  async function act(target: Busy, action: () => Promise<void>, message: string) {
    setBusy(target); setError(null);
    try { await action(); }
    catch (cause) { if (alive.current) setError({ target, failure: exchangeFailure(cause, message) }); }
    finally { if (alive.current) setBusy(null); }
  }
  const check = () => act('check', async () => { const value = await client.checkAnki(); if (alive.current) setStatus(value); },
    'The connection couldn’t be checked.');
  const load = () => act('load', async () => {
    const value = await client.ankiSettings();
    if (!alive.current) return;
    setSettings(value); setForm(value);
    const peer = await client.checkAnki();
    if (alive.current) setStatus(peer);
  }, 'Anki settings couldn’t be loaded.');
  useEffect(() => {
    alive.current = true;
    void load();
    return () => { alive.current = false; };
  }, [client]);

  const changed = !!settings && !!form && fields.some(({ key }) => form[key].trim() !== settings[key]);
  const save = () => act('save', async () => {
    if (!settings || !form) return;
    const value = await client.saveAnkiSettings(settings, Object.fromEntries(fields.map(({ key }) => [key, form[key].trim()])) as Form);
    if (!alive.current) return;
    setSettings(value); setForm(value);
    setStatus(await client.checkAnki());
  }, 'These Anki settings weren’t saved. Check the address and field names.');
  const pull = () => act('pull', async () => {
    let offset: number | null = 0;
    let tally: ExchangeTally = {
      created: 0, reused: 0, updated: 0, reviews: 0, issues: [],
    };
    while (offset !== null) {
      const progress = await client.pullAnki(packageId, offset);
      tally = { ...tally, created: tally.created + progress.tally.created, reused: tally.reused + progress.tally.reused,
        updated: tally.updated + progress.tally.updated, reviews: tally.reviews + progress.tally.reviews,
        issues: [...tally.issues, ...progress.tally.issues].slice(0, 200) };
      offset = progress.next;
      if (!alive.current) return;
      setPulled({ processed: progress.processed, total: progress.total, tally });
    }
    setStatus(await client.checkAnki());
  }, 'Getting notes stopped. Notes already received are kept; try again to continue.');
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
  }, 'Sending stopped. Items already sent are linked; try again to continue.');

  const peer = status?.peer;
  const connected = peer?.state === 'connected';
  const ready = connected && !changed && !!settings?.deck && busy === null;
  const notice = (target: Busy) => error?.target === target ? <FailureNotice message={error.failure.message} detail={error.failure.detail} /> : null;
  // Why Anki is unreachable, and what stays usable, is said in place with the check beside it.
  const reason = peer?.state === 'unavailable' ? peer.reason : null;
  const unreachable = reason !== null && reason !== 'not_configured';
  const linked = status?.linked ? `${items(status.linked)} stay available here while Anki is closed.` : '';
  const unreachableText = unreachable ? [peerMessage[reason] ?? peerMessage.not_running, linked].filter(Boolean).join(' ') : '';
  const checkHint = changed ? 'Save the settings first.' : undefined;
  const unready = changed ? 'Save the settings first.' : !connected ? 'Connect to Anki first.' : !settings?.deck ? 'Choose a deck first.' : undefined;
  // A disabled action says why beside it; a running action is its own reason.
  const pullReason = busy !== null ? null : unready ?? (packageId ? null : 'Choose a language first.');
  const sendReason = busy !== null ? null : unready ?? (settings?.noteType ? null : 'Enter a note type first.');

  return <View style={styles.root}>
    {error?.target === 'load' ? <FailureNotice message={error.failure.message} detail={error.failure.detail}>
      <Button label="Retry" accessibilityLabel="Retry loading Anki settings" variant="secondary" onPress={() => void load()} />
    </FailureNotice> : null}
    {form ? <View style={styles.form}>
      <View>{fields.map(({ key, label }) => key === 'deck' && connected && peer.decks.length
        ? <SettingRow key={key} label={label}>
          <Select label={label} value={form.deck} placeholder="Choose deck" disabled={busy !== null}
            options={peer.decks.map(deck => ({ value: deck, label: deck }))} onValueChange={deck => setForm({ ...form, deck })} /></SettingRow>
        : <SettingField key={key} label={label} value={form[key]} editable={busy === null} autoCapitalize="none" autoCorrect={false}
          help={key === 'endpoint' ? addressHelp : undefined}
          maxLength={key === 'endpoint' ? 2048 : 128} onChangeText={value => setForm({ ...form, [key]: value })} />)}</View>
      <Row>
        <Button label="Save Anki settings" variant="secondary" busy={busy === 'save'} disabled={!changed || busy !== null}
          accessibilityHint={changed ? undefined : 'Nothing to save.'} onPress={() => void save()} />
        {unreachable ? null : <Button label="Check connection" variant="secondary" busy={busy === 'check'}
          disabled={busy !== null || changed} tooltip={checkHint} accessibilityHint={checkHint} onPress={() => void check()} />}
        {connected ? <Text testID="anki-status" variant="detail" tone="success">Connected</Text> : null}
      </Row>
      {unreachable ? <FailureNotice testID="anki-status" message={unreachableText}>
        <Button label="Check again" variant="secondary" busy={busy === 'check'} disabled={busy !== null || changed}
          tooltip={checkHint} accessibilityHint={checkHint} onPress={() => void check()} />
      </FailureNotice> : null}
      {notice('save')}{notice('check')}
    </View> : null}
    <SettingRow label="Get notes from Anki" description={pulled || error?.target === 'pull' || pullReason ? <>
      {pullReason ? <Text variant="detail" muted>{pullReason}</Text> : null}
      {pulled ? <Text variant="detail" accessibilityLiveRegion="polite">{`${pulled.processed} of ${pulled.total} notes · ${tallyText(pulled.tally)}`}</Text> : null}
      {pulled ? <IssueList issues={pulled.tally.issues} /> : null}
      {notice('pull')}
    </> : undefined}>
      <Select label="Language for notes from Anki" value={packageId} placeholder="Choose language"
        options={packages} disabled={busy !== null} onValueChange={setPackageId} />
      <Button label="Get notes" variant="secondary" busy={busy === 'pull'} disabled={!ready || !packageId} onPress={() => void pull()}
        tooltip={ready && packageId ? 'Adds the deck’s notes as Material with their review history. Notes you edited here stay as they are.' : undefined}
        accessibilityHint={!ready ? unready : !packageId ? 'Choose a language first.' : undefined} />
    </SettingRow>
    <SettingRow label="Send Material to Anki" description={sent || error?.target === 'send' || sendReason ? <>
      {sendReason ? <Text variant="detail" muted>{sendReason}</Text> : null}
      {sent ? <Text variant="detail" accessibilityLiveRegion="polite">{`${sent.sent} sent`}</Text> : null}
      {sent ? <IssueList issues={sent.issues} /> : null}
      {notice('send')}
    </> : undefined}>
      <Button label="Send to Anki" variant="secondary" busy={busy === 'send'} disabled={!ready || !settings?.noteType} onPress={() => void send()}
        tooltip={ready && settings?.noteType ? 'Adds Material that isn’t in Anki yet as new notes in the chosen deck.' : undefined}
        accessibilityHint={!ready ? unready : !settings?.noteType ? 'Enter a note type first.' : undefined} />
    </SettingRow>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.medium, minWidth: 0 },
  form: { gap: theme.spacing.compact, minWidth: 0 },
}));
