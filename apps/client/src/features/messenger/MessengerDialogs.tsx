import { useEffect, useRef, useState, type ReactElement, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Character, Conversation, ConversationTraceKind, ConversationTracePage, PackageSummary } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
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
import { LanguageScope } from '../linguistic';
import { characterDescription, characterName, languageOptions, personName } from './conversationPreview';
import { generationStatuses, mediaImportOf, releaseStaged, stageFile, type MaterialMediaHost, type StagedMedia } from '../material';
import { divider } from '@mlearn/ui/surface';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';

const traceKinds: Record<ConversationTraceKind, Phrase> = {
  prompt: text('trace.kind.prompt'), request: text('trace.kind.request'), delta: text('trace.kind.delta'), response: text('trace.kind.response'),
  tool_call: text('trace.kind.toolCall'), tool_result: text('trace.kind.toolResult'), error: text('trace.kind.error'),
};

type Action = { readonly origin: string; readonly refused?: Said; readonly run: () => Promise<void> };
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
    {actions.needsProvider && actions.setUpProvider ? <Button label={text('provider.setUpOne')} size="compact" variant="secondary"
      onPress={actions.setUpProvider} />
      : actions.retry?.origin === origin ? <Button label={text('action.retryAction')} size="compact" variant="secondary"
      disabled={actions.busy} onPress={() => { if (actions.retry) void actions.act(actions.retry); }} /> : null}</FailureNotice>;
}

/** What could not be loaded, and the retry that loads exactly that. */
export function LoadFailure({ failure: problem, retry, onRetry }: {
  readonly failure: Failure; readonly retry: Said; readonly onRetry: () => void;
}) {
  return <FailureNotice message={problem.message} detail={problem.detail}>
    <Button label={text('action.retry')} accessibilityLabel={retry} size="compact" variant="secondary" onPress={onRetry} /></FailureNotice>;
}

export function CharacterEditor({ actions, character, picture, media, trigger, onSaved }: {
  readonly actions: Actions; readonly character: Character | null; readonly trigger: ReactElement;
  /** The saved picture, ready to draw. */
  readonly picture: string | null;
  readonly media: Pick<MaterialMediaHost, 'pick'> | null;
  readonly onSaved: (character: Character) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const read = useTexts();
  const known = character ? { name: read(characterName(character)), description: read(characterDescription(character)) } : { name: '', description: '' };
  const [name, setName] = useState(known.name);
  const [description, setDescription] = useState(known.description);
  const [voice, setVoice] = useState(character?.voice ?? '');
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
    const command = actions.client.prepareCharacter({
      ...(character ?? {}), name, description, voice: voice.trim(), archived: character?.archived ?? false,
      picture: removed ? null : character?.picture ?? null,
    }, picked ? mediaImportOf(picked) : undefined);
    void actions.act({ origin: 'contact-editor',
      refused: picked ? text('contact.pictureRefused') : undefined, run: async () => {
        const saved = await actions.client.saveCharacter(command);
        if (alive.current) { stage(null); await onSaved(saved); setOpen(false); }
      } });
  }
  const kept = !removed && !picked && character?.picture;
  return <Dialog open={open} onOpenChange={value => {
    if (actions.busy) return;
    if (value) { setName(known.name); setDescription(known.description); setVoice(character?.voice ?? ''); setRemoved(false); }
    else stage(null);
    setOpen(value);
  }}
    title={character ? text('contact.edit') : text('contact.new')}
    trigger={trigger}>
    {media ? <Row>
      <Avatar pictures={[kept ? picture : null]} />
      <Button label={kept || picked ? text('contact.changePicture') : text('contact.choosePicture')} variant="secondary" size="compact"
        disabled={actions.busy} onPress={choose} />
      {picked ? <Text muted variant="caption" numberOfLines={1}>{picked.name}</Text> : null}
      {kept || picked ? <Button label={text('contact.removePicture')} variant="quiet" size="compact" disabled={actions.busy}
        onPress={() => { stage(null); setRemoved(true); }} /> : null}
    </Row> : null}
    <TextField testID="conversation-person-name" label={text('contact.name')} value={name} onChangeText={setName} maxLength={256} editable={!actions.busy} />
    <TextField testID="conversation-person-description" label={text('contact.description')} value={description} onChangeText={setDescription} multiline maxLength={8192} editable={!actions.busy} />
    <TextField testID="conversation-person-voice" label={text('contact.voice')} placeholder={text('contact.defaultVoice')} value={voice} onChangeText={setVoice}
      autoCapitalize="none" autoCorrect={false} maxLength={256} editable={!actions.busy} />
    <ActionFeedback actions={actions} origin="contact-editor" />
    <Button label={text('contact.save')} disabled={!name.trim() || actions.busy} onPress={save} />
  </Dialog>;
}

