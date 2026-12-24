import { useEffect, useRef, useState, type ReactElement } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Contact, Conversation, ConversationProviderSettings, ConversationTracePage, PluginSummary } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Avatar } from '@mlearn/ui/avatar';
import { Dialog } from '@mlearn/ui/dialog';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { mediaImportOf, releaseStaged, stageFile, type MaterialMediaHost, type StagedMedia } from '../material';
import { divider } from '@mlearn/ui/surface';

type Action = { readonly origin: string; readonly refused?: string; readonly run: () => Promise<void> };
type Actions = {
  readonly client: RuntimeClient;
  readonly busy: boolean;
  readonly error: Failure | null;
  readonly origin: string;
  readonly act: (action: Action) => Promise<void>;
  readonly retry: Action | null;
  readonly needsProvider?: boolean;
  readonly setUpProvider?: () => void;
};
export function ActionFeedback({ actions, origin }: { readonly actions: Actions; readonly origin: string }) {
  if (!actions.error || actions.origin !== origin) return null;
  return <FailureNotice message={actions.error.message} detail={actions.error.detail}>
    {actions.needsProvider && actions.setUpProvider ? <Button label="Set up provider" size="compact" variant="secondary"
      onPress={actions.setUpProvider} />
      : actions.retry?.origin === origin ? <Button label="Retry action" size="compact" variant="secondary"
      disabled={actions.busy} onPress={() => { if (actions.retry) void actions.act(actions.retry); }} /> : null}</FailureNotice>;
}

export function ContactEditor({ actions, contact, picture, media, trigger, onSaved }: {
  readonly actions: Actions; readonly contact: Contact | null; readonly trigger: ReactElement;
  /** The saved picture, ready to draw. */
  readonly picture: string | null;
  readonly media: Pick<MaterialMediaHost, 'pick'> | null;
  readonly onSaved: (contact: Contact) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState(contact?.name ?? '');
  const [description, setDescription] = useState(contact?.description ?? '');
  const [voice, setVoice] = useState(contact?.voice ?? '');
  const [removed, setRemoved] = useState(false);
  const [picked, setPicked] = useState<StagedMedia | null>(null);
  const staged = useRef<StagedMedia | null>(null);
  const alive = useRef(true);
  function stage(next: StagedMedia | null) {
    if (staged.current) releaseStaged(staged.current);
    staged.current = next; setPicked(next);
  }
  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; if (staged.current) releaseStaged(staged.current); };
  }, []);
  function choose() {
    if (!media) return;
    void actions.act({ origin: 'contact-editor', run: async () => {
      const file = await media.pick('image');
      if (!file) return;
      const next = stageFile(file.path, file.name, file.kind, null, file.release);
      if (!alive.current) { releaseStaged(next); return; }
      stage(next); setRemoved(false);
    } });
  }
  function save() {
    const command = actions.client.prepareConversationContact({
      ...(contact ?? {}), name, description, voice: voice.trim(), archived: contact?.archived ?? false,
      picture: removed ? null : contact?.picture ?? null,
    }, picked ? mediaImportOf(picked) : undefined);
    void actions.act({ origin: 'contact-editor',
      refused: picked ? 'This picture couldn’t be used. Choose a PNG, JPEG or WebP up to 8 MB.' : undefined, run: async () => {
        const saved = await actions.client.saveConversationContact(command);
        if (alive.current) { stage(null); await onSaved(saved); setOpen(false); }
      } });
  }
  const kept = !removed && !picked && contact?.picture;
  return <Dialog open={open} onOpenChange={value => {
    if (actions.busy) return;
    if (value) { setName(contact?.name ?? ''); setDescription(contact?.description ?? ''); setVoice(contact?.voice ?? ''); setRemoved(false); }
    else stage(null);
    setOpen(value);
  }}
    title={contact ? 'Edit contact' : 'New contact'}
    trigger={trigger}>
    {media ? <Row>
      <Avatar pictures={[kept ? picture : null]} />
      <Button label={kept || picked ? 'Change picture' : 'Choose picture'} variant="secondary" size="compact"
        disabled={actions.busy} onPress={choose} />
      {picked ? <Text muted variant="caption" numberOfLines={1}>{picked.name}</Text> : null}
      {kept || picked ? <Button label="Remove picture" variant="quiet" size="compact" disabled={actions.busy}
        onPress={() => { stage(null); setRemoved(true); }} /> : null}
    </Row> : null}
    <TextField testID="conversation-person-name" label="Name" value={name} onChangeText={setName} maxLength={256} editable={!actions.busy} />
    <TextField testID="conversation-person-description" label="Description" value={description} onChangeText={setDescription} multiline maxLength={8192} editable={!actions.busy} />
    <TextField testID="conversation-person-voice" label="Voice" placeholder="Default voice" value={voice} onChangeText={setVoice}
      autoCapitalize="none" autoCorrect={false} maxLength={256} editable={!actions.busy} />
    <ActionFeedback actions={actions} origin="contact-editor" />
    <Button label="Save contact" disabled={!name.trim() || actions.busy} onPress={save} />
  </Dialog>;
}

