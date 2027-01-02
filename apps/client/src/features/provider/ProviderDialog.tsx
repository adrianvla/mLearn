import { useEffect, useRef, useState } from 'react';
import type { View } from 'react-native';
import type { ConversationProviderSettings } from '@mlearn/contracts';
import { failedAs, type RuntimeClient } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { failure, type Failure } from '../failure';

/** The text provider that answers in conversations and explains. It opens over what needs it, which stays as it is. */
export function ProviderDialog({ client, open, onOpenChange, onChanged, focusTarget }: {
  readonly client: RuntimeClient; readonly open: boolean; readonly onOpenChange: (open: boolean) => void;
  readonly onChanged: () => void;
  /** What gets the focus back. Without it the dialog brings its own button. */
  readonly focusTarget?: () => View | null;
}) {
  const [settings, setSettings] = useState<ConversationProviderSettings | null>(null);
  const [endpoint, setEndpoint] = useState('');
  const [model, setModel] = useState('');
  const [credential, setCredential] = useState('');
  // Each failure shows beside the action that caused it: address and model, or the key.
  const [error, setError] = useState<Failure | null>(null);
  const [keyError, setKeyError] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const pending = useRef<ReturnType<RuntimeClient['prepareConversationProvider']> | null>(null);
  const epoch = useRef(0);
  async function load() {
    const owned = ++epoch.current;
    setBusy(true); setError(null); setKeyError(null);
    try {
      const value = await client.conversationProvider();
      if (owned !== epoch.current) return;
      setSettings(value); setEndpoint(value.endpoint); setModel(value.model);
    } catch { if (owned === epoch.current) setError({ message: text('provider.lost'), detail: null }); }
    finally { if (owned === epoch.current) setBusy(false); }
  }
  async function save() {
    if (!settings) return;
    const owned = epoch.current;
    const command = pending.current ?? client.prepareConversationProvider(settings.revision, endpoint, model);
    pending.current = command;
    setBusy(true); setError(null);
    try {
      const value = await client.saveConversationProvider(command);
      if (owned === epoch.current) { pending.current = null; setSettings(value); onChanged(); }
    } catch (cause) {
      if (owned === epoch.current) {
        // These native validation failures precede admission. Unknown transport
        // or receipt outcomes must retain their original command instead.
        if (failedAs(cause, 'unreachable', 'declined')) {
          pending.current = null;
          setError(failure(cause, !model.trim() ? text('provider.needsModel') : failedAs(cause, 'unreachable')
            ? text('provider.needsAddress', { example: text('provider.addressExample') }) : text('provider.refused')));
        } else setError(failure(cause, text('provider.notSaved')));
      }
    }
    finally { if (owned === epoch.current) setBusy(false); }
  }
  async function setKey(clear = false) {
    const key = clear ? null : credential;
    setCredential(''); setBusy(true); setKeyError(null);
    try {
      const ready = await client.setConversationSessionCredential(key);
      setSettings(previous => previous && ({ ...previous, sessionCredentialReady: ready })); onChanged();
    } catch { setKeyError({ message: text('voice.keyNotSaved'), detail: null }); }
    finally { setBusy(false); }
  }
  // Whatever opened it, it loads fresh settings.
  const loadOnOpen = useRef(load); loadOnOpen.current = load;
  useEffect(() => {
    setCredential('');
    if (open) void loadOnOpen.current(); else { epoch.current++; pending.current = null; }
  }, [open]);
  return <Dialog open={open} onOpenChange={value => { if (!busy) onOpenChange(value); }} title={text('provider.title')}
    {...(focusTarget ? { focusTarget } : { trigger: <Button label={text('provider.one')} size="compact" variant="quiet" /> })}>
    <TextField testID="conversation-provider-endpoint" label={text('provider.endpoint')} value={endpoint} autoCapitalize="none" autoCorrect={false}
      editable={!busy && !pending.current} onChangeText={setEndpoint} maxLength={2048} />
    <TextField testID="conversation-provider-model" label={text('provider.model')} value={model} autoCapitalize="none" autoCorrect={false}
      editable={!busy && !pending.current} onChangeText={setModel} maxLength={256} />
    <Button label={pending.current ? text('provider.retrySave') : text('provider.save')} disabled={busy || !settings} onPress={() => void save()} />
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      {!settings ? <Button label={text('provider.retry')} variant="secondary" disabled={busy} onPress={() => void load()} /> : null}</FailureNotice> : null}
    <Text variant="caption" muted>{text('provider.keyHelp')}</Text>
    <TextField label={text('provider.key')} value={credential} onChangeText={setCredential} secureTextEntry
      autoCapitalize="none" autoCorrect={false} autoComplete="off" editable={!busy} maxLength={4096} />
    <Row><Button label={text('voice.setKey')} variant="secondary" disabled={busy || !credential} onPress={() => void setKey()} />
      <Button label={text('voice.clearKey')} disabled={busy} variant="quiet" onPress={() => void setKey(true)} /></Row>
    <Text variant="caption">{settings?.sessionCredentialReady ? text('provider.keySet') : text('provider.keyNotSet')}</Text>
    {keyError ? <FailureNotice message={keyError.message} /> : null}
  </Dialog>;
}