export function ConversationEditor({ actions, conversation, people, languages, startLanguage, languageNotice, onSaved, trigger }: {
  readonly actions: Actions; readonly conversation: Conversation | null; readonly people: readonly Character[];
  readonly languages: readonly PackageSummary[]; readonly startLanguage: string; readonly trigger: ReactElement;
  /** Why no conversation can be started, with the way out; it takes the place of the form. */
  readonly languageNotice?: (close: () => void) => ReactNode;
  readonly onSaved: (conversation: Conversation) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState(conversation?.title ?? '');
  const [purpose, setPurpose] = useState(conversation?.purpose ?? '');
  const [chosenPackage, setPackageId] = useState(conversation?.packageId ?? '');
  const packageId = chosenPackage || startLanguage;
  const [participants, setParticipants] = useState<string[]>(conversation?.participants ?? []);
  const [kind, setKind] = useState<'thread' | 'room'>(conversation?.kind === 'room' ? 'room' : 'thread');
  const [absent, setAbsent] = useState<string[]>(conversation?.absent ?? []);
  const [available, setAvailable] = useState<Character[]>([...people]);
  // Whoever was found by an earlier search keeps their name among the participants.
  const [picked, setPicked] = useState<Character[]>([]);
  const nameOf = (id: string) => personName(id, [...available, ...people, ...picked], conversation ?? undefined);
  const [query, setQuery] = useState('');
  const [peopleAttempt, setPeopleAttempt] = useState(0);
  const [next, setNext] = useState<string | null>(null);
  const [peopleError, setPeopleError] = useState<Failure | null>(null);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  const peopleEpoch = useRef(0);
  useEffect(() => {
    const owned = ++peopleEpoch.current;
    if (!open) return;
    actions.client.characters(query).then(page => {
      if (peopleEpoch.current === owned) { setAvailable(page.items); setNext(page.next); setPeopleError(null); }
    }).catch(cause => { if (peopleEpoch.current === owned) setPeopleError(failure(cause, text('contact.listLost'))); });
    return () => { if (peopleEpoch.current === owned) peopleEpoch.current++; };
  }, [actions.client, query, open, peopleAttempt]);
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
  const missing = !title.trim() ? text('conversation.needsTitle') : !packageId ? text('conversation.needsLanguage')
    : !participants.length ? available.length ? text('conversation.needsPerson') : text('conversation.needsContact') : null;
  function change(value: boolean) {
    if (actions.busy) return;
    if (value) {
      setTitle(conversation?.title ?? ''); setPurpose(conversation?.purpose ?? '');
      setPackageId(conversation?.packageId ?? ''); setPicked([]);
      setParticipants(conversation?.participants ?? []); setAvailable([...people]); setQuery('');
      setKind(conversation?.kind === 'room' ? 'room' : 'thread'); setAbsent(conversation?.absent ?? []);
    }
    setOpen(value);
  }
  const blocked = conversation ? null : languageNotice?.(() => setOpen(false));
  const dialog = { open, onOpenChange: change, title: conversation ? text('conversation.details') : text('conversation.new'), trigger };
  if (blocked) return <Dialog {...dialog}>{blocked}</Dialog>;
  return <LanguageScope packageId={packageId}><Dialog {...dialog}>
    {!conversation ? <SegmentedControl value={kind} onValueChange={value => setKind(value === 'room' ? 'room' : 'thread')}
      options={[{ value: 'thread', label: text('conversation.separateHistory') }, { value: 'room', label: text('conversation.sharedHistory') }]} /> : null}
    <Text variant="caption" muted>{conversation?.kind === 'direct' ? text('conversation.directHelp')
      : (conversation?.kind ?? kind) === 'room' ? text('conversation.sharedHelp')
        : text('conversation.separateHelp')}</Text>
    <TextField label={text('conversation.title')} value={title} onChangeText={setTitle} maxLength={256} editable={!actions.busy} />
    <TextField label={text('conversation.purpose')} value={purpose} onChangeText={setPurpose} maxLength={4096} editable={!actions.busy} multiline />
    <Select label={text('conversation.language')} value={packageId} onValueChange={setPackageId}
      disabled={Boolean(conversation) || actions.busy}
      options={languageOptions(languages, conversation?.packageId)} />
    {conversation?.kind !== 'direct' ? <>
      <Text variant="caption">{text('conversation.participants', { count: participants.length, most: 8 })}</Text>
      {participants.map(id => <Row key={id}>
        {/* Nobody knows the language of a name. */}
        <Text quotes={null}>{nameOf(id)}</Text>
        {conversation?.kind === 'room' ? <Button label={text('conversation.away')} size="compact" variant="secondary"
          accessibilityLabel={text('conversation.isAway', { person: nameOf(id) })}
          accessibilityState={{ selected: absent.includes(id) }} disabled={actions.busy}
          onPress={() => setAbsent(previous => previous.includes(id) ? previous.filter(value => value !== id) : [...previous, id])} /> : null}
        <Button label={text('action.remove')} accessibilityLabel={text('conversation.removePerson', { person: nameOf(id) })}
          variant="quiet" size="compact" disabled={actions.busy} onPress={() => setParticipants(previous => previous.filter(value => value !== id))} />
      </Row>)}
      <TextField label={text('contact.search')} variant="search" value={query} onChangeText={setQuery} maxLength={256} />
      {peopleError ? <LoadFailure failure={peopleError} retry={text('contact.retryList')} onRetry={() => setPeopleAttempt(value => value + 1)} />
        : available.filter(person => !participants.includes(person.id)).map(person => <Button key={person.id}
        label={characterName(person)} detail={characterDescription(person)} quotes={null} variant="navigation" size="compact"
        disabled={participants.length >= 8 || actions.busy}
        onPress={() => { setParticipants(previous => [...previous, person.id]); setPicked(previous => [...previous, person]); }} />)}
      {next && !peopleError ? <Button label={text('contact.more')} variant="quiet" onPress={() => {
        const owned = peopleEpoch.current;
        void actions.client.characters(query, false, next).then(page => {
          if (peopleEpoch.current === owned) { setAvailable(page.items); setNext(page.next); }
        }).catch(cause => { if (peopleEpoch.current === owned) setPeopleError(failure(cause, text('contact.listLost'))); });
      }} /> : null}
    </> : null}
    <ActionFeedback actions={actions} origin="conversation-editor" />
    <Button label={conversation ? text('conversation.save') : kind === 'room' ? text('conversation.create') : text('conversation.createThread')} disabled={!!missing || actions.busy} onPress={save} />
    {missing ? <Text variant="caption" muted>{missing}</Text> : null}
  </Dialog></LanguageScope>;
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
      .catch(cause => { if (active) setError(failure(cause, text('trace.lost'))); })
      .finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [client, open, generationId, after, attempt]);
  return <Dialog open={open} onOpenChange={value => { setOpen(value); if (value) setAfter(null); }}
    title={text('trace.title')}
    trigger={<Button label={text('trace.title')} variant="quiet" size="compact" />}>
    {!generationId ? <Text muted>{text('trace.needsMessage')}</Text> : null}
    {busy ? <Text accessibilityLiveRegion="polite">{text('trace.loading')}</Text> : null}
    {page ? <>
      <Text selectable>{page.generation.id} · {generationStatuses[page.generation.status]}</Text>
      <Text variant="caption" selectable>{text('trace.times', {
        started: page.generation.startedAtMs === null ? text('trace.notStarted') : text('trace.startedAt', { at: page.generation.startedAtMs }),
        finished: page.generation.finishedAtMs === null ? text('trace.notFinished') : text('trace.finishedAt', { at: page.generation.finishedAtMs }) })}</Text>
      {page.generation.failure ? <Text accessibilityRole="alert">{JSON.stringify(page.generation.failure)}</Text> : null}
      <Text variant="caption" selectable>{page.inputs.length
        ? text('trace.inputs', { inputs: page.inputs.map(input => `${input.id}@${input.revision}`) }) : text('trace.noInputs')}</Text>
      {page.items.map(row => <View key={row.sequence} style={styles.trace}>
        <Text variant="caption" muted>{text('trace.row', { number: row.sequence, kind: traceKinds[row.kind], at: row.atMs })}</Text>
        <Text selectable>{row.content}</Text>
      </View>)}
      {!page.items.length ? <Text muted>{text('trace.none')}</Text> : null}
      <Row><Button label={text('trace.firstPage')} variant="secondary" disabled={busy || after === null} onPress={() => setAfter(null)} />
        <Button label={text('trace.nextPage')} variant="secondary" disabled={busy || page.next === null} onPress={() => setAfter(page.next)} /></Row>
    </> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
    {generationId ? <Button label={text('trace.refresh')} disabled={busy} variant="quiet" onPress={() => setAttempt(value => value + 1)} /> : null}
  </Dialog>;
}
const styles = StyleSheet.create(theme => ({
  trace: { gap: theme.spacing.tiny, paddingVertical: theme.spacing.small, ...divider(theme, 'bottom') },
}));