export function ConversationEditor({ actions, conversation, people, languages, onSaved, trigger }: {
  readonly actions: Actions; readonly conversation: Conversation | null; readonly people: readonly Contact[];
  readonly languages: readonly PluginSummary[]; readonly trigger: ReactElement;
  readonly onSaved: (conversation: Conversation) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState(conversation?.title ?? '');
  const [purpose, setPurpose] = useState(conversation?.purpose ?? '');
  const [packageId, setPackageId] = useState(conversation?.packageId ?? languages[0]?.id ?? '');
  const [participants, setParticipants] = useState<string[]>(conversation?.participants ?? []);
  const [kind, setKind] = useState<'thread' | 'room'>(conversation?.kind === 'room' ? 'room' : 'thread');
  const [absent, setAbsent] = useState<string[]>(conversation?.absent ?? []);
  const [available, setAvailable] = useState<Contact[]>([...people]);
  const [query, setQuery] = useState('');
  const [next, setNext] = useState<string | null>(null);
  const [peopleError, setPeopleError] = useState<Failure | null>(null);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  const peopleEpoch = useRef(0);
  useEffect(() => {
    const owned = ++peopleEpoch.current;
    if (!open) return;
    actions.client.conversationContacts(query).then(page => {
      if (peopleEpoch.current === owned) { setAvailable(page.items); setNext(page.next); setPeopleError(null); }
    }).catch(cause => { if (peopleEpoch.current === owned) setPeopleError(failure(cause, 'Contacts couldn’t be loaded.')); });
    return () => { if (peopleEpoch.current === owned) peopleEpoch.current++; };
  }, [actions.client, query, open]);
  function save() {
    const value = { title, purpose, packageId, participants, kind };
    if (conversation) {
      const command = actions.client.prepareConversationUpdate({ ...conversation, title, purpose, participants,
        absent: conversation.kind === 'room' ? absent.filter(id => participants.includes(id)) : [] });
      void actions.act({ origin: 'conversation-editor', run: async () => {
        const result = await actions.client.updateConversation(command);
        if (alive.current) { await onSaved(result); setOpen(false); }
      } });
    } else {
      const command = actions.client.prepareConversation(value);
      void actions.act({ origin: 'conversation-editor', run: async () => {
        const result = await actions.client.createConversation(command);
        if (alive.current) { await onSaved(result); setOpen(false); }
      } });
    }
  }
  const missing = !title.trim() ? 'Add a title.' : !packageId ? 'Choose a language.'
    : !participants.length ? available.length ? 'Add at least one contact.' : 'Add someone under Contacts first.' : null;
  return <Dialog open={open} onOpenChange={value => {
    if (actions.busy) return;
    if (value) {
      setTitle(conversation?.title ?? ''); setPurpose(conversation?.purpose ?? '');
      setPackageId(conversation?.packageId ?? languages[0]?.id ?? '');
      setParticipants(conversation?.participants ?? []); setAvailable([...people]); setQuery('');
      setKind(conversation?.kind === 'room' ? 'room' : 'thread'); setAbsent(conversation?.absent ?? []);
    }
    setOpen(value);
  }}
    title={conversation ? 'Conversation details' : 'New conversation'}
    trigger={trigger}>
    {!conversation ? <SegmentedControl value={kind} onValueChange={value => setKind(value === 'room' ? 'room' : 'thread')}
      options={[{ value: 'thread', label: 'Separate history' }, { value: 'room', label: 'Shared history' }]} /> : null}
    <Text variant="caption" muted>{conversation?.kind === 'direct' ? 'Keeps the same person and language.'
      : (conversation?.kind ?? kind) === 'room' ? 'Shared history: People remember what they were present for.'
        : 'Separate history: practice you can discard. Captured Material stays.'}</Text>
    <TextField label="Title" value={title} onChangeText={setTitle} maxLength={256} editable={!actions.busy} />
    <TextField label="Purpose" value={purpose} onChangeText={setPurpose} maxLength={4096} editable={!actions.busy} multiline />
    <Select label="Conversation language" value={packageId} onValueChange={setPackageId}
      disabled={Boolean(conversation) || actions.busy}
      options={[...languages.map(language => ({ value: language.id, label: language.displayName ?? language.id })),
        ...(conversation && !languages.some(language => language.id === conversation.packageId)
          ? [{ value: conversation.packageId, label: conversation.packageId }] : [])]} />
    {conversation?.kind !== 'direct' ? <>
      <Text variant="caption">Participants ({participants.length}/8)</Text>
      {participants.map(id => <Row key={id}>
        <Text>{available.find(person => person.id === id)?.name ?? people.find(person => person.id === id)?.name ?? id}</Text>
        {conversation?.kind === 'room' ? <Button label="Away" size="compact" variant="secondary"
          accessibilityLabel={`${available.find(person => person.id === id)?.name ?? people.find(person => person.id === id)?.name ?? id} is away`}
          accessibilityState={{ selected: absent.includes(id) }} disabled={actions.busy}
          onPress={() => setAbsent(previous => previous.includes(id) ? previous.filter(value => value !== id) : [...previous, id])} /> : null}
        <Button label="Remove" accessibilityLabel={`Remove ${available.find(person => person.id === id)?.name ?? id}`}
          variant="quiet" size="compact" disabled={actions.busy} onPress={() => setParticipants(previous => previous.filter(value => value !== id))} />
      </Row>)}
      <TextField label="Search contacts" variant="search" value={query} onChangeText={setQuery} maxLength={256} />
      {available.filter(person => !participants.includes(person.id)).map(person => <Button key={person.id}
        label={person.name} detail={person.description} variant="navigation" size="compact"
        disabled={participants.length >= 8 || actions.busy}
        onPress={() => setParticipants(previous => [...previous, person.id])} />)}
      {peopleError ? <FailureNotice message={peopleError.message} detail={peopleError.detail} /> : null}
      {next ? <Button label="More contacts" variant="quiet" onPress={() => {
        const owned = peopleEpoch.current;
        void actions.client.conversationContacts(query, false, next).then(page => {
          if (peopleEpoch.current === owned) { setAvailable(page.items); setNext(page.next); }
        }).catch(cause => { if (peopleEpoch.current === owned) setPeopleError(failure(cause, 'Contacts couldn’t be loaded.')); });
      }} /> : null}
    </> : null}
    <ActionFeedback actions={actions} origin="conversation-editor" />
    <Button label={conversation ? 'Save conversation' : kind === 'room' ? 'Create conversation' : 'Create Thread'} disabled={!!missing || actions.busy} onPress={save} />
    {missing ? <Text variant="caption" muted>{missing}</Text> : null}
  </Dialog>;
}

export function ProviderDialog({ client, open, onOpenChange, onChanged }: {
  readonly client: RuntimeClient; readonly open: boolean; readonly onOpenChange: (open: boolean) => void;
  readonly onChanged: () => void;
}) {
  const [settings, setSettings] = useState<ConversationProviderSettings | null>(null);
  const [endpoint, setEndpoint] = useState('');
  const [model, setModel] = useState('');
  const [credential, setCredential] = useState('');
  // Each failure shows beside the action that caused it: endpoint and model, or the session key.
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
    } catch { if (owned === epoch.current) setError({ message: 'Provider settings couldn’t be loaded.', detail: null }); }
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
        if (cause instanceof RuntimeError && ['provider_unavailable', 'invalid_conversation'].includes(cause.code)) {
          pending.current = null; setError(failure(cause, 'These provider settings weren’t accepted. Check the endpoint and model.'));
        } else setError(failure(cause, 'Provider settings weren’t saved. Retry to send the same change.'));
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
    } catch { setKeyError({ message: 'The session key wasn’t updated. Enter it again to retry.', detail: null }); }
    finally { setBusy(false); }
  }
  // Opened from the tools row or from a failed send's "Set up provider"; either way it loads fresh settings.
  const loadOnOpen = useRef(load); loadOnOpen.current = load;
  useEffect(() => {
    setCredential('');
    if (open) void loadOnOpen.current(); else { epoch.current++; pending.current = null; }
  }, [open]);
  return <Dialog open={open} onOpenChange={value => { if (!busy) onOpenChange(value); }} title="Conversation provider"
    trigger={<Button label="Provider" size="compact" variant="quiet" />}>
    <TextField testID="conversation-provider-endpoint" label="Chat completions endpoint" value={endpoint} autoCapitalize="none" autoCorrect={false}
      editable={!busy && !pending.current} onChangeText={setEndpoint} maxLength={2048} />
    <TextField testID="conversation-provider-model" label="Model" value={model} autoCapitalize="none" autoCorrect={false}
      editable={!busy && !pending.current} onChangeText={setModel} maxLength={256} />
    <Button label={pending.current ? 'Retry saving settings' : 'Save endpoint and model'} disabled={busy || !settings} onPress={() => void save()} />
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      {!settings ? <Button label="Retry loading settings" variant="secondary" disabled={busy} onPress={() => void load()} /> : null}</FailureNotice> : null}
    <Text variant="caption" muted>The key is kept for this session only.</Text>
    <TextField label="Session-only API key" value={credential} onChangeText={setCredential} secureTextEntry
      autoCapitalize="none" autoCorrect={false} autoComplete="off" editable={!busy} maxLength={4096} />
    <Row><Button label="Set session key" variant="secondary" disabled={busy || !credential} onPress={() => void setKey()} />
      <Button label="Clear session key" disabled={busy} variant="quiet" onPress={() => void setKey(true)} /></Row>
    <Text variant="caption">{settings?.sessionCredentialReady ? 'Session credential set' : 'No session credential set'}</Text>
    {keyError ? <FailureNotice message={keyError.message} /> : null}
  </Dialog>;
}

