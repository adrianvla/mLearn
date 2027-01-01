import { useEffect, useRef, useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { SpeechSettings } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { SettingField } from '@mlearn/ui/text-field';
import { Row, SettingRow } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import type { SpeechHost } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';

type Target = 'load' | 'save' | 'key' | 'test';
type SaveCommand = ReturnType<RuntimeClient['prepareSpeechSettings']>;

export function VoiceSettings({ client, speech }: { readonly client: RuntimeClient; readonly speech: SpeechHost | undefined }) {
  const read = useTexts();
  const [settings, setSettings] = useState<SpeechSettings | null>(null);
  const [endpoint, setEndpoint] = useState('');
  const [synthesisModel, setSynthesisModel] = useState('');
  const [transcriptionModel, setTranscriptionModel] = useState('');
  const [voice, setVoice] = useState('');
  const [credential, setCredential] = useState('');
  const [busy, setBusy] = useState<Target | null>('load');
  const [error, setError] = useState<{ target: Target; failure: Failure } | null>(null);
  const [pending, setPending] = useState<SaveCommand | null>(null);
  const [saved, setSaved] = useState(false);
  const [played, setPlayed] = useState<{ model: string; voice: string } | null>(null);
  const playback = useRef<{ stop: () => void } | null>(null);
  const alive = useRef(true);

  function adopt(value: SpeechSettings) {
    setSettings(value);
    setEndpoint(value.endpoint); setSynthesisModel(value.synthesisModel);
    setTranscriptionModel(value.transcriptionModel); setVoice(value.voice);
  }
  async function act(target: Target, action: () => Promise<void>, message: Said) {
    if (busy) return;
    setBusy(target); setError(null); setSaved(false);
    try { await action(); }
    catch (cause) { if (alive.current) setError({ target, failure: failure(cause, message) }); }
    finally { if (alive.current) setBusy(null); }
  }
  async function load() {
    setBusy('load'); setError(null);
    try { const value = await client.speechSettings(); if (alive.current) adopt(value); }
    catch (cause) { if (alive.current) setError({ target: 'load', failure: failure(cause, text('voice.lost')) }); }
    finally { if (alive.current) setBusy(null); }
  }
  useEffect(() => {
    alive.current = true;
    void load();
    return () => { alive.current = false; playback.current?.stop(); };
  }, [client]);

  function save() {
    if (!settings || busy) return;
    const command = pending ?? client.prepareSpeechSettings(settings, { endpoint: endpoint.trim(), synthesisModel: synthesisModel.trim(),
      transcriptionModel: transcriptionModel.trim(), voice: voice.trim() });
    setPending(command);
    setBusy('save'); setError(null); setSaved(false);
    void client.saveSpeechSettings(command).then(value => {
      if (!alive.current) return;
      setPending(null); adopt(value); setSaved(true);
    }, (cause: unknown) => {
      if (!alive.current) return;
      // Rejections before admission release the command; an unknown outcome keeps it for an exact retry.
      const rejected = cause instanceof RuntimeError && (cause.code === 'invalid_speech' || cause.code === 'conflict');
      if (rejected) setPending(null);
      setError({ target: 'save', failure: failure(cause, rejected
        ? text('voice.rejected')
        : text('voice.notSaved')) });
    }).finally(() => { if (alive.current) setBusy(null); });
  }
  function setKey(clear: boolean) {
    const key = clear ? null : credential;
    setCredential('');
    void act('key', async () => {
      const value = await client.setSpeechSessionCredential(key);
      if (alive.current) setSettings(previous => previous && { ...previous, sessionCredentialReady: value.sessionCredentialReady });
    }, text('voice.keyNotSaved'));
  }
  function test() {
    if (!speech) return;
    playback.current?.stop();
    setPlayed(null);
    void act('test', async () => {
      const audio = await client.synthesize(read(text('voice.sample')), null);
      if (!alive.current) return;
      playback.current = speech.play(audio.audio, audio.mime);
      setPlayed({ model: audio.model, voice: audio.voice });
    }, text('voice.testFailed'));
  }

  const editable = settings !== null && busy === null && pending === null;
  const changed = settings !== null && (endpoint.trim() !== settings.endpoint || synthesisModel.trim() !== settings.synthesisModel
    || transcriptionModel.trim() !== settings.transcriptionModel || voice.trim() !== settings.voice);
  const notice = (target: Target, action?: ReactNode) => error?.target === target
    ? <FailureNotice message={error.failure.message} detail={error.failure.detail}>{action}</FailureNotice> : null;

  return <View style={styles.root}>
    <View>
    {notice('load', <Button label={text('voice.retryLoading')} variant="secondary" disabled={busy !== null} onPress={() => void load()} />)}
    <Field label={text('voice.address')} description={text('voice.addressHelp')} value={endpoint}
      onChange={setEndpoint} editable={editable} maxLength={2048} />
    <Field label={text('voice.speechModel')} description={text('voice.speechModelHelp')} value={synthesisModel}
      onChange={setSynthesisModel} editable={editable} maxLength={256} />
    <Field label={text('voice.listeningModel')} description={text('voice.listeningModelHelp')} value={transcriptionModel}
      onChange={setTranscriptionModel} editable={editable} maxLength={256} />
    <Field label={text('voice.default')} description={text('voice.defaultHelp')} value={voice}
      onChange={setVoice} editable={editable} maxLength={256} />
    </View>
    <View style={styles.actions}>
      <Row>
        <Button label={pending ? text('voice.retrySaving') : text('voice.save')} busy={busy === 'save'}
          disabled={!settings || busy !== null || (!pending && !changed)} onPress={save}
          tooltip={settings && !pending && !changed ? text('settings.nothingToSave') : undefined}
          accessibilityHint={settings && !pending && !changed ? text('settings.nothingToSave') : undefined} />
        {pending && busy === null ? <Button label={text('settings.discard')} variant="quiet"
          onPress={() => { setPending(null); setError(null); if (settings) adopt(settings); }} /> : null}
      </Row>
      {!settings && busy === 'load' ? <Text variant="detail" muted>{text('voice.loading')}</Text> : null}
      {saved ? <Text variant="detail" tone="success" accessibilityLiveRegion="polite">{text('state.saved')}</Text> : null}
      {notice('save')}
    </View>
    <View style={styles.field}>
      <SettingField label={text('voice.key')} value={credential} onChangeText={setCredential} secureTextEntry
        autoCapitalize="none" autoCorrect={false} autoComplete="off" editable={settings !== null && busy === null} maxLength={4096}
        help={text('voice.keyHelp')} />
      <Text variant="detail" muted>{settings?.sessionCredentialReady ? text('voice.keySet') : text('voice.noKey')}</Text>
      <Row>
        <Button label={text('action.set')} accessibilityLabel={text('voice.setKey')} variant="secondary" busy={busy === 'key'}
          disabled={!settings || busy !== null || !credential} onPress={() => setKey(false)}
          tooltip={settings && !credential ? text('voice.needsKey') : undefined}
          accessibilityHint={settings && !credential ? text('voice.needsKey') : undefined} />
        <Button label={text('action.clear')} accessibilityLabel={text('voice.clearKey')} variant="quiet"
          disabled={!settings?.sessionCredentialReady || busy !== null} onPress={() => setKey(true)} />
      </Row>
    </View>
    {notice('key')}
    <SettingRow label={text('voice.test')} description={<>
      {!speech ? <Text variant="detail" muted>{text('voice.noPlayback')}</Text>
        : changed || pending ? <Text variant="detail" muted>{text('voice.saveFirst')}</Text>
        : <Text variant="detail" muted>{text('voice.testHelp')}</Text>}
      {played ? <Text variant="detail" accessibilityLiveRegion="polite">{text('voice.played')}</Text> : null}
      {notice('test', <Button label={text('action.tryAgain')} accessibilityLabel={text('voice.testAgain')} variant="secondary" onPress={test} />)}
    </>}>
      <Button label={text('voice.test')} icon="volume" variant="secondary" busy={busy === 'test'}
        disabled={!speech || !settings || busy !== null || changed || pending !== null} onPress={test} />
    </SettingRow>
  </View>;
}

function Field({ label, description, value, onChange, editable, maxLength }: {
  readonly label: Said; readonly description: Said; readonly value: string;
  readonly onChange: (value: string) => void; readonly editable: boolean; readonly maxLength: number;
}) {
  return <SettingField label={label} value={value} onChangeText={onChange} editable={editable} help={description}
    autoCapitalize="none" autoCorrect={false} maxLength={maxLength} />;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.medium, minWidth: 0 },
  field: { gap: theme.spacing.tiny, minWidth: 0 },
  actions: { gap: theme.spacing.compact },
}));
