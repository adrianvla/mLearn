import { useCallback, useEffect, useRef, useState } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useNavigation, useRouter } from 'expo-router';
import { usePreventRemove } from 'expo-router/react-navigation';
import { StyleSheet } from 'react-native-unistyles';
import type { AuthoredMediaId, MaterialPracticePreview, ScaffoldKind, ReviewCommand, ReviewCommit, ReviewDelivery, ReviewEncounter, ReviewEncounterId, MixUpAnswer, QuestionLimit, ReviewGrade, SessionMode, ReviewSession, SourceAnchor, TaskResponse, Way } from '@mlearn/contracts';
import { failedAs, failureOf, RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase } from '@mlearn/texts';
import { AppShell, Panel, Row, Stack } from '@mlearn/ui/layout';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { useRuntime, type SpeechHost } from '../../bootstrap/RuntimeProvider';
import { PronunciationPlayback, spokenOf } from '../inspector';
import { ReviewAudio } from '../review-media';
import { ActivityCapsule, useActivityHeader } from '../navigation';
import { MissingSource, isSourceMissing } from '../source-entry';
import { CapsuleDivider, ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { Menu } from '@mlearn/ui/menu';
import { AfterCheck, RatingMatrix } from './RatingMatrix';
import { cardHeightShare, keyCapWidth, keptLabels, tabletWidth } from './rating';
import { useReviewKeys } from './useReviewKeys';
import { WordSyncSetup } from './WordSyncSetup';
import { OwnQuestionsSetup } from './OwnQuestionsSetup';
import { AssessmentStatus } from './AssessmentStatus';
import { MixUp } from './MixUp';
import { SessionEnd } from './SessionEnd';
import { useAnswerTime } from './useAnswerTime';

type MutationAction = Parameters<RuntimeClient['prepareReviewMutation']>[1];
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { WritingScope, useDrawnWriting } from '@mlearn/ui/writing';
import { LanguageScope, WritingNotice, useLanguageLook } from '../linguistic';
import { failure, type Failure } from '../failure';
import { verdict } from '../results';
import { divider, surface } from '@mlearn/ui/surface';

/** What a learner-chosen session draws from. Progress is counted once, by the session's own items. */
function practiceScope(mode: SessionMode): Phrase | null {
  switch (mode.kind) {
    case 'practice': return text('review.scope.materials');
    case 'material_practice': return text('review.scope.ownMaterial');
    case 'item_practice': return text('review.scope.words');
    case 'collection_practice': return text('review.scope.knowledge');
    case 'word_sync': return text('review.scope.untracked');
    case 'assessment': return text('review.scope.assessment');
    case 'continuous':
    case 'finite': return null;
  }
}

const sessionStateLabel: Record<ReviewSession['state'], Phrase> = {
  active: text('review.state.active'), paused: text('review.state.paused'), complete: text('review.state.finished'),
  stopped: text('review.state.stopped'), unavailable: text('state.unavailable'),
};

function savedScope(value: ReviewSession): Phrase {
  const { mode } = value;
  if (mode.kind === 'finite') return text('review.sized', { count: mode.limit });
  return practiceScope(mode) ?? text('place.review');
}

const sourceKindLabel = {
  message: text('review.from.conversation'), image: text('review.from.image'), document: text('review.from.reading'), video: text('review.from.video'),
};

/** Characters past which an answer, such as a dictionary definition, reads at the focused size rather than the example size. */
const longAnswer = 48;

/** What helped with an answer, in the learner's words. */
function scaffoldLabel(kind: ScaffoldKind): Phrase | null {
  if (typeof kind !== 'string') return 'package' in kind ? null : kind satisfies never;
  switch (kind) {
    case 'inspector': return text('review.help.lookedUp');
    case 'source': return text('review.help.source');
    case 'solution_before': return text('review.help.answerSeen');
    case 'shown_again': return text('review.help.heardAgain');
    case 'cue': case 'solution': case 'sound_above': case 'meaning_beside': case 'source_sound': case 'card_front': return null;
  }
}
// Practice the learner chose is admitted as source-assisted: they picked it with its answer in view, before any source opens.
function scaffoldReason(kind: ScaffoldKind, mode: SessionMode): Phrase | null {
  if (kind !== 'source') return scaffoldLabel(kind);
  switch (mode.kind) {
    case 'collection_practice': return text('review.help.chosen');
    case 'material_practice': return text('review.help.ownMaterial');
    case 'continuous': case 'finite': case 'practice': case 'item_practice': case 'word_sync': case 'assessment':
      return scaffoldLabel(kind);
  }
}

function assistance(scaffolds: readonly ScaffoldKind[], mode: SessionMode): Phrase {
  // Asked once more after a miss. That is how it is meant to be, so it does not read like help that somebody took.
  const given = [...new Set(scaffolds)];
  if (given.every(kind => kind === 'solution_before' || !scaffoldReason(kind, mode)) && given.includes('solution_before')) return text('review.answerJustSeen');
  const reasons = given.flatMap(kind => scaffoldReason(kind, mode) ?? []);
  return reasons.length ? text('review.assistedBecause', { reasons }) : text('review.assisted');
}

/** Sessions without a fixed end go on until the learner ends them or nothing is left. */
const endsAnytime = (mode: SessionMode) => mode.kind === 'continuous' || mode.kind === 'finite' || mode.kind === 'collection_practice';

export function ReviewScreen() {
  const host = useRuntime();
  const touch = useFormFactor() !== 'desktop';
  const place = useActivityHeader({ active: 'review' });
  return host.available ? <ReviewWorkspace client={host.client} media={host.authoredMedia} speech={host.speech} />
    : <AppShell capsule={touch ? <ActivityCapsule active="review" /> : undefined} header={{ title: text('place.review'), ...place }}>
      <Text accessibilityRole="alert">{host.reason}</Text></AppShell>;
}

function ReviewWorkspace({ client, media, speech }: {
  readonly client: RuntimeClient;
  readonly media: { readonly uri: (id: AuthoredMediaId) => Promise<string> };
  readonly speech: SpeechHost | undefined;
}) {
  const router = useRouter();
  const viewport = useWindowDimensions();
  const tablet = viewport.width >= tabletWidth;
  const touch = useFormFactor() !== 'desktop';
  const params = useLocalSearchParams<{ sessionId?: string; activity?: string; packageId?: string; materialId?: string; origin?: string }>();
  const navigation = useNavigation();
  const [sessions, setSessions] = useState<ReviewSession[]>([]);
  const [session, setSession] = useState<ReviewSession | null>(null);
  const current = useRef<ReviewSession | null>(null);
  const [pending, setPending] = useState(false);
  const [gettingReady, setGettingReady] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [readError, setReadError] = useState<Failure | null>(null);
  const [failed, setFailed] = useState<ReviewCommand | null>(null);
  const [limit, setLimit] = useState('20');
  const [sessionOptions, setSessionOptions] = useState(false);
  const [focused, setFocused] = useState(false);
  const scope = useRef<object | null>(null);
  const flight = useRef<Promise<ReviewSession | null> | null>(null);
  const endingScope = useRef(false);
  const failedCommand = useRef<ReviewCommand | null>(null);
  const readOwner = useRef<object | null>(null);
  const [returning, setReturning] = useState(false);
  const returnLock = useRef(false);
  const [returnError, setReturnError] = useState<Failure | null>(null);
  const [missingSource, setMissingSource] = useState<{ readonly encounterId: ReviewEncounterId; readonly anchor: SourceAnchor } | null>(null);
  const audio = useRef<{ readonly cancel: () => Promise<void> } | null>(null);
  const validation = useRef<AbortController | null>(null);
  const [validating, setValidating] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [taskDetails, setTaskDetails] = useState(false);
  const [draft, setDraft] = useState<{ readonly encounterId: ReviewEncounterId; readonly response: TaskResponse } | null>(null);

  function publish(value: ReviewSession) {
    current.current = value;
    setSession(value);
    setSessions(previous => [value, ...previous.filter(item => item.id !== value.id)].slice(0, 32));
  }
  const refresh = useCallback(async () => {
    const active = scope.current;
    if (!active) return;
    const read = {}; readOwner.current = read;
    setLoading(true); setReadError(null);
    try {
      const values = await client.reviewSessions();
      const requested = typeof params.sessionId === 'string' ? params.sessionId : null;
      const restored = requested ? await client.reviewSession(requested) : null;
      if (scope.current !== active || readOwner.current !== read) return;
      setSessions(values);
      if (restored && (current.current?.id !== restored.id || current.current.revision <= restored.revision)) {
        current.current = restored; setSession(restored);
      }
    } catch (cause) {
      if (scope.current === active && readOwner.current === read) setReadError(failure(cause, text('review.sessions.lost')));
    } finally {
      if (scope.current === active && readOwner.current === read) setLoading(false);
    }
  }, [client, params.sessionId]);
  const latestRefresh = useRef(refresh);
  latestRefresh.current = refresh;
  useFocusEffect(useCallback(() => {
    const active = {}; scope.current = active; setFocused(true);
    setPending(flight.current !== null); setFailed(failedCommand.current);
    void refresh();
    return () => {
      if (scope.current === active) { scope.current = null; readOwner.current = null; }
      validation.current?.abort();
      setFocused(false);
    };
  }, [refresh]));

  /** One prepared durable operation is retained through uncertain writes. */
  function execute(command: ReviewCommand): Promise<ReviewSession | null> {
    if (endingScope.current && command.kind !== 'stop') return Promise.resolve(null);
    if (flight.current) return flight.current;
    const active = scope.current;
    const controller = command.kind === 'capture_response' ? new AbortController() : null;
    validation.current = controller;
    setValidating(controller !== null); setStopping(false);
    setPending(true); setError(null);
    // What to ask is still being worked out for a moment after the app opened. The same command is sent again then.
    const send = async (): Promise<ReviewCommit | null> => {
      for (;;) {
        try { return await client.review(command, controller?.signal); } catch (cause) {
          if (!(failedAs(cause, 'not_ready'))) throw cause;
          if (scope.current !== active) return null;
          setGettingReady(true);
          await client.learnerReady();
        }
      }
    };
    const result = send().then(commit => {
      if (!commit) return null;
      if (commit.session.mode.kind === 'practice' && ['submit', 'correct'].includes(command.kind)) {
        void client.deliverManaged().catch(() => undefined);
      }
      failedCommand.current = null;
      if (scope.current === active && active) {
        publish(commit.session);
        setFailed(null);
      }
      return commit.session;
    }).catch(async (cause: unknown) => {
      let rejection = cause;
      if (controller?.signal.aborted && failedAs(cause, 'cancelled')
        && command.kind === 'capture_response') {
        // Only confirmed native termination permits retiring this intent.
        // A commit can win the Stop race, so reload the authoritative capture.
        try {
          const restored = await client.reviewSession(command.mutation.sessionId);
          failedCommand.current = null;
          if (scope.current === active && active) { publish(restored); setFailed(null); }
          return restored;
        } catch (refreshFailure) { rejection = refreshFailure; }
      }
      const why = failureOf(rejection);
      const rejectedAuthored = why?.kind === 'changed' && why.what === 'preview'
        && command.kind === 'start' && command.start.mode.kind === 'material_practice';
      failedCommand.current = rejectedAuthored ? null : command;
      if (scope.current === active && active) {
        setFailed(rejectedAuthored ? null : command); setError(failure(rejection, rejectedAuthored ? text('ownQuestions.changed')
          : command.kind === 'start' ? text('review.notStarted') : command.kind === 'next' ? text('review.nextLost') : text('review.notSaved')));
      }
      return null;
    }).finally(() => {
      flight.current = null;
      setGettingReady(false);
      if (validation.current === controller) validation.current = null;
      setValidating(false); setStopping(false);
      // Updating the saved-session route can renew focus during this write.
      // Pending belongs to the shared flight, not its previous focus scope.
      if (scope.current) setPending(false);
      if (scope.current && scope.current !== active) void latestRefresh.current();
    });
    flight.current = result;
    return result;
  }
  function mutate(action: MutationAction) {
    const value = current.current;
    if (!value || flight.current || failedCommand.current) return Promise.resolve(null);
    return execute(client.prepareReviewMutation(value, action));
  }
  async function endPractice() {
    const value = current.current;
    if (!value || !endsAnytime(value.mode) || flight.current || endingScope.current) return;
    const failed = failedCommand.current;
    if (failed === null) { await mutate({ kind: 'stop' }); return; }
    if (failed.kind !== 'next' || !scope.current) return;
    const active = scope.current;
    endingScope.current = true;
    setPending(true);
    try {
      // Next may already own a new encounter. End at the durable revision,
      // without abandoning an uncertain capture, grade or correction.
      const restored = await client.reviewSession(value.id);
      if (scope.current !== active) return;
      failedCommand.current = null;
      setFailed(null); setError(null);
      if (restored.state === 'complete' || restored.state === 'stopped') publish(restored);
      else
        await execute(client.prepareReviewMutation(restored, { kind: 'stop' }));
    } catch (cause) {
      if (scope.current === active) setError(failure(cause, text('review.notEnded')));
    } finally {
      endingScope.current = false;
      if (scope.current === active) setPending(false);
    }
  }
  const delivery = useCallback(async (encounterId: ReviewEncounterId, value: ReviewDelivery) => {
    // Playback owns at most one awaited transition. Prepare only after the
    // preceding command commits, so it cannot reuse a stale session revision.
    if (flight.current) await flight.current;
    const latest = current.current;
    if (!scope.current || latest?.encounter?.id !== encounterId)
      throw new RuntimeError('cancelled');
    // Pause atomically persists interruption before unmounting the player.
    // Its cleanup acknowledges that state instead of issuing a paused mutation.
    if (latest.state === 'paused' && value === 'interrupted' && latest.encounter.conditions.delivery === 'interrupted')
      return;
    if (latest.state !== 'active')
      throw new RuntimeError('cancelled');
    if (failedCommand.current)
      throw new RuntimeError('busy');
    const saved = await execute(client.prepareReviewMutation(latest, { kind: 'delivery', encounterId, delivery: value }));
    if (!saved) throw new RuntimeError('declined');
  }, [client]);

  async function depart(complete: () => void) {
    if (flight.current || failedCommand.current || returnLock.current) return;
    const active = scope.current;
    if (!active) return;
    const value = current.current;
    const encounterId = value?.encounter?.id;
    returnLock.current = true; setReturning(true);
    try {
      // Keep the existing command/retry owner live until this attempt drains.
      await audio.current?.cancel();
      if (scope.current !== active || failedCommand.current) return;
      const latest = current.current;
      if (latest?.id !== value?.id || latest?.encounter?.id !== encounterId) return;
      // A retried uncertain Started write can outlive its stopped audio owner.
      // Settle its acknowledged condition through the same delivery callback.
      if (latest?.state === 'active' && latest.encounter
        && (latest.encounter.conditions.delivery === 'pending' || latest.encounter.conditions.delivery === 'started')) {
        await delivery(latest.encounter.id, 'interrupted');
      }
      if (scope.current === active && !failedCommand.current
        && current.current?.id === value?.id && current.current?.encounter?.id === encounterId) complete();
    } catch (cause) {
      if (scope.current === active && !failedCommand.current) setError(failure(cause, text('review.notLeft')));
    } finally {
      returnLock.current = false;
      if (scope.current) setReturning(false);
    }
  }
  // Keep the write/retry owner alive for Back and gestures as well as Home.
  // Replay the original removal only after its audio interruption is durable.
  usePreventRemove(focused && (pending && !gettingReady || failed !== null || returning
    || session?.state === 'active' && session.encounter?.requiredMedia != null
      && (session.encounter.conditions.delivery === 'pending' || session.encounter.conditions.delivery === 'started')),
  ({ data }) => { void depart(() => navigation.dispatch(data.action)); });

  async function open(id: string, continuing: boolean) {
    if (flight.current || failedCommand.current || loading || returnLock.current) return;
    const active = scope.current;
    const read = {}; readOwner.current = read;
    setLoading(true); setReadError(null);
    try {
      const value = await client.reviewSession(id);
      if (!active || scope.current !== active || readOwner.current !== read) return;
      if (continuing && value.state === 'paused') {
        const resumed = await execute(client.prepareReviewMutation(value, { kind: 'resume' }));
        if (!resumed || scope.current !== active) return;
      } else publish(value);
      router.setParams({ sessionId: value.id });
    } catch (cause) {
      if (scope.current === active && readOwner.current === read) setReadError(failure(cause, text('review.sessions.lost')));
    } finally {
      if (scope.current === active && readOwner.current === read) setLoading(false);
    }
  }
  async function start(finite: boolean) {
    if (flight.current || failedCommand.current || loading || returnLock.current) return;
    // Opened from a language, it asks about that one.
    const language = typeof params.packageId === 'string' && params.packageId ? { packageId: params.packageId } : {};
    const value = await execute(client.prepareReviewStart(finite ? { kind: 'finite', limit: Number(limit), ...language } : { kind: 'continuous', ...language }));
    if (value && scope.current) router.setParams({ sessionId: value.id });
  }
  async function startAuthored(preview: MaterialPracticePreview): Promise<boolean> {
    const active = scope.current;
    if (!active || flight.current || failedCommand.current || loading || returnLock.current) return false;
    const value = await execute(client.prepareReviewStart({
      kind: 'material_practice', materialId: preview.materialId, materialRevision: preview.materialRevision,
      packageRevision: preview.packageRevision, fingerprint: preview.fingerprint,
    }));
    if (value && scope.current === active) {
      router.setParams({ sessionId: value.id });
      return true;
    }
    return false;
  }
  async function startWordSync(mode: Extract<SessionMode, { kind: 'word_sync' }>) {
    const active = scope.current;
    if (!active || flight.current || failedCommand.current || loading || returnLock.current) return;
    const value = await execute(client.prepareReviewStart(mode));
    if (value && scope.current === active) router.setParams({ sessionId: value.id });
  }
  async function returnSource() {
    const value = current.current;
    const encounter = value?.encounter;
    if (!value || !encounter?.source || flight.current || failedCommand.current || returnLock.current) return;
    returnLock.current = true; setReturning(true); setReturnError(null); setMissingSource(null);
    const active = scope.current;
    try {
      // Persist changed retrieval conditions before opening any source content.
      const marked = await mutate({ kind: 'scaffold', encounterId: encounter.id, scaffold: 'source' });
      if (!marked || scope.current !== active) return;
      const result = await client.returnReviewSource(value.id, encounter.id);
      if (active && scope.current === active) {
        if (result.type === 'conversation_material_source') {
          router.push({ pathname: '../messenger', params: {
            id: result.conversation.id, messageId: result.message.id,
            messageSequence: String(result.message.sequence),
            reviewSessionId: value.id, reviewEncounterId: encounter.id,
          } });
        } else {
          router.push({ pathname: result.type === 'material_source' ? '/watch' : '../reader',
            params: { id: result.window.source.id, reviewSessionId: value.id, reviewEncounterId: encounter.id } });
        }
      }
    } catch (cause) {
      if (scope.current !== active) return;
      if (isSourceMissing(cause)) setMissingSource({ encounterId: encounter.id, anchor: encounter.source });
      else setReturnError(failure(cause, text('review.sourceLost')));
    } finally {
      returnLock.current = false;
      if (scope.current === active) setReturning(false);
    }
  }
  const encounter = session?.encounter;
  // After Reveal the item's target-language form can be heard through the shared speech
  // provider the Inspector uses, as far as the package says that a voice can say it.
  // It is looked up when the item opens, and the answer shows only once it has settled, so the
  // revealed panel appears whole and the rating below it never moves under a press.
  const [spoken, setSpoken] = useState<{ readonly id: string; readonly attempt: number; readonly text: string | null } | null>(null);
  const [spokenAttempt, setSpokenAttempt] = useState(0);
  const encounterId = encounter?.id ?? null;
  // Without a playback host there is no pronunciation to offer, so nothing is prepared or shown.
  useEffect(() => {
    if (!encounter || !speech) return;
    let live = true;
    const form = 'materialId' in encounter
      ? client.material(encounter.materialId).then(async item =>
        item ? spokenOf(item.content, await client.describeLanguage(encounter.packageId)) : '')
      : client.lookUp({ packageId: encounter.packageId, expectedRevision: null, item: encounter.itemId, seen: [] })
        .then(word => word.sounds.spoken ?? '');
    // An item without a spoken form offers no pronunciation; a failed lookup says so with Retry.
    form.then(text => { if (live) setSpoken({ id: encounter.id, attempt: spokenAttempt, text: text.trim() }); },
      () => { if (live) setSpoken({ id: encounter.id, attempt: spokenAttempt, text: null }); });
    return () => { live = false; };
  }, [client, encounterId, spokenAttempt, speech]);
  const spokenForm = spoken?.id === encounterId ? spoken : null;
  const cardSettled = !speech || spokenForm !== null;
  const audioPlaying = encounter?.conditions.delivery === 'pending' || encounter?.conditions.delivery === 'started';
  const blocked = pending || failed !== null || loading || returning;
  const actionable = focused && session?.state === 'active' && !!encounter && !blocked;
  const answered = encounter?.conditions.revealed === true && encounter.answer !== null;
  const answerTime = useAnswerTime(encounter ?? null, focused && session?.state === 'active');
  const canRate = actionable && answered && cardSettled && !audioPlaying;
  const responseSpec = encounter?.task?.responseSpec;
  const requiresCapture = responseSpec !== undefined && responseSpec.kind !== 'self_report';
  const response = encounter?.capture?.response ?? (draft?.encounterId === encounter?.id ? draft?.response : null);
  const canReveal = !requiresCapture || encounter?.capture != null;
  function captureResponse() {
    if (!actionable || !encounter || encounter.capture || !responseSpec) return;
    let input: TaskResponse;
    switch (responseSpec.kind) {
      case 'self_report': return;
      case 'typed_text': input = { kind: 'typed_text', text: response?.kind === 'typed_text' ? response.text : '' }; break;
      case 'choice_id':
        if (response?.kind !== 'choice_id') return;
        input = response; break;
    }
    try {
      void mutate({ kind: 'capture_response', encounterId: encounter.id, response: input });
    } catch (cause) { setError(failure(cause, text('review.notChecked'))); }
  }
  // What the history may say this question was shown in. A solution does not say its writing before it is shown.
  const { writing: cueWriting } = useDrawnWriting(encounter?.cueWriting);
  const { writing } = useDrawnWriting(useLanguageLook(encounter?.packageId).writing);
  const drawn = [...new Set([cueWriting, writing].flatMap(tag => tag ?? []))];
  function reveal() {
    if (actionable && canReveal && encounter && !encounter.conditions.revealed && !audioPlaying)
      void mutate({ kind: 'reveal', encounterId: encounter.id, ...(drawn.length ? { drawn } : {}) });
  }
  useReviewKeys(focused && !blocked, (key, _at, alt) => {
    if (alt) return false;
    if ((key === ' ' || key === 'Enter') && actionable && canReveal && !encounter?.conditions.revealed && !audioPlaying) {
      reveal(); return true;
    }
    if ((key.toLowerCase() === 'z' || key === 'Backspace') && session?.canUndo && !audioPlaying) {
      void mutate({ kind: 'undo' }); return true;
    }
    return false;
  });
  async function advance(value: ReviewSession | null) {
    if (scope.current && value?.state === 'active' && !value.encounter && !value.mixUp) await mutate({ kind: 'next' });
  }
  async function answerMixUp(answer: MixUpAnswer) {
    // Going on without an answer drops the question.
    if (answer.kind === 'skip') await mutate({ kind: 'next' });
    else await advance(await mutate({ kind: 'mix_up', answer }));
  }
  const starts = params.activity === 'start';
  useEffect(() => {
    if (!starts || !focused || loading) return;
    router.setParams({ activity: '' });
    void start(false);
  }, [starts, focused, loading]);
  async function submit(grades: ReviewGrade[]) {
    if (!canRate || !encounter) return;
    const ms = answerTime(encounter.id);
    await advance(await mutate({ kind: encounter.correction ? 'correct' : 'submit', response: {
      encounterId: encounter.id, grades, ...(encounter.capture ? { captureId: encounter.capture.id } : {}),
      ...(ms ? { ms } : {}), ...(drawn.length ? { drawn } : {}),
    } }));
  }
  const kept = encounter ? keptLabels(encounter.parts, encounter.kept ?? []) : [];
  const finiteValid = /^[1-9]\d{0,2}$/.test(limit) && Number(limit) <= 128;
  const selectedScope = session ? practiceScope(session.mode) : null;
  const wordSyncSetup = params.activity === 'word_sync';
  const authoringSetup = params.activity === 'authoring';
  const blockedBack = pending && !gettingReady || returning || failed !== null;
  const home = () => router.dismissTo('/');
  const wordSyncBack = params.origin === 'review'
    ? { label: text('review.back'), onPress: () => router.canGoBack() ? router.back() : router.setParams({ activity: '', sessionId: '', origin: '' }) }
    : { label: text('place.backHome'), onPress: home };
  const assessment = session?.mode.kind === 'assessment' ? session.mode : null;
  const purpose = assessment ? text('assessment.one') : session?.mode.kind === 'word_sync' || !session && wordSyncSetup
    ? text('activity.wordSync') : selectedScope || authoringSetup && !session ? text('practice.words') : text('place.review');
  const heading = authoringSetup && !session ? text('ownQuestions.title') : purpose;
  const requestedSession = typeof params.sessionId === 'string' && params.sessionId.length > 0;
  const packageId = typeof params.packageId === 'string' ? params.packageId : undefined;
  const continuation = sessions.find(value => value.state === 'active' || value.state === 'paused' || value.state === 'unavailable');
  // A session that ended with nothing done holds nothing to reopen.
  const listed = sessions.filter(value => value.completed > 0 || value.state !== 'complete' && value.state !== 'stopped');
  const recentSessions = !session && !requestedSession && listed.length ? <Stack>
    <Text variant="section" accessibilityRole="header">{continuation ? text('review.continueLearning') : text('review.sessions.recent')}</Text>
    {[...(continuation ? [continuation] : []), ...listed.filter(value => value.id !== continuation?.id)].map((value, index) => {
      const selected = practiceScope(value.mode);
      const savedPurpose = value.mode.kind === 'assessment' ? text('assessment.one')
        : value.mode.kind === 'word_sync' ? text('activity.wordSync') : selected ? text('practice.words') : text('place.review');
      const continuing = value.id === continuation?.id;
      const savedScopeLabel = savedScope(value);
      const source = value.encounter?.source ?? (value.mode.kind === 'practice' && value.mode.items.length === 1 ? value.mode.items[0]?.source : null);
      const sourceLabel = source ? sourceKindLabel[source.locator.kind] : null;
      const context = sourceLabel ? text('review.scopeFrom', { scope: savedScopeLabel, source: sourceLabel }) : savedScopeLabel;
      const detail = selected ? context : sourceLabel;
      const progress = value.total === null ? text('review.progress.done', { done: value.completed }) : text('review.progress.doneOf', { done: value.completed, all: value.total });
      const state = sessionStateLabel[value.state];
      const action = continuing ? text('review.continueNamed', { activity: savedPurpose }) : text('review.sessions.open');
      return <View key={value.id} style={styles.sessionRow}>
        <View style={styles.sessionCopy}>
          <Text variant="listTitle">{selected ? savedPurpose : savedScopeLabel}</Text>
          <Text variant="caption" muted>{text('review.sessions.standing', { state, progress })}</Text>
          {detail ? <Text variant="caption" muted>{detail}</Text> : null}
        </View>
        <Button label={action} accessibilityLabel={continuing ? text('review.sessions.continueThis', { action, about: context, state, progress })
            : text('review.sessions.openThis', { action, about: [savedPurpose, ...value.mode.kind === 'continuous' ? [] : [savedScopeLabel], ...sourceLabel ? [sourceLabel] : []], state, progress, number: index + 1 })}
          variant={continuing ? 'primary' : 'quiet'} disabled={blocked} onPress={() => void open(value.id, continuing)} />
      </View>;
    })}
  </Stack> : null;
  const back = wordSyncSetup ? wordSyncBack : params.origin === 'plan' ? { label: text('plan.back'),
    onPress: () => router.canGoBack() ? router.back() : router.dismissTo('/plan') } : { label: text('place.home'), onPress: home };
  const setupBack = wordSyncSetup ? { back: { ...wordSyncBack, disabled: blocked } } : authoringSetup ? { back: {
    label: text('review.back'), disabled: blocked, onPress: () => router.setParams({ activity: '', materialId: '' }),
  } } : {};
  const place = useActivityHeader({ active: 'review', ...(packageId ? { packageId } : {}), ...setupBack });
  const leaveSession = () => { current.current = null; setSession(null); router.setParams({ sessionId: '' }); };
  const practice = () => router.push({ pathname: '/knowledge', ...(packageId ? { params: { packageId } } : {}) });
  const undoReason = failed ? text('review.undo.retryFirst') : pending || loading || returning ? text('review.undo.saving')
    : !session?.canUndo ? encounter?.correction ? text('review.undo.first') : text('review.undo.nothing')
    : audioPlaying ? text('review.undo.playing') : null;
  const undoBlocked = undoReason !== null;
  const unfinished = session && session.state !== 'complete' && session.state !== 'stopped' ? session : null;
  const endActions = [
    ...(unfinished && endsAnytime(unfinished.mode) ? [{ id: 'end-practice', label: selectedScope ? text('practice.end') : text('review.end'),
      disabled: pending || loading || returning || failed !== null && failed.kind !== 'next' || !!audioPlaying,
      onPress: () => void endPractice() }] : []),
    ...(unfinished && assessment ? [{ id: 'end-assessment', label: text('assessment.end'), disabled: blocked || !!audioPlaying,
      onPress: () => void mutate({ kind: 'stop' }) }] : []),
  ];
  const nextItem = session && !encounter && !session.mixUp && (session.state === 'active' || session.state === 'unavailable')
    ? <Button label={session.state === 'unavailable' ? text('review.prepareNext') : text('action.next')} disabled={blocked}
      onPress={() => void mutate({ kind: 'next' })} /> : null;
  const sessionActions = [{ id: 'sessions', label: text('review.sessions.title'), disabled: blocked || !!audioPlaying, onPress: leaveSession }, ...endActions];
  // Session controls open the session, above the panel, so an open Adjust or a long answer never pushes them away.
  const sessionControls = session && !touch ? <View style={styles.sessionControls}>
    {session.state === 'active' ? <Button label={text('action.pause')} variant="quiet" size="compact" disabled={blocked} onPress={() => void mutate({ kind: 'pause' })} /> : null}
    {assessment || !unfinished && !session.canUndo ? null : <Button label={text('action.undo')} shortcut={viewport.width < keyCapWidth ? undefined : 'Z'} variant="quiet" size="compact" disabled={undoBlocked}
      {...(undoReason ? { accessibilityHint: undoReason } : {})} onPress={() => void mutate({ kind: 'undo' })} />}
    {sessionActions.map(action => <Button key={action.id} label={action.label} variant="quiet" size="compact"
      disabled={action.disabled} onPress={action.onPress} />)}
  </View> : null;
  const saveFailure = error ? <FailureNotice message={error.message} detail={error.detail}>
    {failed ? <Button label={failed.kind === 'start' || failed.kind === 'next' ? text('action.retry') : text('review.retrySave')} busy={pending} onPress={() => {
      const active = scope.current;
      void execute(failed).then(value => {
        if (value && active && scope.current === active
          && (failed.kind === 'start' || failed.kind === 'resume' && !requestedSession)) router.setParams({ sessionId: value.id });
        return failed.kind === 'submit' || failed.kind === 'correct' || failed.kind === 'mix_up' ? advance(value) : undefined;
      });
    }} /> : null}</FailureNotice> : null;
  const saving = pending ? <Text accessibilityLiveRegion="polite" muted={gettingReady}>{gettingReady ? text('state.gettingReady') : text('review.savingNamed', { activity: purpose })}</Text> : null;
  // Within an item, saving and its failure sit between the panel and the rating that caused them; a mix-up has them below.
  const besideItem = session?.state === 'active' && (!!encounter || !!session.mixUp);
  // What is asked, said from the start. A task with an answer field says it itself, and its labels may name the answer.
  const isAskedOpenly = !!encounter && (!requiresCapture || encounter.conditions.revealed);
  const answerText = (answer: string, writing: ReviewEncounter['answerWriting']) =>
    <Text testID="review-answer" selectable align="center" variant={answer.length > longAnswer
      ? 'reviewFocused' : tablet ? 'reviewExampleTablet' : 'reviewExample'} written={writing}>{answer}</Text>;
  // Before a session they stand where the button that starts it was pressed, however long the list above is.
  const besideStart = !session && !requestedSession && !wordSyncSetup && !authoringSetup;
  // Touch: the way back and the session's own controls sit in the capsule; the screen keeps the item and its answer.
  const capsule = !touch ? undefined : session || requestedSession ? <ControlCapsule label={text('review.sessions.one')}>
    <Button label={back.label} icon={!wordSyncSetup && params.origin !== 'plan' ? 'home' : 'arrowLeft'} iconOnly variant="capsule" size="compact"
      disabled={blockedBack} onPress={back.onPress} />
    {session ? <>
      <CapsuleDivider />
      {session.state === 'active' ? <Button label={text('action.pause')} variant="capsule" size="compact" disabled={blocked} onPress={() => void mutate({ kind: 'pause' })} /> : null}
      {assessment ? null : <Button label={text('action.undo')} variant="capsule" size="compact" disabled={undoBlocked}
        {...(undoReason ? { accessibilityHint: undoReason } : {})} onPress={() => void mutate({ kind: 'undo' })} />}
      <Button label={text('review.sessions.title')} variant="capsule" size="compact" disabled={blocked || !!audioPlaying} onPress={leaveSession} />
      {endActions.length ? <Menu label={text('review.sessions.end')} icon="more" variant="capsule" actions={endActions} /> : null}
    </> : null}
  </ControlCapsule> : <ActivityCapsule active="review" {...(packageId ? { packageId } : {})} {...setupBack} />;
  return <AppShell capsule={capsule} header={session || requestedSession
    ? { title: heading, ...(touch ? {} : { back: { ...back, disabled: blockedBack } }),
      ...(session ? { progress: session.total === null ? selectedScope ? text('review.progress.completed', { done: session.completed }) : text('review.progress.reviewed', { done: session.completed })
        : text('review.progress.of', { done: session.completed, all: session.total }) } : {}) }
    : { title: heading, ...place }}>
    <View style={styles.workspace(tablet)}>
      {readError ? <Panel><FailureNotice message={readError.message} detail={readError.detail}><Button label={text('review.sessions.retry')} busy={loading} onPress={() => void refresh()} /></FailureNotice></Panel> : null}
      {loading ? <Text accessibilityLiveRegion="polite">{text('review.sessions.loading')}</Text> : null}
      {!wordSyncSetup && !authoringSetup ? recentSessions : null}
      {!session && !requestedSession ? <Panel>
        {wordSyncSetup ? <WordSyncSetup client={client}
          initialPackageId={typeof params.packageId === 'string' ? params.packageId : ''}
            disabled={blocked} saving={pending} onStart={startWordSync}
          onOpenKnowledge={packageId => router.push({ pathname: '/knowledge', params: { packageId } })} />
          : authoringSetup ? <OwnQuestionsSetup client={client}
            materialId={typeof params.materialId === 'string' ? params.materialId : ''}
            disabled={blocked} onStart={startAuthored}
            onEdit={() => router.canGoBack() ? router.back()
              : router.push({ pathname: '/materials', params: { id: typeof params.materialId === 'string' ? params.materialId : '' } })} /> : <>
        {saving}{saveFailure}
        {failed ? null : <Button label={text('review.start')} variant={continuation || readError ? 'secondary' : 'primary'}
          disabled={blocked || readError !== null}
          {...(readError ? { accessibilityHint: text('review.sessions.needed') } : {})} onPress={() => void start(false)} />}
        {readError ? <Text variant="caption" muted>{text('review.sessions.awaited')}</Text> : null}
        <View style={styles.optionGroup}>
          <Button label={text('review.size')} variant="quiet" size="compact"
            icon={sessionOptions ? 'chevronDown' : 'chevronRight'} accessibilityState={{ expanded: sessionOptions }}
            onPress={() => setSessionOptions(value => !value)} />
          {sessionOptions ? <>
            <Text variant="caption" muted>{text('review.sizeRange')}</Text>
            <Row><TextField label={text('review.sizeLimit')} value={limit} onChangeText={setLimit} keyboardType="number-pad" maxLength={4} />
              <Button label={text('review.startSized')} variant="secondary" disabled={blocked || !finiteValid} onPress={() => void start(true)} /></Row>
          </> : null}
        </View>
        <View style={styles.optionGroup}>
          <Row><Button label={text('practice.words')} variant="secondary" disabled={blocked} onPress={practice} />
          <Button label={text('activity.wordSync')} variant="secondary" disabled={blocked} onPress={() => router.push({
            pathname: '/review', params: { activity: 'word_sync', origin: 'review', ...(packageId ? { packageId } : {}) },
          })} /></Row>
        </View>
        </>}
      </Panel> : session ? <>
        {sessionControls}
        {selectedScope ? <Text variant="caption" muted>{selectedScope}</Text> : null}
        {assessment ? <AssessmentStatus client={client} session={session} onResults={() => router.dismissTo({
          pathname: '/plan', params: { result: session.id, packageId: assessment.query.packageId } })} /> : null}
        {session.state === 'paused' ? <Panel><Text>{text('review.pausedNamed', { activity: purpose })}</Text>
          <Button label={text('action.resume')} disabled={blocked} onPress={() => void mutate({ kind: 'resume' })} /></Panel>
          : session.state === 'stopped' || session.state === 'complete' ? <SessionEnd client={client} session={session}
            purpose={purpose} onDone={leaveSession} />
          : session.state === 'unavailable' ? <Panel><Text>{text('review.nextUnprepared')}</Text>{nextItem}</Panel>
          : encounter ? <LanguageScope packageId={encounter.packageId}>
            <View style={styles.face(tablet, viewport.height)} testID="review-cue">
              {/* At the top of the panel, which stays where it is however long the answer makes the panel. */}
              {isAskedOpenly ? <Text variant="caption" muted>{encounter.parts.map(part => part.label).join(' · ')}</Text> : null}
              <View style={styles.faceBody}>
              <Text selectable align="center" variant={encounter.direction === 'focused' ? tablet ? 'reviewFocusedTablet' : 'reviewFocused' : tablet ? 'reviewCueTablet' : 'reviewCue'} writing={encounter.cueWriting}>{encounter.cue}</Text>
              {encounter.requiredMedia ? <ReviewAudio ref={audio} key={encounter.id} encounter={encounter} media={media}
                disabled={blocked} onDelivery={delivery} /> : null}
              {answered && cardSettled && encounter.answer !== null ? answerText(encounter.answer, encounter.answerWriting) : null}
              <WritingNotice />
              {!speech || !answered || !spokenForm ? null : spokenForm.text ? <PronunciationPlayback key={spokenForm.id} client={client} speech={speech} text={spokenForm.text}
                onOpenVoiceSettings={() => router.navigate({ pathname: '/settings', params: { section: 'voice' } })} />
                : spokenForm.text === null ? <FailureNotice message={text('review.pronunciationLost')}>
                  <Button label={text('pronunciation.retry')} variant="secondary" busy={spokenForm.attempt !== spokenAttempt}
                    onPress={() => setSpokenAttempt(value => value + 1)} />
                </FailureNotice> : null}
              </View>
            </View>
            {responseSpec?.kind === 'typed_text' ? <TextField label={text('review.response')}
              value={response?.kind === 'typed_text' ? response.text : ''}
              editable={!blocked && !encounter.capture} multiline multilineSize="compact" maxLength={responseSpec.maxBytes}
              onChangeText={text => setDraft({ encounterId: encounter.id, response: { kind: 'typed_text', text } })} /> : null}
            {responseSpec?.kind === 'choice_id' ? <Stack>
              {responseSpec.options.map(option => <Button key={option.id} label={option.label} writing={option.writing} variant="secondary"
                accessibilityState={{ selected: response?.kind === 'choice_id' && response.id === option.id }}
                disabled={blocked || !!encounter.capture}
                onPress={() => setDraft({ encounterId: encounter.id, response: { kind: 'choice_id', id: option.id } })} />)}
            </Stack> : null}
            {requiresCapture && !encounter.capture ? <Button label={text('review.check')}
              disabled={!actionable || responseSpec?.kind === 'choice_id' && response?.kind !== 'choice_id'}
              onPress={captureResponse} /> : null}
            {validating ? <Button label={stopping ? text('review.stoppingCheck') : text('review.stopCheck')} variant="secondary"
              disabled={stopping} onPress={() => { setStopping(true); validation.current?.abort(); }} /> : null}
            {encounter.capture?.feedback ? <Stack>
              <Text variant="caption" muted>{text('review.feedback')}</Text>
              {encounter.capture.feedback.parts.map(part => <Row key={part.id}>
                <Text>{encounter.parts.find(asked => asked.id === part.id)?.label}</Text>
                <Badge variant="label" {...verdict[part.got]} />
              </Row>)}
            </Stack> : null}
            {encounter.correction ? <Row>
              <Button label={kept.length ? text('review.keep', { grades: kept }) : text('review.keepAsIs')} variant="quiet" size="compact" disabled={blocked} onPress={() => void mutate({ kind: 'next' }).then(advance)} />
            </Row> : null}
            {encounter.conditions.scaffolds.length ? <Text testID="review-scaffolds" variant="caption" muted>{assistance(encounter.conditions.scaffolds, session.mode)}</Text> : null}
            {saving}{saveFailure}
            {answered && cardSettled && assessment?.query.checked && encounter.capture?.feedback
              ? <Button label={text('review.nextItem')} disabled={!canRate} onPress={() => void submit(checkedGrades(encounter, 'remembered'))} />
              : answered && cardSettled && encounter.capture?.feedback && !encounter.correction
              ? <AfterCheck key={encounter.id} disabled={!canRate} onNext={way => void submit(checkedGrades(encounter, way))} />
              : answered && cardSettled ?
              <RatingMatrix key={`${encounter.id}:${encounter.correction}`} parts={encounter.parts} kept={encounter.kept}
                disabled={!canRate} onSubmit={grades => void submit(grades)} />
              : <Button label={text('review.reveal')} shortcut={viewport.width < keyCapWidth ? undefined : text('key.space')} busy={answered} disabled={!actionable || !canReveal || !!audioPlaying} onPress={reveal} />}
            {encounter.task && encounter.conditions.revealed ? <Stack>
              <Button label={text('review.details')} variant="quiet" accessibilityState={{ expanded: taskDetails }}
                onPress={() => setTaskDetails(value => !value)} />
              {taskDetails ? <>
                <Text variant="caption" muted>{encounter.task.attribution}</Text>
                <Text variant="caption" muted>{questionLimit[encounter.task.limit]}</Text>
              </> : null}
            </Stack> : null}
            {encounter.source ? <Button label={text('source.return')} variant="quiet" disabled={blocked || !!audioPlaying}
              onPress={() => void returnSource()} /> : null}
            {missingSource?.encounterId === encounter.id ? <MissingSource anchor={missingSource.anchor}
              onLocated={() => void returnSource()} onSkip={() => setMissingSource(null)} /> : null}
            {returnError ? <FailureNotice message={returnError.message} detail={returnError.detail}>
              <Button label={text('action.retry')} accessibilityLabel={text('source.retryReturn')} variant="quiet" disabled={blocked || !!audioPlaying}
                onPress={() => void returnSource()} />
            </FailureNotice> : null}
          </LanguageScope> : session.mixUp ? <WritingScope.Provider value={session.mixUp.writing ?? null}>
            <View style={styles.face(tablet, viewport.height)} testID="review-cue">
              <Text selectable align="center" variant={tablet ? 'reviewCueTablet' : 'reviewCue'} writing={session.mixUp.writing}>{session.mixUp.cue}</Text>
              {session.mixUp.answer === undefined ? null : answerText(session.mixUp.answer, session.mixUp.answerWriting)}
              <WritingNotice />
            </View>
            <MixUp key={session.mixUp.encounterId} question={session.mixUp} disabled={blocked}
              onAnswer={answer => void answerMixUp(answer)}>{saving}{saveFailure}</MixUp>
          </WritingScope.Provider> : nextItem}
      </> : null}
      {besideItem || besideStart ? null : saving}
      {saveFailure && !besideItem && !besideStart ? <Panel>{saveFailure}</Panel> : null}
      {wordSyncSetup || authoringSetup ? recentSessions : null}
    </View>
  </AppShell>;
}
/** What an answer to this kind of question does not show. */
const questionLimit: Readonly<Record<QuestionLimit, Phrase>> = {
  dictionary_facts: text('question.dictionaryFacts'), few_options: text('question.fewOptions'), one_example: text('question.oneExample'),
};
// A checked answer is graded by the package's check, never by the learner.
function checkedGrades(encounter: NonNullable<ReviewSession['encounter']>, way: Way): ReviewGrade[] {
  return encounter.parts.map(({ id }) => {
    const got = encounter.capture?.feedback?.parts.find(part => part.id === id)?.got;
    return { partId: id, way, easy: false,
      quality: got === 'right' ? 'fluent' : got === 'wrong' ? 'missed' : null };
  });
}

const styles = StyleSheet.create(theme => ({
  sessionControls: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.tiny },
  workspace: (tablet: boolean) => ({ width: '100%', maxWidth: tablet ? 760 : 500, alignSelf: 'center', minWidth: 0, gap: tablet ? theme.spacing.large : theme.spacing.medium } as const),
  optionGroup: { gap: theme.spacing.small, paddingTop: theme.spacing.medium, ...divider(theme, 'top') },
  sessionRow: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small,
    paddingVertical: theme.spacing.small, ...divider(theme, 'bottom') },
  sessionCopy: { flexGrow: 1, flexBasis: '50%', minWidth: 0, gap: theme.spacing.tiny },
  faceBody: { flexGrow: 1, width: '100%', minWidth: 0, alignItems: 'center', justifyContent: 'center', gap: theme.spacing.medium },
  // The panel never claims more than its share of a short window, so Pause, Undo and Sessions stay on screen.
  face: (tablet: boolean, windowHeight: number) => ({
    minHeight: tablet ? Math.min(440, Math.round(windowHeight * cardHeightShare)) : 300, width: '100%', minWidth: 0, alignItems: 'center', justifyContent: 'center',
    padding: tablet ? theme.spacing.section : theme.spacing.large, gap: theme.spacing.medium, ...surface(theme, 'tile'),
  } as const),
}));
