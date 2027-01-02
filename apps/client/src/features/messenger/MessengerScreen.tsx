import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { FlatList, Platform, ScrollView, View, useWindowDimensions, type ViewToken } from 'react-native';
import { useLocalSearchParams, useNavigation, useRouter } from 'expo-router';
import { useIsFocused, usePreventRemove } from 'expo-router/react-navigation';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { Character, Conversation, ConversationMessage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Avatar } from '@mlearn/ui/avatar';
import { Button } from '@mlearn/ui/button';
import { CapsuleDivider, ControlCapsule, useCapsuleClearance } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { Dialog } from '@mlearn/ui/dialog';
import { Icon } from '@mlearn/ui/icon';
import { AppShell, Row } from '@mlearn/ui/layout';
import { Menu } from '@mlearn/ui/menu';
import { Select } from '@mlearn/ui/select';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { KeyboardAvoidingView } from '@mlearn/ui/keyboard-avoiding-view';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { isFinal } from '../failure';
import { useRuntime, useWindowControlsWidth } from '../../bootstrap/RuntimeProvider';
import { useWordMarks } from '../../bootstrap/ViewPreferences';
import { PronunciationPlayback } from '../inspector';
import { around, lookUpMetText, messageMetText, reads, useMeetings } from '../meeting';
import { useDeveloperMode } from '../../bootstrap/presentationPreferences';
import { AnnotatedText } from '../annotated-text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Inspector, type Inspection } from '../inspector';
import { ProviderDialog } from '../provider';
import { ActionFeedback, CharacterEditor, ConversationEditor, LoadFailure, RuntimeTrace } from './MessengerDialogs';
import { MessageActions, ReplyRecovery } from './MessageActions';
import { messageAnchor, shouldSendComposer, supersededReplies } from './messageFlow';
import { useCharacterPictures } from './useCharacterPictures';
import { useMessenger } from './useMessenger';
import { ConversationSource } from './ConversationSource';
import { CallPanel } from './CallPanel';
import { IntegrateDialog, MemoryDialog, SceneDialog } from './RoomDialogs';
import type { SpeechHost } from '../../bootstrap/RuntimeProvider';
import { characterDescription, characterName, conversationPreviewText, languageOptions, messageStatusLabel, personName } from './conversationPreview';
import { divider, surface } from '@mlearn/ui/surface';
import { LanguageScope, WritingNotice, useLanguageLook } from '../linguistic';
import { useDrawnWriting } from '@mlearn/ui/writing';
import { text, type Phrase } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { candidatesOf } from '@mlearn/runtime-client';

/** Return-to-message hook: /messenger?id=<conversationId>&messageId=<messageId>. */
// The docked chat list's width in a wide window.
const railWidth = 300;
export function MessengerScreen() {
  const host = useRuntime();
  const router = useRouter();
  const windowControlsWidth = useWindowControlsWidth();
  const params = useLocalSearchParams<{ id?: string; messageId?: string; messageSequence?: string;
    materialId?: string; proposalId?: string; reviewSessionId?: string; reviewEncounterId?: string }>();
  if (!host.available) return <AppShell header={{ title: text('place.conversation'), back: { label: text('place.home'), onPress: () => router.dismissTo('/') } }}><Text accessibilityRole="alert">{host.reason}</Text></AppShell>;
  return <MessengerWorkspace client={host.client} initialId={typeof params.id === 'string' ? params.id : ''}
    focusMessageId={typeof params.messageId === 'string' ? params.messageId : undefined}
    focusSequence={typeof params.messageSequence === 'string' && /^\d+$/.test(params.messageSequence)
      && Number(params.messageSequence) < 4294967295 ? Number(params.messageSequence) : undefined}
    materialId={typeof params.materialId === 'string' ? params.materialId : undefined}
    proposalId={typeof params.proposalId === 'string' ? params.proposalId : undefined}
    reviewSessionId={typeof params.reviewSessionId === 'string' ? params.reviewSessionId : undefined}
    reviewEncounterId={typeof params.reviewEncounterId === 'string' ? params.reviewEncounterId : undefined}
    windowControlsWidth={windowControlsWidth} speech={host.speech} />;
}

const historyLabel: Record<Conversation['kind'], Phrase> = {
  room: text('conversation.sharedHistory'), thread: text('conversation.separateHistory'), direct: text('conversation.directHistory'),
};
const conversationSubtitle = (value: Conversation) => text('conversation.subtitle', { purpose: value.purpose.trim() || text('place.conversation'), history: historyLabel[value.kind] });

/** When a message was written, and what became of one that is not whole. Where a failed one offers Retry, that says it. */
function timeLine({ status, text: words, createdAtMs: at }: ConversationMessage, canRetry: boolean): Phrase {
  const state = messageStatusLabel(status);
  return state && (words || status !== 'pending') && !(status === 'failed' && canRetry)
    ? text('conversation.messageTimeState', { at, state }) : text('conversation.messageTime', { at });
}

/** What the AI provider did the last time it was asked; nothing until it was asked. */
function Connection({ answered, wide, onCheck }: { readonly answered: boolean | null; readonly wide: boolean; readonly onCheck: () => void }) {
  const { theme } = useUnistyles();
  // Read on every render: the hook follows a changed theme only once a value was read from it.
  const proved = theme.feedback.success;
  if (answered === null) return null;
  return <View style={styles.connection(wide)} accessibilityLiveRegion="polite">
    {answered ? <Icon name="check" size={16} color={proved} /> : null}
    <Text muted variant="caption" numberOfLines={1}>{answered ? text('provider.connected') : text('provider.notConnected')}</Text>
    {answered ? null : <Button label={wide ? text('provider.check') : text('provider.checkShort')} accessibilityLabel={text('provider.check')} variant="link" size="compact" onPress={onCheck} />}
  </View>;
}