export function RuntimeTrace({ client, generationId, openRevision = 0 }: {
  readonly client: RuntimeClient; readonly generationId: string | null; readonly openRevision?: number;
}) {
  const [open, setOpen] = useState(false);
  const [page, setPage] = useState<ConversationTracePage | null>(null);
  const [after, setAfter] = useState<number | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const [attempt, setAttempt] = useState(0);
  // Only a new request opens the trace; a remount with an earlier request must not.
  const handled = useRef(openRevision);
  useEffect(() => {
    if (openRevision > handled.current) { setAfter(null); setOpen(true); }
    handled.current = openRevision;
  }, [openRevision]);
  useEffect(() => {
    let active = true;
    setPage(null); setError(null);
    if (!open || !generationId) return;
    setBusy(true);
    client.conversationTrace(generationId, after).then(value => { if (active) setPage(value); })
      .catch(cause => { if (active) setError(failure(cause, 'This execution trace couldn’t be read.')); })
      .finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [client, open, generationId, after, attempt]);
  return <Dialog open={open} onOpenChange={value => { setOpen(value); if (value) setAfter(null); }}
    title="Runtime Inspector"
    trigger={<Button label="Runtime Inspector" variant="quiet" size="compact" />}>
    {!generationId ? <Text muted>Select a generated message to inspect its execution.</Text> : null}
    {busy ? <Text accessibilityLiveRegion="polite">Reading execution trace…</Text> : null}
    {page ? <>
      <Text selectable>{page.generation.id} · {page.generation.status}</Text>
      <Text variant="caption" selectable>Started: {clock(page.generation.startedAtMs) ?? 'not started'} · Finished: {clock(page.generation.finishedAtMs) ?? 'not finished'}</Text>
      {page.generation.error ? <Text accessibilityRole="alert">{page.generation.error}</Text> : null}
      <Text variant="caption" selectable>Source inputs: {page.inputs.map(input => `${input.id}@${input.revision}`).join(', ') || 'none'}</Text>
      {page.items.map(row => <View key={row.sequence} style={styles.trace}>
        <Text variant="caption" muted>{row.sequence} · {row.kind} · {clock(row.atMs)}</Text>
        <Text selectable>{row.content}</Text>
      </View>)}
      {!page.items.length ? <Text muted>No execution rows recorded.</Text> : null}
      <Row><Button label="First trace page" variant="secondary" disabled={busy || after === null} onPress={() => setAfter(null)} />
        <Button label="Next trace page" variant="secondary" disabled={busy || page.next === null} onPress={() => setAfter(page.next)} /></Row>
    </> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
    {generationId ? <Button label="Refresh trace" disabled={busy} variant="quiet" onPress={() => setAttempt(value => value + 1)} /> : null}
  </Dialog>;
}
const clock = (ms: number | null) => ms === null ? null
  : new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
const styles = StyleSheet.create(theme => ({
  trace: { gap: theme.spacing.tiny, paddingVertical: theme.spacing.small, ...divider(theme, 'bottom') },
}));
