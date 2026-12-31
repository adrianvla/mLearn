import { useCallback, useEffect, useRef, useState } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useNavigation, useRouter } from 'expo-router';
import { usePreventRemove } from 'expo-router/react-navigation';
import { StyleSheet } from 'react-native-unistyles';
import type { AuthoredMediaId, AuthoredPracticePreview, ScaffoldKind, ReviewCommand, ReviewCommit, ReviewDelivery, ReviewEncounter, ReviewEncounterId, MixUpAnswer, ReviewGrade, ReviewMode, ReviewSession, SourceAnchor, TaskResponse } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { AppShell, Panel, Row, Stack } from '@mlearn/ui/layout';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { useRuntime, type SpeechHost } from '../../bootstrap/RuntimeProvider';
import { PronunciationPlayback, spokenOf } from '../inspector';
import { ReviewAudio } from '../review-media';
import { ActivityBackButton, ActivityCapsule, ActivityNavigation } from '../navigation';
import { MissingSource, isSourceMissing } from '../source-entry';
import { CapsuleDivider, ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { Menu } from '@mlearn/ui/menu';
import { RatingMatrix } from './RatingMatrix';
import { cardHeightShare, keyCapWidth, ratingLabel, tabletWidth } from './rating';
import { useReviewKeys } from './useReviewKeys';
import { CalibrationSetup } from './CalibrationSetup';
import { ExpertProbeSetup } from './ExpertProbeSetup';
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
function practiceScope(mode: ReviewMode): string | null {
  switch (mode.kind) {
    case 'practice': return 'Selected Materials';
    case 'authored_practice': return 'Your Material';
    case 'target_practice': return 'Selected words';
    case 'collection_practice': return 'Selected Knowledge items';
    case 'calibration': return 'Unmeasured words';
    case 'assessment': return 'Assessment items';
    case 'continuous':
    case 'finite': return null;
  }
}

const sessionStateLabel: Record<ReviewSession['state'], string> = {
  active: 'In progress', paused: 'Paused', complete: 'Finished', stopped: 'Stopped', unavailable: 'Unavailable',
};

function savedScope(value: ReviewSession): string {
  const { mode } = value;
  if (mode.kind === 'finite') return `${mode.limit}-item Review`;
  return practiceScope(mode) ?? 'Ongoing Review';
}

const sourceKindLabel = {
  message: 'Conversation', image: 'Image', document: 'Reading', video: 'Video',
};

/** Characters past which an answer, such as a dictionary definition, reads at the focused size rather than the example size. */
const longAnswer = 48;

/** Why an answer counts as assisted, in the learner's words. */
function scaffoldLabel(kind: ScaffoldKind): string | null {
  if (typeof kind !== 'string') return 'package' in kind ? null : kind satisfies never;
  switch (kind) {
    case 'inspector': return 'looked up';
    case 'source': return 'source checked';
    case 'solution_before': return 'answer seen before';
    case 'shown_again': return 'seen just now';
    case 'cue': case 'solution': case 'sound_above': case 'meaning_beside': case 'card_front': return null;
  }
}
// Practice the learner chose is admitted as source-assisted: they picked it with its answer in view, before any source opens.
function scaffoldReason(kind: ScaffoldKind, mode: ReviewMode): string | null {
  if (kind !== 'source') return scaffoldLabel(kind);
  switch (mode.kind) {
    case 'collection_practice': return 'chosen by you';
    case 'authored_practice': return 'your own Material';
    case 'continuous': case 'finite': case 'practice': case 'target_practice': case 'calibration': case 'assessment':
      return scaffoldLabel(kind);
  }
}

/** Sessions without a fixed end go on until the learner ends them or nothing is left. */
const endsAnytime = (mode: ReviewMode) => mode.kind === 'continuous' || mode.kind === 'finite' || mode.kind === 'collection_practice';

export function ReviewScreen() {
  const host = useRuntime();
  const touch = useFormFactor() !== 'desktop';
  return host.available ? <ReviewWorkspace client={host.client} media={host.authoredMedia} speech={host.speech} />
    : <AppShell capsule={touch ? <ActivityCapsule active="review" /> : undefined} header={<ActivityNavigation active="review">
      <Text variant="heading" accessibilityRole="header">Review</Text>
    </ActivityNavigation>}>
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
      if (scope.current === active && readOwner.current === read) setReadError(failure(cause, 'Your Review sessions couldn’t be loaded.'));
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
          if (!(cause instanceof RuntimeError && cause.code === 'getting_ready')) throw cause;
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
      if (controller?.signal.aborted && cause instanceof RuntimeError && cause.code === 'cancelled'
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
      const rejectedAuthored = rejection instanceof RuntimeError && rejection.code === 'stale_authored_preview'
        && command.kind === 'start' && command.start.mode.kind === 'authored_practice';
      failedCommand.current = rejectedAuthored ? null : command;
      if (scope.current === active && active) {
        setFailed(rejectedAuthored ? null : command); setError(failure(rejection, rejectedAuthored ? 'This Material changed, so practice didn’t start. Preview it again.'
          : command.kind === 'start' ? 'This couldn’t be started.' : command.kind === 'next' ? 'The next card couldn’t be loaded.' : 'Your Review progress wasn’t saved.'));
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
      if (scope.current === active) setError(failure(cause, 'This couldn’t be ended.'));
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
      throw new RuntimeError('cancelled', 'The audio encounter is no longer active.');
    // Pause atomically persists interruption before unmounting the player.
    // Its cleanup acknowledges that state instead of issuing a paused mutation.
    if (latest.state === 'paused' && value === 'interrupted' && latest.encounter.conditions.delivery === 'interrupted')
      return;
    if (latest.state !== 'active')
      throw new RuntimeError('cancelled', 'The audio session is no longer active.');
    if (failedCommand.current)
      throw new RuntimeError('busy', 'Retry the pending Review save first.');
    const saved = await execute(client.prepareReviewMutation(latest, { kind: 'delivery', encounterId, delivery: value }));
    if (!saved) throw new RuntimeError('unavailable', 'Audio delivery could not be saved. Retry the Review save.');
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
      if (scope.current === active && !failedCommand.current) setError(failure(cause, 'Review couldn’t be left cleanly. Try again.'));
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
      if (scope.current === active && readOwner.current === read) setReadError(failure(cause, 'Your Review sessions couldn’t be loaded.'));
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
  async function startAuthored(preview: AuthoredPracticePreview): Promise<boolean> {
    const active = scope.current;
    if (!active || flight.current || failedCommand.current || loading || returnLock.current) return false;
    const value = await execute(client.prepareReviewStart({
      kind: 'authored_practice', materialId: preview.materialId, materialRevision: preview.materialRevision,
      packageRevision: preview.packageRevision, fingerprint: preview.fingerprint,
    }));
    if (value && scope.current === active) {
      router.setParams({ sessionId: value.id });
      return true;
    }
    return false;
  }
  async function startCalibration(mode: Extract<ReviewMode, { kind: 'calibration' }>) {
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
      else setReturnError(failure(cause, 'The source for this item couldn’t be opened.'));
    } finally {
      returnLock.current = false;
      if (scope.current === active) setReturning(false);
    }
  }
  const encounter = session?.encounter;
  // After Reveal the item's target-language form can be heard through the shared speech
  // provider the Inspector uses, as far as the package says that a voice can say it.
  // It is looked up when the item opens, and the answer shows only once it has settled, so the
  // revealed card appears whole and the rating below it never moves under a press.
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
      : client.lookUp({ packageId: encounter.packageId, expectedRevision: null, item: encounter.targetId, seen: [] })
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
    } catch (cause) { setError(failure(cause, 'Your answer couldn’t be checked.')); }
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
  const finiteValid = /^[1-9]\d{0,2}$/.test(limit) && Number(limit) <= 128;
  const selectedScope = session ? practiceScope(session.mode) : null;
  const calibrationSetup = params.activity === 'calibration';
  const authoringSetup = params.activity === 'authoring';
  const blockedBack = pending && !gettingReady || returning || failed !== null;
  const home = () => router.dismissTo('/');
  const wordSyncBack = params.origin === 'review'
    ? { label: 'Back to Review', onPress: () => router.canGoBack() ? router.back() : router.setParams({ activity: '', sessionId: '', origin: '' }) }
    : { label: 'Back to Home', onPress: home };
  const assessment = session?.mode.kind === 'assessment' ? session.mode : null;
  const purpose = assessment ? 'Assessment' : session?.mode.kind === 'calibration' || !session && calibrationSetup
    ? 'Word Sync' : !session && authoringSetup ? 'Author probes' : selectedScope ? 'Word Practice' : 'Review';
  const requestedSession = typeof params.sessionId === 'string' && params.sessionId.length > 0;
  const packageId = typeof params.packageId === 'string' ? params.packageId : undefined;
  const continuation = sessions.find(value => value.state === 'active' || value.state === 'paused' || value.state === 'unavailable');
  // A session that ended with nothing done holds nothing to reopen.
  const listed = sessions.filter(value => value.completed > 0 || value.state !== 'complete' && value.state !== 'stopped');
  const recentSessions = !session && !requestedSession && listed.length ? <Stack>
    <Text variant="section" accessibilityRole="header">{continuation ? 'Continue learning' : 'Recent sessions'}</Text>
    {[...(continuation ? [continuation] : []), ...listed.filter(value => value.id !== continuation?.id)].map((value, index) => {
      const selected = practiceScope(value.mode);
      const savedPurpose = value.mode.kind === 'assessment' ? 'Assessment'
        : value.mode.kind === 'calibration' ? 'Word Sync' : selected ? 'Word Practice' : 'Review';
      const continuing = value.id === continuation?.id;
      const savedScopeLabel = savedScope(value);
      const source = value.encounter?.source ?? (value.mode.kind === 'practice' && value.mode.items.length === 1 ? value.mode.items[0]?.source : null);
      const sourceLabel = source ? sourceKindLabel[source.locator.kind] : null;
      const context = sourceLabel ? `${savedScopeLabel} · ${sourceLabel}` : savedScopeLabel;
      const detail = selected ? context : sourceLabel;
      const progress = value.total === null ? `${value.completed} done` : `${value.completed} of ${value.total} done`;
      const state = sessionStateLabel[value.state];
      const action = continuing ? `Continue ${savedPurpose}` : 'Open session';
      return <View key={value.id} style={styles.sessionRow}>
        <View style={styles.sessionCopy}>
          <Text variant="listTitle">{selected ? savedPurpose : savedScopeLabel}</Text>
          <Text variant="caption" muted>{state} · {progress}</Text>
          {detail ? <Text variant="caption" muted>{detail}</Text> : null}
        </View>
        <Button label={action} accessibilityLabel={`${action}: ${continuing ? '' : `${savedPurpose} · `}${context}, ${state}, ${progress}${continuing ? '' : `, session ${index + 1}`}`}
          variant={continuing ? 'primary' : 'quiet'} disabled={blocked} onPress={() => void open(value.id, continuing)} />
      </View>;
    })}
  </Stack> : null;
  const back = calibrationSetup ? wordSyncBack : params.origin === 'plan' ? { label: 'Back to Plan',
    onPress: () => router.canGoBack() ? router.back() : router.dismissTo('/plan') } : { label: 'Home', onPress: home };
  const setupBack = calibrationSetup ? { back: { ...wordSyncBack, disabled: blocked } } : authoringSetup ? { back: {
    label: 'Back to Review', disabled: blocked, onPress: () => router.setParams({ activity: '', materialId: '' }),
  } } : {};
  const leaveSession = () => { current.current = null; setSession(null); router.setParams({ sessionId: '' }); };
  const practice = () => router.push({ pathname: '/knowledge', ...(packageId ? { params: { packageId } } : {}) });
  const undoReason = failed ? 'Retry the save first.' : pending || loading || returning ? 'Wait for Review to save.'
    : !session?.canUndo ? encounter?.correction ? 'This is the first answer of the session.' : 'Nothing to undo yet.'
    : audioPlaying ? 'Wait for the audio to finish.' : null;
  const undoBlocked = undoReason !== null;
  const unfinished = session && session.state !== 'complete' && session.state !== 'stopped' ? session : null;
  const endActions = [
    ...(unfinished && endsAnytime(unfinished.mode) ? [{ id: 'end-practice', label: selectedScope ? 'End Practice' : 'End Review',
      disabled: pending || loading || returning || failed !== null && failed.kind !== 'next' || !!audioPlaying,
      onPress: () => void endPractice() }] : []),
    ...(unfinished && assessment ? [{ id: 'end-assessment', label: 'End assessment', disabled: blocked || !!audioPlaying,
      onPress: () => void mutate({ kind: 'stop' }) }] : []),
  ];
  const nextItem = session && !encounter && !session.mixUp && (session.state === 'active' || session.state === 'unavailable')
    ? <Button label={session.state === 'unavailable' ? 'Prepare next words' : 'Next'} disabled={blocked}
      onPress={() => void mutate({ kind: 'next' })} /> : null;
  const sessionActions = [{ id: 'sessions', label: 'Sessions', disabled: blocked || !!audioPlaying, onPress: leaveSession }, ...endActions];
  // Session controls open the session, above the card, so an open Adjust or a long answer never pushes them away.
  const sessionControls = session && !touch ? <View style={styles.sessionControls}>
    {session.state === 'active' ? <Button label="Pause" variant="quiet" size="compact" disabled={blocked} onPress={() => void mutate({ kind: 'pause' })} /> : null}
    {assessment || !unfinished && !session.canUndo ? null : <Button label="Undo" shortcut={viewport.width < keyCapWidth ? undefined : 'Z'} variant="quiet" size="compact" disabled={undoBlocked}
      {...(undoReason ? { accessibilityHint: undoReason } : {})} onPress={() => void mutate({ kind: 'undo' })} />}
    {sessionActions.map(action => <Button key={action.id} label={action.label} variant="quiet" size="compact"
      disabled={action.disabled} onPress={action.onPress} />)}
  </View> : null;
  const saveFailure = error ? <FailureNotice message={error.message} detail={error.detail}>
    {failed ? <Button label={failed.kind === 'start' || failed.kind === 'next' ? 'Retry' : 'Retry Review save'} busy={pending} onPress={() => {
      const active = scope.current;
      void execute(failed).then(value => {
        if (value && active && scope.current === active
          && (failed.kind === 'start' || failed.kind === 'resume' && !requestedSession)) router.setParams({ sessionId: value.id });
        return failed.kind === 'submit' || failed.kind === 'correct' || failed.kind === 'mix_up' ? advance(value) : undefined;
      });
    }} /> : null}</FailureNotice> : null;
  const saving = pending ? <Text accessibilityLiveRegion="polite" muted={gettingReady}>{gettingReady ? 'Getting ready…' : `Saving ${purpose}…`}</Text> : null;
  // Within an item, saving and its failure sit between the card and the rating that caused them; a mix-up has them below.
  const besideItem = session?.state === 'active' && (!!encounter || !!session.mixUp);
  // What is asked, said from the start. A task with an answer field says it itself, and its labels may name the answer.
  const isAskedOpenly = !!encounter && (!requiresCapture || encounter.conditions.revealed);
  const answerText = (answer: string, writing: ReviewEncounter['answerWriting']) =>
    <Text testID="review-answer" selectable align="center" variant={answer.length > longAnswer
      ? 'reviewFocused' : tablet ? 'reviewExampleTablet' : 'reviewExample'} written={writing}>{answer}</Text>;
  // Before a session they stand where the button that starts it was pressed, however long the list above is.
  const besideStart = !session && !requestedSession && !calibrationSetup && !authoringSetup;
  // Touch: the way back and the session's own controls sit in the capsule; the screen keeps the item and its answer.
  const capsule = !touch ? undefined : session || requestedSession ? <ControlCapsule label="Session">
    <Button label={back.label} icon={back.label === 'Home' ? 'home' : 'arrowLeft'} iconOnly variant="capsule" size="compact"
      disabled={blockedBack} onPress={back.onPress} />
    {session ? <>
      <CapsuleDivider />
      {session.state === 'active' ? <Button label="Pause" variant="capsule" size="compact" disabled={blocked} onPress={() => void mutate({ kind: 'pause' })} /> : null}
      {assessment ? null : <Button label="Undo" variant="capsule" size="compact" disabled={undoBlocked}
        {...(undoReason ? { accessibilityHint: undoReason } : {})} onPress={() => void mutate({ kind: 'undo' })} />}
      <Button label="Sessions" variant="capsule" size="compact" disabled={blocked || !!audioPlaying} onPress={leaveSession} />
      {endActions.length ? <Menu label="End session" icon="more" variant="capsule" actions={endActions} /> : null}
    </> : null}
  </ControlCapsule> : <ActivityCapsule active="review" {...(packageId ? { packageId } : {})} {...setupBack} />;
  return <AppShell capsule={capsule} header={<Row wrap={false}>
    {session || requestedSession ? <>
      {touch ? null : <ActivityBackButton {...back} disabled={blockedBack} />}
      <View style={styles.title}>
        <Text variant="heading" accessibilityRole="header" numberOfLines={1}>{purpose}</Text>
        {session ? <Text variant="caption" muted numberOfLines={1}>{session.total === null ? `${session.completed} ${selectedScope ? 'completed' : 'reviewed'}` : `${session.completed} / ${session.total}`}</Text> : null}
      </View>
    </> : <ActivityNavigation active="review" {...(packageId ? { packageId } : {})} {...setupBack}>
      <Text variant="heading" accessibilityRole="header">{purpose}</Text>
    </ActivityNavigation>}
  </Row>}>
    <View style={styles.workspace(tablet)}>
      {readError ? <Panel><FailureNotice message={readError.message} detail={readError.detail}><Button label="Retry Review sessions" busy={loading} onPress={() => void refresh()} /></FailureNotice></Panel> : null}
      {loading ? <Text accessibilityLiveRegion="polite">Loading Review sessions…</Text> : null}
      {!calibrationSetup && !authoringSetup ? recentSessions : null}
      {!session && !requestedSession ? <Panel>
        {calibrationSetup ? <CalibrationSetup client={client}
          initialPackageId={typeof params.packageId === 'string' ? params.packageId : ''}
            disabled={blocked} saving={pending} onStart={startCalibration}
          onOpenKnowledge={packageId => router.push({ pathname: '/knowledge', params: { packageId } })} />
          : authoringSetup ? <ExpertProbeSetup client={client}
            materialId={typeof params.materialId === 'string' ? params.materialId : ''}
            disabled={blocked} onStart={startAuthored}
            onEdit={() => router.canGoBack() ? router.back()
              : router.push({ pathname: '/materials', params: { id: typeof params.materialId === 'string' ? params.materialId : '' } })} /> : <>
        {saving}{saveFailure}
        {failed ? null : <Button label="Start Review" variant={continuation || readError ? 'secondary' : 'primary'}
          disabled={blocked || readError !== null}
          {...(readError ? { accessibilityHint: 'Your sessions need to load first.' } : {})} onPress={() => void start(false)} />}
        {readError ? <Text variant="caption" muted>Starts once your sessions load.</Text> : null}
        <View style={styles.optionGroup}>
          <Button label="Session size" variant="quiet" size="compact"
            icon={sessionOptions ? 'chevronDown' : 'chevronRight'} accessibilityState={{ expanded: sessionOptions }}
            onPress={() => setSessionOptions(value => !value)} />
          {sessionOptions ? <>
            <Text variant="caption" muted>1–128 items</Text>
            <Row><TextField label="Finite Review limit" value={limit} onChangeText={setLimit} keyboardType="number-pad" maxLength={4} />
              <Button label="Start finite Review" variant="secondary" disabled={blocked || !finiteValid} onPress={() => void start(true)} /></Row>
          </> : null}
        </View>
        <View style={styles.optionGroup}>
          <Row><Button label="Word Practice" variant="secondary" disabled={blocked} onPress={practice} />
          <Button label="Word Sync" variant="secondary" disabled={blocked} onPress={() => router.push({
            pathname: '/review', params: { activity: 'calibration', origin: 'review', ...(packageId ? { packageId } : {}) },
          })} /></Row>
        </View>
        </>}
      </Panel> : session ? <>
        {sessionControls}
        {selectedScope ? <Text variant="caption" muted>{selectedScope}</Text> : null}
        {assessment ? <AssessmentStatus client={client} session={session} onResults={() => router.dismissTo({
          pathname: '/plan', params: { result: session.id, packageId: assessment.query.packageId } })} /> : null}
        {session.message && session.state === 'active' ? <Text accessibilityLiveRegion="polite">{session.message}</Text> : null}
        {session.state === 'paused' ? <Panel><Text>{purpose} paused</Text>
          <Button label="Resume" disabled={blocked} onPress={() => void mutate({ kind: 'resume' })} /></Panel>
          : session.state === 'stopped' || session.state === 'complete' ? <SessionEnd client={client} session={session}
            purpose={purpose} onDone={leaveSession} />
          : session.state === 'unavailable' ? <Panel><Text>The next words need preparing first.</Text>{nextItem}</Panel>
          : encounter ? <LanguageScope packageId={encounter.packageId}>
            <View style={styles.face(tablet, viewport.height)} testID="review-cue">
              {/* At the top of the card, which stays where it is however long the answer makes the card. */}
              {isAskedOpenly ? <Text variant="caption" muted>{encounter.targets.map(target => target.label).join(' · ')}</Text> : null}
              <View style={styles.faceBody}>
              <Text selectable align="center" variant={encounter.direction === 'focused' ? tablet ? 'reviewFocusedTablet' : 'reviewFocused' : tablet ? 'reviewCueTablet' : 'reviewCue'} writing={encounter.cueWriting}>{encounter.cue}</Text>
              {encounter.requiredMedia ? <ReviewAudio ref={audio} key={encounter.id} encounter={encounter} media={media}
                disabled={blocked} onDelivery={delivery} /> : null}
              {answered && cardSettled && encounter.answer !== null ? answerText(encounter.answer, encounter.answerWriting) : null}
              <WritingNotice />
              {!speech || !answered || !spokenForm ? null : spokenForm.text ? <PronunciationPlayback key={spokenForm.id} client={client} speech={speech} text={spokenForm.text} tone="content"
                onOpenVoiceSettings={() => router.navigate({ pathname: '/settings', params: { section: 'voice' } })} />
                : spokenForm.text === null ? <FailureNotice message="The pronunciation couldn’t be prepared.">
                  <Button label="Retry pronunciation" variant="secondary" busy={spokenForm.attempt !== spokenAttempt}
                    onPress={() => setSpokenAttempt(value => value + 1)} />
                </FailureNotice> : null}
              </View>
            </View>
            {responseSpec?.kind === 'typed_text' ? <TextField label="Your response"
              value={response?.kind === 'typed_text' ? response.text : ''}
              editable={!blocked && !encounter.capture} multiline multilineSize="compact" maxLength={responseSpec.maxBytes}
              onChangeText={text => setDraft({ encounterId: encounter.id, response: { kind: 'typed_text', text } })} /> : null}
            {responseSpec?.kind === 'choice_id' ? <Stack>
              {responseSpec.options.map(option => <Button key={option.id} label={option.label} writing={option.writing} variant="secondary"
                accessibilityState={{ selected: response?.kind === 'choice_id' && response.id === option.id }}
                disabled={blocked || !!encounter.capture}
                onPress={() => setDraft({ encounterId: encounter.id, response: { kind: 'choice_id', id: option.id } })} />)}
            </Stack> : null}
            {requiresCapture && !encounter.capture ? <Button label="Check response"
              disabled={!actionable || responseSpec?.kind === 'choice_id' && response?.kind !== 'choice_id'}
              onPress={captureResponse} /> : null}
            {validating ? <Button label={stopping ? 'Stopping validation' : 'Stop validation'} variant="secondary"
              disabled={stopping} onPress={() => { setStopping(true); validation.current?.abort(); }} /> : null}
            {encounter.capture?.feedback ? <Stack>
              <Text variant="caption" muted>Feedback</Text>
              {encounter.capture.feedback.parts.map(part => <Row key={part.id}>
                <Text>{encounter.targets.find(target => target.id === part.id)?.label}</Text>
                <Badge variant="label" {...verdict[part.got]} />
              </Row>)}
            </Stack> : null}
            {encounter.correction ? <Row>
              <Button label={`Keep ${ratingLabel(encounter.kept ?? [])}`} variant="quiet" size="compact" disabled={blocked} onPress={() => void mutate({ kind: 'next' }).then(advance)} />
            </Row> : null}
            {encounter.conditions.scaffolds.length ? <Text testID="review-scaffolds" variant="caption" muted>Assisted{[...new Set(encounter.conditions.scaffolds
              .flatMap(kind => scaffoldReason(kind, session.mode) ?? []))].map(reason => ` · ${reason}`).join('')}</Text> : null}
            {saving}{saveFailure}
            {answered && cardSettled && assessment?.query.checked && encounter.capture?.feedback
              ? <Button label="Next item" disabled={!canRate} onPress={() => void submit(checkedGrades(encounter))} />
              : answered && cardSettled ?
              <RatingMatrix key={`${encounter.id}:${encounter.correction}`} targets={encounter.targets}
                focused={encounter.direction === 'focused'} disabled={!canRate} onSubmit={grades => void submit(grades)} />
              : <Button label="Reveal" shortcut={viewport.width < keyCapWidth ? undefined : 'Space'} busy={answered} disabled={!actionable || !canReveal || !!audioPlaying} onPress={reveal} />}
            {encounter.task && encounter.conditions.revealed ? <Stack>
              <Button label="Task details" variant="quiet" accessibilityState={{ expanded: taskDetails }}
                onPress={() => setTaskDetails(value => !value)} />
              {taskDetails ? <>
                <Text variant="caption" muted>{encounter.task.attribution}</Text>
                {encounter.task.limitations ? <Text variant="caption" muted>{encounter.task.limitations}</Text> : null}
              </> : null}
            </Stack> : null}
            {encounter.source ? <Button label="Return to source" variant="quiet" disabled={blocked || !!audioPlaying}
              onPress={() => void returnSource()} /> : null}
            {missingSource?.encounterId === encounter.id ? <MissingSource anchor={missingSource.anchor}
              onLocated={() => void returnSource()} onSkip={() => setMissingSource(null)} /> : null}
            {returnError ? <FailureNotice message={returnError.message} detail={returnError.detail}>
              <Button label="Retry" accessibilityLabel="Retry returning to source" variant="quiet" disabled={blocked || !!audioPlaying}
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
      {calibrationSetup || authoringSetup ? recentSessions : null}
    </View>
  </AppShell>;
}
// A checked pick is graded by the package validator, never by the learner.
function checkedGrades(encounter: NonNullable<ReviewSession['encounter']>): ReviewGrade[] {
  return encounter.targets.map(target => {
    const got = encounter.capture?.feedback?.parts.find(part => part.id === target.id)?.got;
    return { targetId: target.id, way: 'remembered', easy: false,
      quality: got === 'right' ? 'fluent' : got === 'wrong' ? 'missed' : null };
  });
}

const styles = StyleSheet.create(theme => ({
  title: { flexDirection: 'row', alignItems: 'baseline', gap: theme.spacing.small, flexShrink: 1, minWidth: 0 },
  sessionControls: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.tiny },
  workspace: (tablet: boolean) => ({ width: '100%', maxWidth: tablet ? 760 : 500, alignSelf: 'center', minWidth: 0, gap: tablet ? theme.spacing.large : theme.spacing.medium } as const),
  optionGroup: { gap: theme.spacing.small, paddingTop: theme.spacing.medium, ...divider(theme, 'top') },
  sessionRow: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small,
    paddingVertical: theme.spacing.small, ...divider(theme, 'bottom') },
  sessionCopy: { flexGrow: 1, flexBasis: '50%', minWidth: 0, gap: theme.spacing.tiny },
  faceBody: { flexGrow: 1, width: '100%', minWidth: 0, alignItems: 'center', justifyContent: 'center', gap: theme.spacing.medium },
  // The card never claims more than its share of a short window, so Pause, Undo and Sessions stay on screen.
  face: (tablet: boolean, windowHeight: number) => ({
    minHeight: tablet ? Math.min(440, Math.round(windowHeight * cardHeightShare)) : 300, width: '100%', minWidth: 0, alignItems: 'center', justifyContent: 'center',
    padding: tablet ? theme.spacing.section : theme.spacing.large, gap: theme.spacing.medium, ...surface(theme, 'tile'),
  } as const),
}));