export function MessengerWorkspace({ client, initialId = '', focusMessageId, focusSequence, windowControlsWidth = 0,
  materialId, proposalId, reviewSessionId, reviewEncounterId, speech }: {
  readonly client: RuntimeClient; readonly initialId?: string; readonly focusMessageId?: string;
  readonly focusSequence?: number; readonly windowControlsWidth?: number;
  readonly materialId?: string; readonly proposalId?: string; readonly reviewSessionId?: string; readonly reviewEncounterId?: string;
  readonly speech?: SpeechHost;
}) {
  const read = useTexts();
  const [calling, setCalling] = useState(false);
  const [developerMode] = useDeveloperMode();
  const focused = useIsFocused();
  const messenger = useMessenger(client, initialId, focusSequence, focused);
  const [providerOpen, setProviderOpen] = useState(false);
  const actions = { ...messenger, client, setUpProvider: () => setProviderOpen(true) };
  const runtime = useRuntime();
  const router = useRouter();
  const navigation = useNavigation();
  const { width } = useWindowDimensions();
  const { theme: { spacing } } = useUnistyles();
  const insets = useSafeAreaInsets();
  const wide = width >= 760;
  // Touch: the list's destinations are at the thumb, in its capsule.
  const touch = useFormFactor() !== 'desktop';
  const clearance = useCapsuleClearance();
  const [tab, setTab] = useState<'chats' | 'contacts'>('chats');
  const [filter, setFilter] = useState('all');
  const [rail, setRail] = useState(!initialId);
  const [directPerson, setDirectPerson] = useState<Character | null>(null);
  const [directLanguage, setDirectLanguage] = useState('');
  const [participantId, setParticipantId] = useState('');
  const [traceId, setTraceId] = useState<string | null>(null);
  const [traceOpenRevision, setTraceOpenRevision] = useState(0);
  const [toolsOpen, setToolsOpen] = useState(false);
  const [inspection, setInspection] = useState<Inspection | null>(null);
  const [shownAnalysis, setShownAnalysis] = useState<ReadonlySet<string>>(new Set());
  const [following, setFollowing] = useState(true);
  messenger.setFollowing(following);
  const [loadingOlder, setLoadingOlder] = useState(false);
  const list = useRef<FlatList<ConversationMessage>>(null);
  // An explanation leaves the field and Send free while the learner writes.
  const composer = useRef<View>(null);
  const keepFree = () => composer.current;
  // Everything above the messages.
  const header = useRef<View>(null);
  const sourceHeader = () => header.current;
  const position = useRef({ y: 0, height: 0, viewport: 0 });
  // The scroll this screen last issued; its scroll event is not the learner leaving the tail.
  const requested = useRef<{ readonly offset: number; readonly height: number; readonly isToTail: boolean } | null>(null);
  function toTail(height = position.current.height, viewport = position.current.viewport) {
    scrollTo(Math.max(0, height - viewport), height, true);
  }
  /** Our own scroll, which is not the learner's. The list says where it is a moment later, and may be laid out again
   * before that. */
  function scrollTo(offset: number, height = position.current.height, isToTail = false) {
    requested.current = { offset, height, isToTail };
    position.current.y = Math.min(offset, Math.max(0, height - position.current.viewport));
    list.current?.scrollToOffset({ offset, animated: false });
  }
  /** Takes back as much of a push from `from` as moved the word that is looked up under the header. */
  function keepInspected(from: number) {
    const word = inspection?.anchor;
    const pushed = position.current.y - from;
    if (!word || pushed <= 0) return;
    header.current?.measureInWindow((_x, top, _width, height) => word.measure(({ y }) => {
      const hidden = Math.min(pushed, top + height + spacing.small - y);
      if (hidden > 0) scrollTo(Math.max(0, position.current.y - hidden));
    }));
  }
  /** Whether the end was followed when the list was laid out last. */
  const laidOut = useRef(following);
  const prepend = useRef<{ id: string; y: number } | null>(null);
  const rows = useRef(new Map<string, View>());
  const visibleIds = useRef<string[]>([]);
  // The message whose word is looked up. It keeps its analysis out of view too, as for a moment when the keyboard opens:
  // without it the word is drawn anew, and its panel holds on to one that is gone.
  const inspected = useRef<string | null>(null);
  const locator = inspection?.sourceAnchor?.locator;
  inspected.current = locator?.kind === 'message' ? locator.messageId : null;
  const [inView, setInView] = useState<readonly string[]>([]);
  const meetings = useMeetings(client);
  const writing = useDrawnWriting(useLanguageLook(messenger.conversation?.packageId).writing);
  const readings = useWordMarks().reading;
  useEffect(() => {
    const { id, analysis, messages } = messenger;
    meetings.show(!focused || !id || analysis?.conversationId !== id ? [] : messages.flatMap(message => {
      // What the learner wrote themselves was not put in front of them.
      if (message.role === 'user' || message.status !== 'complete' || !inView.includes(message.id)) return [];
      const found = analysis.messages.find(value => value.messageId === message.id && value.messageRevision === message.revision);
      return found ? [messageMetText(message, id, analysis.packageId, writing, found.tokens, readings && shownAnalysis.has(message.id))] : [];
    }));
  }, [meetings, focused, messenger.id, messenger.analysis, messenger.messages, inView, shownAnalysis, writing, readings]);
  const chat = messenger.conversation;
  const pictureIds = new Map([...messenger.pictures.map(item => [item.characterId, item.picture] as const),
    ...[...messenger.characters, ...messenger.participants].map(character => [character.id, character.picture] as const)]);
  const portraits = useCharacterPictures([...pictureIds.values()].filter(id => id !== null));
  const pictureOf = (characterId: string) => portraits.get(pictureIds.get(characterId) ?? '') ?? null;
  const media = runtime.available ? runtime.authoredMedia : null;
  const languages = messenger.languages ?? [];
  const language = languages.find(item => item.id === chat?.packageId)?.displayName;
  const replaced = supersededReplies(messenger.messages);
  // A replaced attempt that produced no text has nothing to read; its retry is the reply shown.
  // After a lost search nothing is known to match it.
  const shown = messenger.lost.history ? [] : messenger.messages.filter(message => !replaced.has(message.id) || message.text);
  const retryable = (message: ConversationMessage) => Boolean(message.generationId)
    && ['failed', 'cancelled', 'interrupted'].includes(message.status) && !replaced.has(message.id);
  useEffect(() => { setShownAnalysis(new Set()); }, [chat?.id]);
  const selected = useRef(messenger.id); selected.current = messenger.id;
  usePreventRemove(focused, ({ data }) => {
    const id = selected.current;
    void messenger.act({ origin: chat ? 'composer' : 'rail', run: async () => {
      await messenger.persistDraft();
      if (navigation.isFocused() && selected.current === id) navigation.dispatch(data.action);
    } });
  });
  const visibleChanged = useRef(({ viewableItems }: { viewableItems: ViewToken<ConversationMessage>[] }) => {
    const ids = viewableItems.filter(item => item.isViewable).map(item => item.item.id);
    visibleIds.current = ids; setInView(ids);
    const kept = inspected.current;
    messenger.setVisibleMessages(kept && !ids.includes(kept) ? [kept, ...ids] : ids);
  }).current;
  function restorePrepend() {
    const previous = prepend.current;
    if (!previous) return;
    const node = rows.current.get(previous.id);
    if (!node) return;
    prepend.current = null;
    node.measureInWindow((_x, y) => {
      list.current?.scrollToOffset({ offset: Math.max(0, position.current.y + y - previous.y), animated: false });
    });
  }
  useLayoutEffect(() => {
    restorePrepend();
    // Data updates also clear FlatList's viewability cache. Refresh its measured
    // viewport before admitting analysis of the completed message revisions.
    list.current?.recordInteraction();
  }, [messenger.messages]);
  useEffect(() => {
    setParticipantId(chat?.kind === 'room' ? 'scene' : chat?.participants[0] ?? ''); setInspection(null); setTraceId(null); setTraceOpenRevision(0);
    setDirectPerson(null); setToolsOpen(false); setCalling(false);
  }, [chat?.id]);
  useEffect(() => {
    if (!inspection?.sourceAnchor || inspection.sourceAnchor.locator.kind !== 'message') return;
    const locator = inspection.sourceAnchor.locator;
    if (locator.conversationId !== messenger.id || !messenger.messages.some(message =>
      message.id === locator.messageId && message.revision === locator.messageRevision)) setInspection(null);
  }, [messenger.id, messenger.messages, inspection]);
  useEffect(() => {
    if (!focusMessageId) return;
    const index = shown.findIndex(message => message.id === focusMessageId);
    if (index >= 0) { setRail(false); setFollowing(false); list.current?.scrollToIndex({ index, animated: false, viewPosition: 0.4 }); }
  }, [focusMessageId, messenger.messages.some(message => message.id === focusMessageId)]);
  function select(id: string) { void messenger.select(id); setRail(false); setFollowing(true); setInspection(null); }
  async function openCreated(value: Conversation) { messenger.refreshLists(); await messenger.select(value.id); setRail(false); setFollowing(true); }
  const directPackage = directLanguage || messenger.startLanguage;
  function messagePerson(character: Character) {
    if (!directPackage) return;
    const command = client.prepareConversation({ kind: 'direct', title: read(characterName(character)), purpose: '',
      packageId: directPackage, participants: [character.id] });
    void messenger.act({ origin: 'people', run: async () => {
      const owned = selected.current;
      const value = await client.createConversation(command);
      if (selected.current !== owned) return;
      setDirectPerson(null); await openCreated(value);
    } });
  }
  function archive(character: Character) {
    const command = client.prepareCharacter({ ...character, archived: !character.archived });
    void messenger.act({ origin: 'people', run: async () => {
      const saved = await client.saveCharacter(command);
      await messenger.characterChanged(saved);
    } });
  }
  function discard() {
    if (!chat) return;
    const command = client.prepareConversationDiscard(chat);
    void messenger.act({ origin: 'header', run: async () => {
      await client.discardConversation(command); messenger.refreshLists(); messenger.leaveDiscarded(command.id); setRail(true);
    } });
  }
  function stop() {
    const generationId = messenger.generation?.id
      ?? messenger.messages.find(message => ['pending', 'partial'].includes(message.status))?.generationId;
    if (!generationId) return;
    const command = client.prepareConversationStop(generationId);
    void messenger.act({ origin: 'composer', run: async () => {
      await client.stopConversationGeneration(command); await messenger.refreshCurrent();
    } });
  }
  async function older() {
    setFollowing(false); setLoadingOlder(true);
    await messenger.act({ origin: 'history', run: () => messenger.olderPage(async () => {
      const first = visibleIds.current[0];
      const node = rows.current.get(first);
      if (Platform.OS !== 'web' || !node) return;
      await new Promise<void>(resolve => {
        node.measureInWindow((_x, y) => { prepend.current = { id: first, y }; resolve(); });
      });
    }) });
    setLoadingOlder(false);
  }
  const heldAtTail = following && !messenger.historyQuery && !focusMessageId;
  const active = messenger.messages.some(message => ['pending', 'partial'].includes(message.status));
  async function respondent() {
    if (!chat) return null;
    if (chat.kind !== 'room' || participantId !== 'scene') return participantId || null;
    return (await client.prepareConversationContext(chat)).nextSpeaker;
  }
  const unsearched = Boolean(messenger.lost.lists && messenger.listQuery.trim());
  const chats = unsearched ? [] : messenger.chats.filter(value => filter === 'all' || value.kind === filter);
  const characters = unsearched ? [] : messenger.characters;
  /** A person's name from wherever this screen knows it. */
  const nameOf = (id: string) => personName(id, [...messenger.participants, ...messenger.characters], chat ?? undefined);
  const languagesLost = messenger.lost.languages ? <LoadFailure failure={messenger.lost.languages} retry={text('language.retryList')}
    onRetry={() => messenger.reload('languages')} /> : null;
  /** Without a language no conversation can be started: why, and the way to one. */
  const languageNotice = (close: () => void) => languages.length || !messenger.languages && !languagesLost ? null : languagesLost
    ?? <View style={styles.notInstalled}>
      <Text muted>{text('conversation.needsPackage')}</Text>
      <Button label={text('language.getPackages')} variant="secondary"
        onPress={() => { close(); router.push({ pathname: '/settings', params: { section: 'languages' } }); }} />
    </View>;
  const filtered = filter !== 'all' || !!messenger.listQuery.trim();
  const noConversations = messenger.listsReady && !filtered && chats.length === 0;
  const selectedTrace = traceId ?? [...messenger.messages].reverse().find(message => message.generationId)?.generationId ?? null;
  const replyingTo = messenger.draft?.replyTo ? messenger.messages.find(message => message.id === messenger.draft?.replyTo?.id) : undefined;
  const sendBlocked = messenger.busy ? text('conversation.sending') : messenger.retry?.origin === 'composer' ? text('conversation.retryFirst')
    : !participantId ? text('conversation.needsAnswerer') : !messenger.draft?.text.trim() ? text('conversation.needsMessage') : null;
  function submit() {
    if (!chat || active || messenger.busy) return;
    setFollowing(true);
    messenger.send(chat.kind === 'room' && participantId === 'scene' ? respondent : participantId);
  }
  const details = chat ? <ConversationEditor key={`details:${chat.id}`} actions={actions} conversation={chat}
    people={[...messenger.participants, ...messenger.characters.filter(character => !messenger.participants.some(person => person.id === character.id))]}
    languages={languages} startLanguage={messenger.startLanguage} onSaved={openCreated}
    trigger={<Button label={text('conversation.details')} icon="settings" variant="quiet" size="compact" disabled={messenger.busy} />} /> : null;
  const composerField = chat ? <TextField testID="conversation-composer" label={text('conversation.message')} placeholder={language && wide ? text('conversation.writeIn', { language }) : text('conversation.messagePlaceholder')} variant="composer" multiline value={messenger.draft?.text ?? ''}
            trailing={active ? <Button label={text('action.stop')} icon="stop" iconOnly variant="quiet" size="compact"
              disabled={messenger.busy} onPress={stop} />
              : <Button label={text('conversation.send')} icon="send" iconOnly variant="quiet" size="compact" tooltip={sendBlocked ?? text('conversation.send')}
                disabled={Boolean(sendBlocked)} onPress={submit} />}
            onChangeText={messenger.changeDraft} editable={Boolean(messenger.draft) && !messenger.busy} maxLength={8192} onBlur={messenger.saveDraftOnBlur}
            onKeyPress={event => {
              const native = event.nativeEvent;
              const shift = 'shiftKey' in native && native.shiftKey === true;
              const composing = 'isComposing' in native && native.isComposing === true;
              const code = 'keyCode' in native && typeof native.keyCode === 'number' ? native.keyCode : undefined;
              if (Platform.OS === 'web' && shouldSendComposer(native.key, shift, composing, code)) {
                event.preventDefault(); submit();
              }
            }} /> : null;
  // The open conversation says it for its own language.
  const listed = chats.filter(value => !wide || value.packageId !== chat?.packageId).map(value => {
    const preview = messenger.previews.find(item => item.conversationId === value.id);
    return { packageId: value.packageId, text: [value.title, value.purpose, preview?.text ?? ''].join(' ') };
  });
  return <View style={styles.screen(insets.top, insets.bottom)}><KeyboardAvoidingView style={styles.workspace}
    behavior={Platform.OS === 'ios' ? 'padding' : 'height'} enabled={Platform.OS !== 'web'}>
    {wide || rail ? <View style={styles.rail(wide, windowControlsWidth)}>
      <View style={styles.railHeader}><Row>
        {touch ? null : <Button label={text('place.home')} icon="arrowLeft" iconOnly variant="quiet" size="compact" disabled={messenger.busy}
          onPress={() => router.dismissTo('/')} />}
        <View style={styles.grow}><Text variant="heading">{tab === 'chats' ? text('conversation.chats') : text('contact.all')}</Text></View>
        {tab === 'chats' ? <ConversationEditor key={`new:${messenger.id}`} actions={actions} conversation={null}
          people={messenger.characters} languages={languages} startLanguage={messenger.startLanguage} languageNotice={languageNotice} onSaved={openCreated}
          trigger={<Button label={text('conversation.newThread')} icon="plus" iconOnly variant="quiet" size="compact" disabled={messenger.busy} />} />
          : <CharacterEditor actions={actions} character={null} picture={null} media={media} onSaved={messenger.characterChanged}
            trigger={<Button label={text('contact.new')} icon="plus" iconOnly variant="quiet" size="compact" disabled={messenger.busy} />} />}
      </Row></View>
      <View style={styles.railControls}>
        <TextField testID="conversation-search" label={tab === 'chats' ? text('conversation.searchAll') : text('contact.search')} variant="search"
          placeholder={text('action.search')} value={messenger.listQuery} onChangeText={messenger.setListQuery} maxLength={256} />
        {touch ? null : <SegmentedControl value={tab} options={[{ value: 'chats', label: text('conversation.chats') }, { value: 'contacts', label: text('contact.all') }]}
          onValueChange={value => setTab(value === 'contacts' ? 'contacts' : 'chats')} />}
        {tab === 'chats' ? <Select label={text('conversation.filter')} value={filter} onValueChange={setFilter}
          options={[{ value: 'all', label: text('conversation.every') }, { value: 'room', label: text('conversation.sharedHistory') },
            { value: 'thread', label: text('conversation.separateHistory') }, { value: 'direct', label: text('conversation.direct') }]} />
          : <Select label={text('contact.filter')} value={messenger.archived ? 'archived' : 'active'} onValueChange={value => messenger.setArchived(value === 'archived')}
            options={[{ value: 'active', label: text('contact.active') }, { value: 'archived', label: text('contact.archived') }]} />}
        <ActionFeedback actions={actions} origin={!wide && messenger.origin === 'composer' ? 'composer' : 'rail'} />
        {languagesLost}
        {messenger.lost.lists ? <LoadFailure failure={messenger.lost.lists} retry={text('conversation.retryLists')} onRetry={() => messenger.reload('lists')} /> : null}
      </View>
      <ScrollView style={styles.scroll} contentContainerStyle={[styles.railList, touch && { paddingBottom: clearance }]} keyboardShouldPersistTaps="handled">
        {tab === 'chats' ? <>
          <WritingNotice of={listed} />
          {chats.map(value => {
            const preview = messenger.previews.find(item => item.conversationId === value.id);
            return <LanguageScope key={value.id} packageId={value.packageId}><Button label={value.title}
              leading={<Avatar pictures={value.participants.map(pictureOf)} />}
              description={conversationSubtitle(value)}
              detail={preview ? conversationPreviewText(preview) : undefined}
              meta={preview ? text('conversation.previewDay', { at: preview.createdAtMs }) : undefined}
              variant="navigation" size="row" accessibilityState={{ selected: messenger.id === value.id }} disabled={messenger.busy}
              onPress={() => select(value.id)} /></LanguageScope>;
          })}
          {messenger.listsReady && !chats.length
            ? <View style={styles.listEmpty}><Text muted variant="caption">{filtered ? text('conversation.noMatch') : text('conversation.none')}</Text>
              {filtered ? <Button label={messenger.listQuery.trim() ? text('action.clearSearch') : text('conversation.showAll')} variant="secondary" size="compact"
                onPress={() => { messenger.setListQuery(''); setFilter('all'); }} /> : null}
              {noConversations ? <ConversationEditor actions={actions} conversation={null}
                people={messenger.characters} languages={languages} startLanguage={messenger.startLanguage} languageNotice={languageNotice} onSaved={openCreated}
                trigger={<Button label={text('conversation.start')} variant="secondary" size="compact" disabled={messenger.busy} />} /> : null}</View> : null}
        </> : <>
          {characters.map(character => <View key={character.id} style={styles.person}>
            <View style={styles.grow}><CharacterEditor key={`${character.id}:${character.revision}`} actions={actions} character={character} onSaved={messenger.characterChanged}
              picture={pictureOf(character.id)} media={media}
              trigger={<Button label={characterName(character)} leading={<Avatar pictures={[pictureOf(character.id)]} />} detail={characterDescription(character)} variant="navigation" size="row" disabled={messenger.busy} />} /></View>
            <Row>
              {!character.archived ? <Dialog open={directPerson?.id === character.id}
                onOpenChange={value => { if (!messenger.busy) { setDirectPerson(value ? character : null); if (value) setDirectLanguage(''); } }}
                title={text('conversation.messagePerson', { person: characterName(character) })}
                trigger={<Button label={text('conversation.message')} icon="conversation" iconOnly variant="quiet" size="compact" disabled={messenger.busy} />}>
                {languageNotice(() => setDirectPerson(null)) ?? <>
                  <Select label={text('conversation.directLanguage')} value={directPackage} onValueChange={setDirectLanguage} options={languageOptions(languages)} />
                  <Button label={text('conversation.open')} disabled={!directPackage || messenger.busy} onPress={() => messagePerson(character)} />
                </>}
                <ActionFeedback actions={actions} origin="people" />
              </Dialog> : null}
              <Menu label={text('conversation.moreFor', { person: characterName(character) })} icon="more" variant="quiet" disabled={messenger.busy}
                actions={[{ id: 'archive', label: character.archived ? text('contact.restore') : text('contact.archive'), onPress: () => archive(character) }]} />
            </Row>
          </View>)}
          {messenger.listsReady && !messenger.characters.length ? <View style={styles.listEmpty}><Text muted variant="caption">{messenger.listQuery.trim() ? text('contact.noMatch')
            : messenger.archived ? text('contact.noneArchived') : text('contact.none')}</Text>
            {messenger.listQuery.trim() ? <Button label={text('action.clearSearch')} variant="secondary" size="compact"
              onPress={() => messenger.setListQuery('')} />
              : messenger.archived ? null : <CharacterEditor actions={actions} character={null} picture={null} media={media} onSaved={messenger.characterChanged}
                trigger={<Button label={text('contact.add')} variant="secondary" size="compact" disabled={messenger.busy} />} />}</View> : null}
          <ActionFeedback actions={actions} origin="people" />
        </>}
        {(tab === 'contacts' ? messenger.characterNext : messenger.chatNext) ? <Button label={tab === 'contacts' ? text('contact.more') : text('conversation.more')}
          variant="quiet" size="compact" disabled={messenger.busy}
          onPress={() => void messenger.act({ origin: 'rail', run: () => messenger.moreLists(tab === 'contacts') })} /> : null}
      </ScrollView>
      {touch ? <ControlCapsule label={text('place.all')}>
        <Button label={text('place.home')} icon="home" iconOnly variant="capsule" size="compact" disabled={messenger.busy}
          onPress={() => router.dismissTo('/')} />
        <CapsuleDivider />
        <Button label={text('conversation.chats')} variant="capsule" size="compact" accessibilityState={{ selected: tab === 'chats' }} onPress={() => setTab('chats')} />
        <Button label={text('contact.all')} variant="capsule" size="compact" accessibilityState={{ selected: tab === 'contacts' }} onPress={() => setTab('contacts')} />
      </ControlCapsule> : null}
    </View> : null}
    {wide || !rail ? <LanguageScope packageId={chat?.packageId}><View style={styles.main}>
      <View ref={header} collapsable={false}>
      <View style={styles.header(wide ? 0 : windowControlsWidth)}>
        {!wide ? <Button label={text('conversation.chatsAndContacts')} icon="arrowLeft" iconOnly variant="quiet" size="compact" onPress={() => setRail(true)} /> : null}
        {chat ? <Avatar pictures={chat.participants.map(pictureOf)} size={32} /> : null}
        <View style={styles.heading(wide)}>
          <View style={styles.name}><Text variant="section" numberOfLines={1}>{chat?.title ?? text('activity.messenger')}</Text></View>
          {chat ? <View style={styles.about(wide)}>
            {wide || messenger.answered !== false
              ? <View style={styles.kind}><Text muted variant="caption" numberOfLines={1}>{conversationSubtitle(chat)}</Text></View> : null}
            <Connection answered={messenger.answered} wide={wide} onCheck={() => { setToolsOpen(true); setProviderOpen(true); }} />
          </View> : null}
        </View>
        {chat ? <Button label={calling ? text('call.end') : text('call.start')} icon="phone" iconOnly variant="quiet" size="compact"
          accessibilityState={{ selected: calling }} disabled={messenger.busy && !calling} onPress={() => setCalling(value => !value)} /> : null}
        <Button label={text('conversation.actions')} icon="more" iconOnly variant="quiet" size="compact"
          accessibilityState={{ expanded: toolsOpen }} onPress={() => setToolsOpen(value => !value)} />
      </View>
      <View style={[styles.tools, !toolsOpen && styles.closedTools]}>
        <Row>
        {details}
        <ProviderDialog client={client} open={providerOpen}
          onOpenChange={setProviderOpen} onChanged={messenger.providerChanged} />
        {developerMode ? <RuntimeTrace key={`trace:${messenger.id}`} client={client} generationId={selectedTrace} openRevision={traceOpenRevision} /> : null}
        {chat?.kind === 'thread' ? <Button label={text('conversation.discardThread')} variant="quiet" tone="negative" size="compact"
          disabled={messenger.busy || active} onPress={discard} /> : null}
        {chat?.kind === 'thread' ? <IntegrateDialog client={client} thread={chat} messages={messenger.messages}
          onIntegrated={async room => { messenger.refreshLists(); await messenger.select(room.id); }} /> : null}
        {chat?.kind === 'room' ? <SceneDialog key={chat.id} client={client} conversation={chat} /> : null}
        {chat?.kind === 'room' ? <MemoryDialog key={`${chat.id}:${chat.revision}`} client={client} conversation={chat} people={messenger.participants} /> : null}
        </Row>
        {chat ? <TextField label={text('conversation.searchThis')} placeholder={text('conversation.searchThisPlaceholder')} variant="search" value={messenger.historyQuery}
          onChangeText={value => { setFollowing(false); messenger.setHistoryQuery(value); }} maxLength={256} /> : null}
      </View>
      {messenger.lost.people ? <View style={styles.notice}><LoadFailure failure={messenger.lost.people} retry={text('conversation.retryPeople')}
        onRetry={() => messenger.reload('people')} /></View> : null}
      {messenger.error && messenger.origin === 'header' ? <View style={styles.notice}><ActionFeedback actions={actions} origin="header" /></View> : null}
      {messenger.pending ? <Text accessibilityLiveRegion="polite">{text('conversation.loadingOne')}</Text> : null}
      </View>
      {chat ? <>
        {/* RN Web retains an empty render window until idle work runs. Remount at
            the empty boundary until its list initializes newly arrived rows eagerly. */}
        <FlatList key={Platform.OS === 'web' && shown.length === 0 ? 'empty' : 'history'}
          ref={list} testID="conversation-history" style={styles.scroll} contentContainerStyle={styles.history}
          data={shown} keyExtractor={message => message.id}
          keyboardShouldPersistTaps="handled" onViewableItemsChanged={visibleChanged}
          viewabilityConfig={{ itemVisiblePercentThreshold: 1 }}
          maintainVisibleContentPosition={Platform.OS === 'web' ? undefined : { minIndexForVisible: 0 }}
          onLayout={event => {
            const { height } = event.nativeEvent.layout;
            const before = position.current.viewport, resized = before !== height, from = position.current.y;
            position.current.viewport = height;
            // A notice or a taller composer takes its room here; the newest message stays in view above it.
            if (resized && heldAtTail) toTail();
            // Further up, what stood just above the field stays there, such as a word that is being explained while the
            // keyboard opens. "Latest" comes and goes while the learner scrolls, and must not move what they scroll.
            else if (resized && before && laidOut.current === following && !prepend.current)
              scrollTo(Math.max(0, position.current.y + before - height));
            if (resized && before) keepInspected(from);
            laidOut.current = following;
          }}
          onScroll={event => {
            const y = event.nativeEvent.contentOffset.y;
            const tail = event.nativeEvent.contentSize.height - event.nativeEvent.layoutMeasurement.height;
            const pending = requested.current;
            requested.current = null;
            // Our tail scroll lands at its offset, or short of it when it was issued before the list
            // measured its viewport; then finish it with the measured extent instead of unfollowing.
            if (pending && Math.abs(y - Math.min(pending.offset, pending.height - event.nativeEvent.layoutMeasurement.height)) < 1) {
              if (pending.isToTail && following && y < tail - 1) toTail(event.nativeEvent.contentSize.height, event.nativeEvent.layoutMeasurement.height);
            }
            // Content growth can emit a scroll event without moving the view.
            // That is not the learner leaving the live tail. Nor is our own scroll, seen after the list or its content
            // took another size that is not laid out here yet: the layout then finds the tail again.
            else if (y !== position.current.y
              && Math.abs(event.nativeEvent.layoutMeasurement.height - position.current.viewport) < 1
              && Math.abs(event.nativeEvent.contentSize.height - position.current.height) < 1)
              setFollowing(!messenger.historyQuery && tail - y < 64);
            position.current.y = y;
          }}
          scrollEventThrottle={64}
          onScrollToIndexFailed={({ index, averageItemLength }) => {
            list.current?.scrollToOffset({ offset: index * averageItemLength, animated: false });
          }}
          onContentSizeChange={(_width, height) => {
            const previous = prepend.current; position.current.height = height;
            if (previous) {
              restorePrepend();
            } else if (heldAtTail) {
              // FlatList.scrollToEnd estimates unmeasured variable-height rows;
              // content-size callbacks already supply the real layout extent.
              toTail();
            }
          }}
          ListHeaderComponent={<View style={styles.historyTools}>
            {messenger.older !== null ? <Button label={text('conversation.older')} variant="quiet" size="compact" busy={loadingOlder} onPress={() => void older()} /> : null}
            <ActionFeedback actions={actions} origin="history" />
          </View>}
          ListEmptyComponent={messenger.lost.history ? <LoadFailure failure={messenger.lost.history}
            retry={messenger.historyQuery ? text('search.retry') : text('conversation.retryMessages')} onRetry={() => messenger.reload('history')} />
            : <Text muted>{text('conversation.noMessages')}</Text>}
          renderItem={({ item: message }) => {
            const analyzed = messenger.analysis?.messages.find(value => value.messageId === message.id
              && value.messageRevision === message.revision && value.contentRevision === message.contentRevision);
            return <View ref={node => { if (node) rows.current.set(message.id, node); else rows.current.delete(message.id); }}
              style={[styles.messageRow, message.role === 'user' && styles.authoredRow]}>
              {message.role === 'assistant' ? <Text muted variant="sidebarTitle">{message.participantId ? nameOf(message.participantId) : text('conversation.assistant')}</Text> : null}
              {message.text || message.status === 'deleted' || message.status === 'pending' ? <View style={[styles.bubble, message.role === 'user' && styles.authoredBubble]}>
                {message.status === 'deleted' ? <Text muted>{text('conversation.deleted')}</Text>
                  : !message.text ? <Text muted accessibilityLiveRegion="polite">{text('conversation.replying')}</Text> : <AnnotatedText variant="body" rawText={message.text}
                  packageId={messenger.analysis?.packageId}
                  analysis={message.status === 'complete' && shownAnalysis.has(message.id) ? analyzed ?? null : null}
                  annotations={messenger.analysis?.annotations.filter(annotation => annotation.messageId === message.id) ?? []}
                  onInspect={(token, anchor) => {
                    if (!messenger.analysis || !analyzed) return;
                    const sourceAnchor = messageAnchor(message, messenger.analysis.packageId, messenger.analysis.packageVersion, token);
                    const word = { sourceForm: token.displayText ?? token.text, words: candidatesOf(token), sourceAnchor,
                      ...around({ sound: readings && reads(token) }) };
                    const openedAt = meetings.opened(lookUpMetText('messenger', messenger.analysis.packageId, writing, word));
                    // A wide window keeps the Inspector in the conversation pane, beside the docked chat list.
                    setInspection({ ...word, openedAt,
                      anchor: { ...anchor, keepFree, sourceHeader, ...(wide ? { region: { x: railWidth, width: width - railWidth } } : {}) },
                      // The message stays in view above the Inspector, so its sentence is not repeated there.
                      context: sourceAnchor.text, packageRevision: messenger.analysis.packageRevision });
                  }} />}
              </View> : null}
              {message.delivery ? <Text muted variant="detail" selectable>{message.delivery.interrupted
                // Playback time is known, not which words were heard, so the share is approximate.
                ? text('conversation.interruptedAt', { share: message.delivery.deliveredChars / Math.max(1, [...message.text].length) })
                : text('conversation.spokenInFull')}</Text> : null}
              {message.integratedFrom ? <Text muted variant="detail">{text('conversation.fromPractice')}</Text> : null}
              <View style={styles.meta(message.role === 'user')}><Text muted variant="detail">{timeLine(message, retryable(message))}</Text>
                {message.status === 'complete' && message.role === 'assistant' ? <Button
                  label={shownAnalysis.has(message.id) ? text('conversation.hideAnalysis') : text('conversation.showAnalysis')} variant="link" size="compact"
                  disabled={!analyzed} accessibilityHint={analyzed ? undefined
                    : messenger.analysisError ? text('conversation.notAnalyzed') : text('conversation.analyzing')}
                  accessibilityState={{ expanded: shownAnalysis.has(message.id) }}
                  onPress={() => setShownAnalysis(previous => {
                    const present = new Set(messenger.messages.map(value => value.id));
                    const next = new Set([...previous].filter(id => present.has(id)));
                    if (next.has(message.id)) next.delete(message.id); else next.add(message.id);
                    return next;
                  })} /> : null}
                {message.status === 'complete' && message.participantId ? <PronunciationPlayback client={client} recessive
                  speech={runtime.available ? runtime.speech : undefined} text={message.text}
                  labels={{ play: text('conversation.replay'), stop: text('conversation.stopReplay'), preparing: text('conversation.preparingReplay') }}
                  onOpenVoiceSettings={() => router.push({ pathname: '/settings', params: { section: 'ai' } })} /> : null}
                <MessageActions key={`${message.id}:${message.revision}`} actions={actions} message={message} conversation={chat}
                  packageVersion={messenger.analysis?.packageVersion ?? null} retryable={retryable(message)}
                  row={() => rows.current.get(message.id) ?? null} keepFree={keepFree} sourceHeader={sourceHeader}
                  onReply={() => messenger.changeDraft(messenger.draft?.text ?? '', { id: message.id, revision: message.revision })}
                  onTrace={developerMode ? () => { setToolsOpen(true); setTraceId(message.generationId); setTraceOpenRevision(value => value + 1); } : undefined} /></View>
              {/* A failed edit, delete or retry reports under its message, never inside the metadata row. */}
              <ActionFeedback actions={actions} origin={`message:${message.id}`} />
              {retryable(message) ? <ReplyRecovery actions={actions} message={message} conversation={chat}
                why={messenger.generation?.assistantMessageId === message.id ? messenger.generation.failure : null} /> : null}
            </View>;
          }} />
        {messenger.analysisError ? <View style={styles.notice}><FailureNotice message={messenger.analysisError.message} detail={messenger.analysisError.detail}>
          {isFinal(messenger.analysisError) ? null : <Button label={text('conversation.retryAnalysis')} variant="secondary" size="compact" onPress={messenger.retryAnalysis} />}</FailureNotice></View> : null}
        {calling ? <CallPanel client={client} speech={speech} conversation={chat} participants={messenger.participants}
          nextSpeaker={respondent} say={messenger.say} refresh={messenger.refreshCurrent} onEnd={() => setCalling(false)} /> : <View ref={composer} style={styles.composer}>
          {!following || messenger.historyQuery ? <Button label={text('conversation.latest')} variant="secondary" size="compact"
            onPress={() => { setFollowing(true); messenger.latest(); toTail(); }} /> : null}
          {messenger.draft?.replyTo ? <Row><View style={styles.grow}><Text variant="caption" numberOfLines={1}>
            {replyingTo?.text ? text('conversation.replyingToText', { message: replyingTo.text }) : text('conversation.replyingToEarlier')}</Text></View>
            <Button label={text('conversation.cancelReply')} variant="quiet" size="compact" onPress={() => messenger.changeDraft(messenger.draft?.text ?? '', null)} /></Row> : null}
          {composerField}
          <ActionFeedback actions={actions} origin="composer" />
          <WritingNotice />
          <View style={styles.belowField(wide)}>
            <View style={styles.shrink}><Text muted variant="caption">{text('conversation.aiNotice')}</Text></View>
            {chat.participants.length > 1 ? <Select label={text('conversation.answerer')} variant="status" value={participantId} onValueChange={setParticipantId}
              options={[...(chat.kind === 'room' ? [{ value: 'scene', label: text('conversation.bySceneChoice') }] : []),
                ...chat.participants.filter(id => !chat.absent.includes(id))
                  .map(id => ({ value: id, label: nameOf(id), quotes: null }))]} /> : null}
          </View>
        </View>}
      </> : !messenger.pending ? <View style={styles.empty}>
        {messenger.lost.conversation ? <LoadFailure failure={messenger.lost.conversation} retry={text('conversation.reload')}
          onRetry={() => messenger.reload('conversation')} /> : null}
      </View> : null}
    </View></LanguageScope> : null}
    {inspection && chat ? <Inspector inspection={inspection} packageId={chat.packageId} client={client}
      onBeforeNavigate={messenger.persistDraft} onProviderChanged={messenger.providerChanged}
      onChanged={async () => { messenger.retryAnalysis(); }} onClose={() => setInspection(null)} /> : null}
    {materialId || proposalId || reviewSessionId && reviewEncounterId ? <ConversationSource client={client} meetings={meetings}
      materialId={materialId} proposalId={proposalId} reviewSessionId={reviewSessionId} reviewEncounterId={reviewEncounterId}
      onKnowledgeChanged={messenger.retryAnalysis} /> : null}
  </KeyboardAvoidingView></View>;
}

