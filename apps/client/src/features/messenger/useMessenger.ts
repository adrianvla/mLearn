import { useCallback, useEffect, useRef, useState } from 'react';
import { AppState } from 'react-native';
import type { ConversationAnalysisBatch, Contact, ContactPicture, Conversation, ConversationDraft, ConversationGeneration, ConversationMessage, ConversationPreview, ConversationTurn, MessageReference, PluginSummary } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { mergeMessagePage, visibleMessageBatch } from './messageFlow';
import { failure, type Failure } from '../failure';
import { openingLanguage } from '../linguistic';

/** `refused` says what the runtime did not accept, when sending the same again cannot help. */
type Action = { readonly origin: string; readonly refused?: string; readonly run: () => Promise<void> };

/** What this screen loads by itself. Each keeps its own failure until the same load succeeds. */
export type Loaded = 'languages' | 'lists' | 'conversation' | 'people' | 'history';

export function useMessenger(client: RuntimeClient, initialId: string, focusSequence: number | undefined, focused: boolean) {
  const [contacts, setContacts] = useState<Contact[]>([]);
  const [participants, setParticipants] = useState<Contact[]>([]);
  const [chats, setChats] = useState<Conversation[]>([]);
  const [previews, setPreviews] = useState<ConversationPreview[]>([]);
  const [pictures, setPictures] = useState<ContactPicture[]>([]);
  const [contactNext, setContactNext] = useState<string | null>(null);
  const [chatNext, setChatNext] = useState<string | null>(null);
  // Null until they were read, so that none installed is told apart from not known yet.
  const [languages, setLanguages] = useState<PluginSummary[] | null>(null);
  const [startLanguage, setStartLanguage] = useState('');
  const [lost, setLost] = useState<Partial<Record<Loaded, Failure>>>({});
  const [conversation, setConversation] = useState<Conversation | null>(null);
  const [messages, setMessages] = useState<ConversationMessage[]>([]);
  const [older, setOlder] = useState<number | null>(null);
  const [draft, setDraftState] = useState<ConversationDraft | null>(null);
  const [generation, setGeneration] = useState<ConversationGeneration | null>(null);
  // Whether the AI provider answered the last time it was asked; null until it was asked with its present settings.
  const [answered, setAnswered] = useState<boolean | null>(null);
  const [analysis, setAnalysis] = useState<ConversationAnalysisBatch | null>(null);
  const [analysisError, setAnalysisError] = useState<Failure | null>(null);
  const [visible, setVisible] = useState<string[]>([]);
  const [analysisAttempt, setAnalysisAttempt] = useState(0);
  const [pending, setPending] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [origin, setOrigin] = useState('rail');
  const [retry, setRetry] = useState<Action | null>(null);
  // Retrying cannot succeed until a provider exists, so this failure offers setup instead of Retry.
  const [needsProvider, setNeedsProvider] = useState(false);
  const [listQuery, setListQuery] = useState('');
  const [listsReady, setListsReady] = useState(false);
  const [archived, setArchived] = useState(false);
  const [historyQuery, setHistoryQuery] = useState('');
  const [languageAttempt, setLanguageAttempt] = useState(0);
  const [listAttempt, setListAttempt] = useState(0);
  const [peopleAttempt, setPeopleAttempt] = useState(0);
  const [historyAttempt, setHistoryAttempt] = useState(0);
  const [openAttempt, setOpenAttempt] = useState(0);
  const [generationAttempt, setGenerationAttempt] = useState(0);
  const [id, setId] = useState(initialId);
  const scope = useRef(0);
  const currentId = useRef(id); currentId.current = id;
  const workingDraft = useRef<ConversationDraft | null>(null);
  const savedDraft = useRef<ConversationDraft | null>(null);
  const draftCommand = useRef<ReturnType<RuntimeClient['prepareConversationDraft']> | null>(null);
  const rejectedDraft = useRef(false);
  const savingDraft = useRef<Promise<void> | null>(null);
  const runningAction = useRef<number | null>(null);
  const listEpoch = useRef(0);
  const participantEpoch = useRef(0);
  const followingTail = useRef(true);
  const searched = useRef({ id: initialId, query: '', attempt: 0 });
  const settle = useCallback((part: Loaded, problem?: Failure) => {
    setLost(previous => previous[part] === problem ? previous : { ...previous, [part]: problem });
  }, []);
  useEffect(() => { setId(initialId); }, [initialId]);
  // Read again whenever the learner comes back: they may have been away to install a language.
  useEffect(() => {
    if (!focused) return;
    const left = new AbortController();
    const { signal } = left;
    client.snapshot(signal).then(value => {
      if (signal.aborted) return;
      const installed = value.installedPlugins.filter(plugin => plugin.capabilities.includes('read'));
      setLanguages(installed); setStartLanguage(openingLanguage(value, installed)); settle('languages');
    }).catch(cause => { if (!signal.aborted) settle('languages', failure(cause, 'Your languages couldn’t be loaded.')); });
    return () => left.abort();
  }, [client, focused, languageAttempt, settle]);
  useEffect(() => {
    const left = new AbortController();
    const { signal } = left;
    ++listEpoch.current;
    setListsReady(false);
    Promise.all([client.conversationContacts(listQuery, archived, null, signal), client.conversations(listQuery, null, signal)])
      .then(([people, conversations]) => {
        if (signal.aborted) return;
        setContacts(people.items); setContactNext(people.next);
        setChats(conversations.items); setChatNext(conversations.next);
        setPreviews(conversations.previews); setPictures(conversations.pictures);
        setListsReady(true); settle('lists');
      }).catch(cause => { if (!signal.aborted) settle('lists', failure(cause, 'Your conversations couldn’t be loaded.')); });
    return () => { left.abort(); ++listEpoch.current; };
  }, [client, listQuery, archived, listAttempt, settle]);
  useEffect(() => {
    const owned = ++scope.current;
    setPending(Boolean(id)); setConversation(null); setMessages([]); setOlder(null);
    setDraftState(null); workingDraft.current = null; savedDraft.current = null; draftCommand.current = null;
    rejectedDraft.current = false;
    setGeneration(null); setAnalysis(null); setVisible([]); setError(null); setRetry(null); setNeedsProvider(false);
    settle('conversation'); settle('people'); settle('history');
    if (!id) { setBusy(false); return; }
    setBusy(false);
    searched.current = { id, query: '', attempt: historyAttempt };
    Promise.all([client.conversation(id), client.conversationMessages(id, focusSequence === undefined ? null : focusSequence + 1), client.conversationDraft(id)])
      .then(([chat, page, restored]) => {
        if (scope.current !== owned) return;
        setConversation(chat); setMessages([...page.items].reverse()); setOlder(page.next);
        workingDraft.current = restored; savedDraft.current = restored; setDraftState(restored);
      }).catch(cause => { if (scope.current === owned) settle('conversation', failure(cause, 'This conversation couldn’t be opened.')); })
      .finally(() => { if (scope.current === owned) setPending(false); });
    return () => { if (scope.current === owned) scope.current++; };
  }, [client, id, focusSequence, openAttempt, settle]);
  const participantIdentity = JSON.stringify(conversation?.participants ?? []);
  useEffect(() => {
    const owned = ++participantEpoch.current;
    setParticipants([]);
    if (conversation) Promise.all(conversation.participants.map(personId => client.conversationContact(personId)))
      .then(value => { if (participantEpoch.current === owned) { setParticipants(value); settle('people'); } })
      .catch(cause => { if (participantEpoch.current === owned) settle('people', failure(cause, 'People in this conversation couldn’t be loaded.')); });
    return () => { if (participantEpoch.current === owned) participantEpoch.current++; };
  }, [client, id, participantIdentity, peopleAttempt, settle]);
  useEffect(() => {
    if (!id || !conversation) return;
    if (searched.current.id === id && searched.current.query === historyQuery && searched.current.attempt === historyAttempt) return;
    searched.current = { id, query: historyQuery, attempt: historyAttempt };
    const owned = scope.current;
    let active = true;
    client.conversationMessages(id, null, historyQuery).then(page => {
      if (active && scope.current === owned) { setMessages([...page.items].reverse()); setOlder(page.next); settle('history'); }
    }).catch(cause => { if (active && scope.current === owned) settle('history', failure(cause, historyQuery
      ? 'Messages matching this search couldn’t be loaded.' : 'These messages couldn’t be loaded.')); });
    return () => { active = false; };
    // Conversation loading has its own first page; searching explicitly replaces it.
  }, [client, id, historyQuery, historyAttempt, Boolean(conversation), settle]);

  useEffect(() => {
    if (generation?.status === 'complete') setAnswered(true);
    else if (generation?.status === 'failed') setAnswered(false);
  }, [generation?.id, generation?.status]);
  const activeGenerationId = generation && ['pending', 'streaming'].includes(generation.status) ? generation.id
    : messages.find(message => ['pending', 'partial'].includes(message.status))?.generationId;
  useEffect(() => {
    if (!activeGenerationId || !id) return;
    const generationId = activeGenerationId;
    const owned = scope.current;
    let active = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Native owns streaming. Only an active generation schedules bounded status
    // reads; hidden/unmounted conversations release this subscription.
    async function refresh() {
      try {
        const [value, page, chat] = await Promise.all([
          client.conversationGeneration(generationId), client.conversationMessages(id, null, historyQuery), client.conversation(id),
        ]);
        if (!active || scope.current !== owned) return;
        setGeneration(value); setConversation(chat);
        if (!['pending', 'streaming'].includes(value.status)) setListAttempt(attempt => attempt + 1);
        setMessages(previous => mergeMessagePage(previous, followingTail.current
          ? page.items : page.items.filter(item => previous.some(message => message.id === item.id))));
        if (['pending', 'streaming'].includes(value.status)) timer = setTimeout(() => void refresh(), 600);
      } catch (cause) {
        if (active && scope.current === owned) {
          setOrigin('composer'); setError(failure(cause, 'The reply’s progress couldn’t be read.'));
          setRetry({ origin: 'composer', run: async () => { setGenerationAttempt(value => value + 1); } });
        }
      }
    }
    void refresh();
    return () => { active = false; if (timer) clearTimeout(timer); };
  }, [client, id, activeGenerationId, historyQuery, generationAttempt]);

  const visibleMessages = visibleMessageBatch(messages, visible);
  const visibleIdentity = JSON.stringify(visibleMessages.map(message => [message.id, message.revision]));
  useEffect(() => {
    let active = true;
    const owned = scope.current;
    setAnalysisError(null);
    if (visibleMessages.length) client.analyzeVisibleMessages(id, visibleMessages.map(message => ({ id: message.id, revision: message.revision })))
      .then(batch => {
        if (!active || scope.current !== owned) return;
        if (batch.packageId !== conversation?.packageId || batch.messages.some(analyzed =>
          !visibleMessages.some(message => message.id === analyzed.messageId && message.revision === analyzed.messageRevision
            && message.contentRevision === analyzed.contentRevision && message.text === analyzed.text)))
          throw new Error('Native analysis does not match the visible messages.');
        setAnalysis(batch);
      }).catch(cause => { if (active && scope.current === owned) setAnalysisError(failure(cause, 'Words in these messages couldn’t be analyzed.')); });
    return () => { active = false; };
  }, [client, id, visibleIdentity, analysisAttempt, conversation?.packageId]);

  function changeDraft(text: string, replyTo: MessageReference | null = workingDraft.current?.replyTo ?? null) {
    if (!workingDraft.current) return;
    if (rejectedDraft.current) {
      rejectedDraft.current = false;
      setRetry(null); setError(null);
    }
    const next = { ...workingDraft.current, text, replyTo };
    workingDraft.current = next; setDraftState(next);
  }
  async function persistDraft() {
    if (savingDraft.current) return savingDraft.current;
    const owned = scope.current;
    const save = async () => {
      while (scope.current === owned && workingDraft.current && savedDraft.current) {
        const desired = workingDraft.current;
        const saved = savedDraft.current;
        if (!draftCommand.current && desired.text === saved.text && JSON.stringify(desired.replyTo) === JSON.stringify(saved.replyTo)) return;
        const command = draftCommand.current ?? client.prepareConversationDraft({ ...desired, revision: saved.revision });
        draftCommand.current = command;
        let result: ConversationDraft;
        try {
          result = await client.saveConversationDraft(command);
        } catch (cause) {
          // An explicit validation rejection admitted no write. Keep the exact
          // command for uncertain receipts, but let corrected input replace this one.
          if (scope.current === owned && cause instanceof RuntimeError && cause.code === 'invalid_conversation') {
            draftCommand.current = null;
            rejectedDraft.current = true;
          }
          throw cause;
        }
        if (scope.current !== owned) return;
        draftCommand.current = null; savedDraft.current = result;
        workingDraft.current = { ...workingDraft.current, revision: result.revision };
        setDraftState(workingDraft.current);
      }
    };
    savingDraft.current = save().finally(() => { savingDraft.current = null; });
    return savingDraft.current;
  }
  const saveOnBackground = useRef(persistDraft);
  saveOnBackground.current = () => runningAction.current === scope.current || retry?.origin === 'composer'
    ? Promise.resolve() : persistDraft();
  useEffect(() => {
    const stop = AppState.addEventListener('change', state => {
      if (state !== 'active') void saveOnBackground.current().catch(cause => {
        setOrigin('composer'); setError(failure(cause, 'Your draft wasn’t saved.'));
      });
    });
    return () => { stop.remove(); };
  }, []);
  async function act(action: Action) {
    const owned = scope.current;
    if (runningAction.current === owned) return;
    runningAction.current = owned; setBusy(true); setError(null); setOrigin(action.origin); setRetry(null); setNeedsProvider(false);
    try { await action.run(); }
    catch (cause) {
      if (scope.current !== owned) return;
      if (cause instanceof RuntimeError && cause.code === 'provider_unavailable') {
        setError(failure(cause, 'No AI provider is set up.')); setNeedsProvider(true);
      } else if (action.refused && cause instanceof RuntimeError && cause.code === 'invalid_conversation') {
        setError(failure(cause, action.refused));
      } else { setError(failure(cause, 'This action didn’t finish.')); setRetry(action); }
    } finally {
      if (runningAction.current === owned) runningAction.current = null;
      if (scope.current === owned) setBusy(false);
    }
  }
  async function refreshCurrent() {
    if (currentId.current !== id) return;
    const owned = scope.current;
    const [chat, page] = await Promise.all([client.conversation(id), client.conversationMessages(id, null, historyQuery)]);
    if (scope.current !== owned || currentId.current !== id) return;
    setConversation(chat); setMessages(previous => mergeMessagePage(previous, page.items));
    setListAttempt(value => value + 1);
    setAnalysisAttempt(value => value + 1);
  }
  function select(next: string) {
    const action = { origin: 'composer', run: async () => {
      const owned = scope.current;
      await persistDraft();
      if (scope.current !== owned) return;
      if (next === id) { await refreshCurrent(); return; }
      setId(next); setHistoryQuery('');
    } };
    if (runningAction.current === scope.current) return action.run();
    return act(action);
  }
  function send(participant: string | (() => Promise<string | null>)) {
    if (!conversation || !draft?.text.trim()) return;
    const owned = scope.current;
    const owner = conversation;
    const submittedText = draft.text, submittedReply = draft.replyTo;
    let prepared: ConversationTurn | null = null;
    let draftPersisted = false;
    let clear: ReturnType<RuntimeClient['prepareConversationDraft']> | null = null;
    const submitted = (value: ConversationDraft) => value.text === submittedText
      && JSON.stringify(value.replyTo) === JSON.stringify(submittedReply);
    void act({ origin: 'composer', run: async () => {
      if (!draftPersisted) { await persistDraft(); draftPersisted = true; }
      if (!prepared) {
        // The scene director picks who answers; the chosen turn identity is then fixed for retries.
        const speaker = typeof participant === 'string' ? participant : await participant();
        if (!speaker) throw new Error('Nobody in this conversation is present to answer.');
        prepared = client.prepareConversationTurn(owner, speaker, submittedText, submittedReply);
      }
      const turn = prepared;
      const value = await client.sendConversationTurn(turn);
      if (scope.current !== owned) return;
      setGeneration(value);
      // Clear only the exact submitted draft, using a stable idempotent command.
      if (!clear) {
        const saved = await client.conversationDraft(id);
        if (scope.current !== owned) return;
        if (!submitted(saved)) {
          const working = workingDraft.current;
          if (!working || working.text !== saved.text || JSON.stringify(working.replyTo) !== JSON.stringify(saved.replyTo))
            throw new Error('The saved draft changed during send. Review it before clearing.');
          // An uncertain admission may have been followed by new local input.
          // Its acknowledged draft is not part of the submitted turn.
          savedDraft.current = saved; workingDraft.current = saved; setDraftState(saved);
          await refreshCurrent();
          return;
        }
        clear = client.prepareConversationDraft({ ...saved, text: '', replyTo: null });
      }
      const restored = await client.saveConversationDraft(clear);
      if (scope.current !== owned) return;
      const working = workingDraft.current;
      savedDraft.current = restored;
      workingDraft.current = working && !submitted(working) ? { ...working, revision: restored.revision } : restored;
      setDraftState(workingDraft.current);
      // Reconcile later edits only after the exact clear receipt is recovered.
      // Retrying a lost clear must not first write against its old revision.
      await persistDraft();
      await refreshCurrent();
    } });
  }
  /** A spoken call turn: the transcript is the message; the typed draft is untouched. */
  async function say(participantId: string, text: string) {
    if (!conversation) throw new Error('No conversation is open.');
    const owned = scope.current;
    // A call outlives renders: admit against the current revision, not the one this closure saw.
    const current = await client.conversation(conversation.id);
    const value = await client.sendConversationTurn(client.prepareConversationTurn(current, participantId, text));
    if (scope.current === owned) { setGeneration(value); await refreshCurrent(); }
    return value;
  }
  const setVisibleMessages = useCallback((ids: string[]) => {
    setVisible(previous => JSON.stringify(previous) === JSON.stringify(ids) ? previous : ids);
  }, []);
  return {
    contacts, participants, chats, previews, pictures, answered, contactNext, chatNext, languages, startLanguage, lost, conversation, messages, older, draft, generation,
    analysis, analysisError, pending, busy, error, origin, retry, needsProvider, id, listQuery, setListQuery, listsReady, archived, setArchived,
    historyQuery, setHistoryQuery, select, send, say, changeDraft, persistDraft, act, refreshCurrent, setVisibleMessages,
    retryAnalysis: () => setAnalysisAttempt(value => value + 1),
    follow: setGeneration,
    providerChanged: () => { setAnswered(null); if (needsProvider) { setNeedsProvider(false); setError(null); } },
    refreshLists: () => setListAttempt(value => value + 1),
    /** Loads one part again; its failure stays in view until that has worked. */
    reload(part: Loaded) {
      const again = { languages: setLanguageAttempt, lists: setListAttempt, conversation: setOpenAttempt, people: setPeopleAttempt, history: setHistoryAttempt }[part];
      again(value => value + 1);
    },
    async contactChanged(contact: Contact) {
      if (!conversation?.participants.includes(contact.id)) {
        setListAttempt(value => value + 1);
        return;
      }
      const owned = scope.current;
      const participantLoad = ++participantEpoch.current;
      const people = await Promise.all(conversation.participants.map(personId => client.conversationContact(personId)));
      const changed = new Map<string, ConversationMessage>();
      const first = messages[0]?.sequence;
      const last = messages.at(-1)?.sequence;
      let before: number | null = last === undefined ? null : last + 1;
      // Refresh only the retained bounded window, not the latest page: a
      // contact edit must not discard the older history the learner is reading.
      while (before !== null && first !== undefined && before > first) {
        const page = await client.conversationMessages(id, before, historyQuery);
        if (scope.current !== owned || participantEpoch.current !== participantLoad) return;
        for (const message of page.items) changed.set(message.id, message);
        before = page.next;
      }
      const currentGeneration = generation ? await client.conversationGeneration(generation.id) : null;
      if (scope.current !== owned || participantEpoch.current !== participantLoad) return;
      setParticipants(people); settle('people');
      setMessages(previous => previous.map(message => {
        const current = changed.get(message.id);
        return current && current.revision >= message.revision ? current : message;
      }));
      setGeneration(currentGeneration);
      setAnalysis(null);
      setAnalysisAttempt(value => value + 1);
      setListAttempt(value => value + 1);
    },
    setFollowing: (value: boolean) => { followingTail.current = value; },
    leaveDiscarded(conversationId: string) {
      if (conversationId !== currentId.current) return;
      workingDraft.current = null; savedDraft.current = null; draftCommand.current = null;
      setId(''); setHistoryQuery('');
    },
    latest: () => { followingTail.current = true; setHistoryQuery(''); setHistoryAttempt(value => value + 1); },
    saveDraftOnBlur() {
      // The owning action must recover its save/send/clear receipt first.
      // A blur write here could race it using the pre-clear draft revision.
      if (runningAction.current === scope.current || retry?.origin === 'composer') return;
      const owned = scope.current;
      void persistDraft().catch(cause => {
        if (scope.current !== owned) return;
        setOrigin('composer'); setError(failure(cause, 'Your draft wasn’t saved.'));
        setRetry({ origin: 'composer', run: persistDraft });
      });
    },
    async olderPage(beforePublish?: () => Promise<void>) {
      if (older === null) return;
      const owned = scope.current;
      const page = await client.conversationMessages(id, older, historyQuery);
      if (scope.current === owned) {
        await beforePublish?.();
        if (scope.current !== owned) return;
        setMessages(previous => mergeMessagePage(previous, page.items, true)); setOlder(page.next);
      }
    },
    async moreLists(people: boolean) {
      const query = listQuery;
      const owned = listEpoch.current;
      if (people && contactNext) {
        const page = await client.conversationContacts(query, archived, contactNext);
        if (owned === listEpoch.current) { setContacts(page.items); setContactNext(page.next); }
      } else if (!people && chatNext) {
        const page = await client.conversations(query, chatNext);
        if (owned === listEpoch.current) { setChats(page.items); setPreviews(page.previews); setPictures(page.pictures); setChatNext(page.next); }
      }
    },
  };
}