const styles = StyleSheet.create(theme => ({
  screen: (top: number, bottom: number) => ({ flex: 1, minHeight: 0, paddingTop: top, paddingBottom: bottom, ...surface(theme, 'page') }),
  workspace: { flex: 1, minHeight: 0, flexDirection: 'row' },
  rail: (wide: boolean, controls: number) => ({ width: wide ? railWidth : '100%', minWidth: 0,
    ...surface(theme, 'pane', { edges: wide ? ['right'] : [] }), paddingTop: Math.max(theme.spacing.small, controls ? 28 : 0), gap: theme.spacing.compact }),
  railHeader: { paddingHorizontal: theme.spacing.compact },
  railControls: { gap: theme.spacing.small, paddingHorizontal: theme.spacing.compact },
  railList: { gap: theme.spacing.tiny, paddingHorizontal: theme.spacing.small, paddingBottom: theme.spacing.medium },
  person: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  notInstalled: { gap: theme.spacing.compact, alignItems: 'flex-start' },
  listEmpty: { gap: theme.spacing.small, alignItems: 'flex-start', paddingHorizontal: theme.spacing.small },
  // The time stands at the bubble's outer edge, on the writer's side.
  meta: (authored: boolean) => ({ flexDirection: authored ? 'row-reverse' : 'row', flexWrap: 'wrap', alignItems: 'center',
    maxWidth: '100%', gap: theme.spacing.tiny, paddingHorizontal: theme.spacing.tiny }),
  heading: (wide: boolean) => ({ flex: 1, minWidth: 0, ...(wide ? { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.large } : {}) }),
  name: { flexShrink: 1, minWidth: 0 },
  about: (wide: boolean) => ({ flexDirection: 'row', alignItems: 'center', minWidth: 0, gap: theme.spacing.small, ...(wide ? { flexGrow: 1, flexShrink: 2 } : {}) }),
  kind: { flexGrow: 1, flexShrink: 1, minWidth: 0 },
  // Under the name, a touch target reaches past its line instead of making the header taller.
  connection: (wide: boolean) => ({ flexDirection: 'row', alignItems: 'center', flexShrink: 0, gap: theme.spacing.tiny,
    ...(wide ? {} : { marginVertical: -theme.spacing.compact }) }),
  main: { flex: 1, minWidth: 0, minHeight: 0 },
  grow: { flex: 1, minWidth: 0 },
  header: (controls: number) => ({ minHeight: 64, flexDirection: 'row', alignItems: 'center', paddingHorizontal: theme.spacing.comfortable,
    paddingLeft: Math.max(theme.spacing.comfortable, controls),
    gap: theme.spacing.small, ...divider(theme, 'bottom') }),
  tools: { paddingHorizontal: theme.spacing.comfortable, paddingVertical: theme.spacing.small, gap: theme.spacing.small },
  closedTools: { display: 'none' },
  scroll: { flex: 1, minHeight: 0 },
  history: { padding: theme.spacing.comfortable, gap: theme.spacing.tiny },
  notice: { paddingHorizontal: theme.spacing.comfortable, paddingVertical: theme.spacing.small },
  historyTools: { gap: theme.spacing.small },
  messageRow: { alignItems: 'flex-start', gap: theme.spacing.tiny },
  authoredRow: { alignItems: 'flex-end' },
  bubble: { maxWidth: '92%', minWidth: 0, paddingVertical: theme.spacing.small, paddingHorizontal: theme.spacing.compact,
    ...surface(theme, 'message', { tail: 'start' }) },
  authoredBubble: surface(theme, 'authoredMessage', { tail: 'end' }),
  belowField: (wide: boolean) => ({ gap: theme.spacing.small, ...(wide ? { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between' } : { alignItems: 'flex-start' }) }),
  shrink: { flexShrink: 1, minWidth: 0 },
  composer: { gap: theme.spacing.small, padding: theme.spacing.comfortable, ...divider(theme, 'top') },
  empty: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: theme.spacing.large,
    gap: theme.spacing.small, ...surface(theme, 'bar') },
}));
