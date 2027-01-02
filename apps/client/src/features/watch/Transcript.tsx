import { isKnown } from '@mlearn/ui/word-color';
import { useEffect, useLayoutEffect, useRef, useState, type ComponentProps, type PropsWithChildren, type ReactNode, type RefObject } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { SourceRecord, TranscriptPage, AnalysisBatch, AnalyzedToken, Cue } from '@mlearn/contracts';
import type { TextAnchor } from '@mlearn/ui/inline-word';
import { candidatesOf, RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Menu } from '@mlearn/ui/menu';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { explained, failure, isFinal, type Failure } from '../failure';
import { AnnotatedText } from '../annotated-text';
import type { InspectedWord } from '../inspector';
import { around, reads, type Help } from '../meeting';
import { tileHelp, cueAnchor, displayedText, emptyMaterial, CaptureList, SourceCapture, useCandidateMeanings, useSourcePractice, type TextCandidate } from '../material';
import { useRouter } from 'expo-router';
import { divider } from '@mlearn/ui/surface';
import { text } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';


export function cueTime(milliseconds: number) {
  const seconds = Math.floor(Math.max(0, milliseconds) / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** Bounded source navigation. Cue text/timestamps are never rewritten for display. */
export function Transcript({ client, source, open, onOpenChange, onSeek, analysis, onAnalysis, onInspect, hovered,
  vocabulary, onVocabularyChange, onFailing, onRetry, analyzingLine, floatingControls, menuRef, moreActions = [], children }: PropsWithChildren<{
  client: RuntimeClient;
  source: SourceRecord;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSeek: (positionMs: number) => number | null;
  analysis: AnalysisBatch | null;
  onAnalysis: (analysis: AnalysisBatch | null) => void;
  onInspect: (inspection: InspectedWord) => void;
  hovered: ReadonlySet<string>;
  vocabulary: boolean;
  onVocabularyChange: (vocabulary: boolean) => void;
  /** Whether this sidebar reports a failure: it then speaks for the video too, whose own notice would repeat it. */
  onFailing: (failing: boolean) => void;
  /** Repeats what failed beside this sidebar; its Retry is the only one shown. */
  onRetry: () => void;
  /** While the line on the film is analyzed: a look-up shares that language guest and would be refused. */
  analyzingLine: boolean;
  floatingControls?: (focusTarget: () => View | null) => ReactNode;
  /** The player's one menu also carries the source's other actions. */
  menuRef?: RefObject<View | null>;
  moreActions?: ComponentProps<typeof Menu>['actions'];
}>) {
  const read = useTexts();
  const router = useRouter();
  const [draft, setDraft] = useState('');
  const [query, setQuery] = useState('');
  const [after, setAfter] = useState<number | null>(null);
  const [reload, setReload] = useState(0);
  const [captureRefresh, setCaptureRefresh] = useState(0);
  const [order, setOrder] = useState<'subtitle' | 'unknown'>('subtitle');
  const [filter, setFilter] = useState<'all' | 'dictionary' | 'hovered'>('all');
  const trigger = useRef<View>(null);
  const visibleWords = useRef(new Set<string>());
  const [page, setPage] = useState<TranscriptPage | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [analysisError, setAnalysisError] = useState<Failure | null>(null);
  const [analysisPending, setAnalysisPending] = useState(false);
  const analysisStarted = useRef(0);
  useLayoutEffect(() => {
    if (!open || !analysis || !analysisStarted.current || process.env.EXPO_PUBLIC_MLEARN_METRICS !== '1') return;
    const started = analysisStarted.current;
    const frame = requestAnimationFrame(() => {
      console.info(`annotation-ui phase=transcript_commit timestamp_ms=${Date.now()} request_to_frame_ms=${(performance.now() - started).toFixed(3)} cues=${analysis.cues.length}`);
      analysisStarted.current = 0;
    });
    return () => cancelAnimationFrame(frame);
  }, [open, analysis]);
  const [navigating, setNavigating] = useState(false);
  const [returnPosition, setReturnPosition] = useState<number | null>(null);
  const [navigationError, setNavigationError] = useState<{ cueIndex: number; failure: Failure } | null>(null);
  const current = useRef('');
  const generation = useRef(0);
  /** The lines whose words are shown. A new analysis of the same lines leaves them until it is there. */
  const analysed = useRef('');
  const identity = JSON.stringify([source.id, source.subtitleRevision, source.packageId, source.packageVersion, source.subtitleOffsetMs, after, query, open]);
  current.current = identity;
  const lines = JSON.stringify([source.id, source.subtitleRevision, source.packageId, source.packageVersion, after, query]);
  async function refreshAnalysis() {
    if (!open || current.current !== identity) throw new Error('Transcript changed; reopen the inspection.');
    const owner = generation.current;
    analysisStarted.current = performance.now();
    const result = await client.analyzeTranscript(source.id, after, query);
    if (current.current !== identity || generation.current !== owner || result.sourceId !== source.id ||
      result.subtitleRevision !== source.subtitleRevision || result.packageId !== source.packageId ||
      result.packageVersion !== source.packageVersion) throw new Error('Transcript changed; reopen the inspection.');
    analysed.current = lines;
    onAnalysis(result);
    setAnalysisError(null);
  }
  async function seek(cueIndex: number) {
    if (navigating || !source.subtitleRevision) return;
    setNavigating(true);
    setNavigationError(null);
    const owner = generation.current;
    try {
      const position = await client.cuePosition(source.id, source.subtitleRevision, cueIndex);
      if (current.current !== identity || generation.current !== owner) return;
      const previous = onSeek(position);
      if (previous === null) throw new Error('Playback is not ready. Close Transcript and retry after the video loads.');
      setReturnPosition(value => value ?? previous);
    } catch (cause) {
      if (current.current === identity && generation.current === owner)
        setNavigationError({ cueIndex, failure: failure(cause, text('transcript.lineNotOpened')) });
    } finally {
      if (generation.current === owner) setNavigating(false);
    }
  }
  function returnToPlayback() {
    if (returnPosition === null || navigating) return;
    try {
      if (onSeek(returnPosition) === null)
        throw new Error('Playback is not ready. Close Transcript and retry after the video loads.');
      setReturnPosition(null); setNavigationError(null);
    } catch (cause) {
      setNavigationError({ cueIndex: -1, failure: failure(cause, text('transcript.notReturned')) });
    }
  }
  useEffect(() => {
    if (!open) return;
    current.current = identity;
    generation.current++;
    setNavigating(false);
    setNavigationError(null);
    let active = true;
    setPending(true);
    setError(null);
    setAnalysisError(null);
    setAnalysisPending(true);
    if (analysed.current !== lines) onAnalysis(null);
    void refreshAnalysis().catch((cause: unknown) => {
      if (active) setAnalysisError(failure(cause, text('transcript.analysisLost')));
    }).finally(() => { if (active) setAnalysisPending(false); });
    void client.transcript(source.id, after, query).then(value => {
      if (active && value.sourceId === source.id && value.subtitleRevision === source.subtitleRevision)
        setPage(value);
    }).catch((cause: unknown) => {
      if (active) setError(failure(cause, text('transcript.lost')));
    }).finally(() => { if (active) setPending(false); });
    return () => { active = false; generation.current++; if (current.current === identity) current.current = ''; };
  }, [client, source.id, source.subtitleRevision, source.packageId, source.packageVersion, source.subtitleOffsetMs, open, after, query, reload, onAnalysis]);

  const prepared = analysis?.sourceId === source.id && analysis.subtitleRevision === source.subtitleRevision
    && analysis.packageId === source.packageId && analysis.packageVersion === source.packageVersion ? analysis : null;
  async function inspect(cue: Cue, token: AnalyzedToken, anchor: TextAnchor, help: Help) {
    if (!source.subtitleRevision) return;
    const owner = generation.current;
    try {
      const position = await client.cuePosition(source.id, source.subtitleRevision, cue.index);
      if (current.current !== identity || owner !== generation.current) return;
      onInspect({ ...help, sourceForm: token.displayText ?? token.text, context: cue.text, words: candidatesOf(token), anchor,
        sourceAnchor: cueAnchor(source, cue, token, position), packageRevision: prepared?.packageRevision,
        showContext: true, onChanged: refreshAnalysis });
    } catch (cause) {
      if (current.current === identity && owner === generation.current)
        setNavigationError({ cueIndex: cue.index, failure: failure(cause, text('transcript.lineNotOpened')) });
    }
  }
  const captureCandidates: TextCandidate[] = [];
  const seen = new Set<string>();
  for (const analyzed of prepared?.cues ?? []) for (const token of analyzed.tokens) {
    const word = candidatesOf(token)[0];
    const itemId = word?.item;
    const status = prepared?.annotations.find(annotation => annotation.cueIndex === analyzed.cue.index
      && annotation.tokenStart === token.start)?.status ?? 'pending';
    if (!itemId || token.notStudied || vocabulary && filter === 'dictionary' && token.nearbyMeaning === false || seen.has(itemId) || captureCandidates.length >= 128
      || vocabulary && filter === 'hovered' && !candidatesOf(token).some(word => hovered.has(word.item))) continue;
    seen.add(itemId);
    // The bulk action resolves each selected cue's native media time on demand.
    captureCandidates.push({ key: itemId, word, knowledgeStatus: status, presentation: token.presentation, surface: token.text, resolveCuePosition: true, content: { ...emptyMaterial(source.packageId),
      itemId, packageRevision: prepared?.packageRevision ?? null, phrase: token.displayText ?? token.text, context: displayedText(analyzed.cue.text, analyzed.tokens),
      source: cueAnchor(source, analyzed.cue, token, Math.max(0, analyzed.cue.startMs - source.subtitleOffsetMs)) } });
  }
  // "Unknown first" orders, it does not hide: known words keep their place after the rest (stable sort).
  if (vocabulary && order === 'unknown') captureCandidates.sort((a, b) => Number(isKnown(a.knowledgeStatus)) - Number(isKnown(b.knowledgeStatus)));
  const meanings = useCandidateMeanings(open && prepared && !analyzingLine ? words => client.inspectItems(source.id, prepared.subtitleRevision,
    prepared.packageRevision, words).then(batch => batch.items) : null,
    JSON.stringify([prepared?.sourceId, prepared?.subtitleRevision, prepared?.packageRevision]), captureCandidates);
  const dictionaryItems = meanings.items;
  const dictionaryError = meanings.error;
  const dictionaryPending = meanings.pending
    || !!prepared && analyzingLine && !dictionaryError && !dictionaryItems.length && captureCandidates.length > 0;
  const resolvedCandidates = captureCandidates.flatMap(candidate => meanings.resolve(candidate) ?? []);
  visibleWords.current = new Set(resolvedCandidates.map(candidate => candidate.key));
  const practice = useSourcePractice(client, resolvedCandidates, identity, sessionId => {
    onOpenChange(false);
    router.push({ pathname: '../review', params: { sessionId } });
  });
  // One outage fails both reads. Vocabulary needs only the analysis; in Transcript the missing lines come first.
  const sourceError = vocabulary ? analysisError : error ?? (pending ? null : analysisError);
  const failing = open && !!(sourceError ?? dictionaryError);
  useEffect(() => { onFailing(failing); return () => onFailing(false); }, [failing, onFailing]);
  const sourceFeedback = <>
    {pending ? <Text accessibilityLiveRegion="polite">{text('transcript.loading')}</Text> : null}
    {analysisPending ? <Text accessibilityLiveRegion="polite">{text('transcript.analyzing')}</Text> : null}
    {sourceError ? <FailureNotice message={sourceError.message} detail={sourceError.detail}>
      {isFinal(sourceError) ? null : <Button label={text('action.retry')} accessibilityLabel={text('transcript.retry')} onPress={() => { onRetry(); setReload(value => value + 1); }} />}</FailureNotice> : null}
    {!pending && !error && page?.cues.length === 0 ? <Text>{text('transcript.noMatch')}</Text> : null}
  </>;
  const dictionaryFeedback = <>
    {dictionaryPending ? <Text variant="caption" accessibilityLiveRegion="polite">{text('transcript.loadingEntries')}</Text> : null}
    {dictionaryError && !sourceError ? <FailureNotice message={dictionaryError.message} detail={dictionaryError.detail}>
      {isFinal(dictionaryError) ? null : <Button label={text('action.retry')} accessibilityLabel={text('transcript.retryEntries')} size="compact" onPress={() => { onRetry(); meanings.retry(); }} />}</FailureNotice> : null}
    {dictionaryItems.map(item => item.state === 'unavailable'
      ? <Text key={item.itemId} variant="caption">{explained(item.failure, text('reader.entriesLost')).message}</Text> : null)}
  </>;
  const vocabularyControls = <>
    <Row>
      <Button label={practice.retry ? text('practice.retry') : text('practice.start')} size="compact" variant="primary" busy={practice.pending} disabled={dictionaryPending || !resolvedCandidates.length && !practice.retry}
        onPress={() => void practice.start()} />
    </Row>
    <View style={styles.order}><Select label={text('reader.wordOrder')} size="compact" value={order}
      options={[{ value: 'subtitle', label: text('transcript.inSubtitleOrder') }, { value: 'unknown', label: text('reader.unknownFirst') }]}
      onValueChange={value => setOrder(value === 'unknown' ? 'unknown' : 'subtitle')} /></View>
    <View accessibilityRole="radiogroup" accessibilityLabel={read(text('reader.wordsShown'))}><Row>
      {([['all', text('reader.allWords')], ['dictionary', text('reader.dictionaryOnly')], ['hovered', text('reader.hoveredWords')]] as const).map(([value, label]) =>
        <Button key={value} label={label} variant="pill" tone={filter === value ? 'info' : 'neutral'} size="compact"
          accessibilityRole="radio" accessibilityState={{ checked: filter === value }} onPress={() => setFilter(value)} />)}
    </Row></View>
    {practice.error ? <FailureNotice message={practice.error.message} detail={practice.error.detail} /> : null}
    {sourceFeedback}
    {dictionaryFeedback}
  </>;
  return <View>
    <Menu ref={node => { trigger.current = node; if (menuRef) menuRef.current = node; }} label={text('action.more')} icon="transcript" variant="quiet" selected={open} actions={[
      { id: 'transcript', label: text('transcript.title'), current: open && !vocabulary, disabled: !source.subtitleRevision,
        onPress: () => { onVocabularyChange(false); onOpenChange(true); } },
      { id: 'vocabulary', label: text('reader.vocabulary'), current: open && vocabulary, disabled: !source.subtitleRevision,
        onPress: () => { onVocabularyChange(true); onOpenChange(true); } },
      ...moreActions,
    ]} />
    <Dialog open={open} onOpenChange={onOpenChange} title={vocabulary ? text('reader.vocabulary') : text('transcript.title')} presentation="sidebar" modal={false}
    description={vocabulary && prepared && !sourceError ? dictionaryPending ? text('transcript.loadingWords')
      : dictionaryError ? text('transcript.wordsUnavailable') : text('reader.words', { count: resolvedCandidates.length })
      : undefined}
    floatingControls={floatingControls}
    focusTarget={() => trigger.current}>
    {!vocabulary ? <><TextField testID="transcript-search-input" label={text('transcript.search')} variant="search" value={draft} onChangeText={setDraft}
      help={text('transcript.searchHelp')} maxLength={128} autoCapitalize="none" autoCorrect={false} />
    <Row>
      <Button label={text('action.search')} size="compact" variant="secondary" disabled={pending} onPress={() => {
        setPage(null); setAfter(null); setQuery(draft); setReload(value => value + 1);
      }} />
      <Button label={text('action.firstPage')} icon="arrowLeft" iconOnly size="compact" variant="secondary" disabled={pending || after === null}
        onPress={() => { setPage(null); setAfter(null); }} />
      <Button label={text('action.nextPage')} icon="chevronRight" iconOnly size="compact" variant="secondary" disabled={pending || page?.nextIndex == null}
        onPress={() => { setAfter(page?.nextIndex ?? null); setPage(null); }} />
    </Row></> : null}
    {returnPosition !== null ? <Row>
      <Button label={text('transcript.return')} variant="secondary" size="compact"
        disabled={navigating} onPress={returnToPlayback} />
      {navigationError?.cueIndex === -1 ? <FailureNotice message={navigationError.failure.message} detail={navigationError.failure.detail} /> : null}
    </Row> : null}
    {!vocabulary ? sourceFeedback : null}
    {!vocabulary ? page?.cues.map(cue => <View key={cue.index} style={styles.cue}>
      <View style={styles.cueTime}><Button label={cueTime(cue.startMs - source.subtitleOffsetMs)}
        accessibilityLabel={text('watch.goToLine', { line: cue.index + 1, time: cueTime(cue.startMs - source.subtitleOffsetMs) })}
        size="compact" variant="quiet" disabled={navigating} onPress={() => void seek(cue.index)} /></View>
      {navigationError?.cueIndex === cue.index ? <FailureNotice message={navigationError.failure.message} detail={navigationError.failure.detail} /> : null}
      <AnnotatedText rawText={cue.text} variant="body" inspectionMode={source.inspectionTrigger}
        analysis={prepared?.cues.find(value => value.cue.index === cue.index && value.cue.text === cue.text) ?? null}
        annotations={prepared?.annotations ?? []} onInspect={(token, anchor) => void inspect(cue, token, anchor, around({ sound: reads(token) }))} />
    </View>) : null}
    {!vocabulary ? dictionaryFeedback : null}
    {!vocabulary && !sourceError ? <SourceCapture client={client} source={source} onChanged={() => setCaptureRefresh(value => value + 1)} /> : null}
    {resolvedCandidates.length || vocabulary ? <CaptureList client={client} candidates={resolvedCandidates} refreshKey={captureRefresh}
      header={vocabulary ? vocabularyControls : undefined}
      onInspect={(candidate, anchor) => {
        const locator = candidate.content.source?.locator;
        if (locator?.kind !== 'video') return;
        const analyzed = prepared?.cues.find(cue => cue.cue.index === locator.cueIndex);
        const token = analyzed?.tokens.find(token => candidatesOf(token).some(word => word.item === candidate.key));
        if (analyzed && token) void inspect(analyzed.cue, token, { ...anchor, restoreFocus: () => {
          if (visibleWords.current.has(candidate.key)) anchor.restoreFocus();
          else trigger.current?.focus();
        } }, tileHelp(candidate));
      }}
      onLocate={vocabulary ? candidate => {
        const locator = candidate.content.source?.locator;
        if (locator?.kind === 'video' && locator.cueIndex !== null) void seek(locator.cueIndex);
      } : undefined}
      onOpenMaterial={id => router.push({ pathname: '../materials', params: { id, sourceId: source.id } })} /> : null}
    {children}
  </Dialog></View>;
}

const styles = StyleSheet.create(theme => ({
  cueTime: { alignSelf: 'flex-start' },
  order: { alignSelf: 'flex-start', minWidth: 160 },
  cue: { gap: theme.spacing.small, paddingVertical: theme.spacing.small,
    ...divider(theme, 'bottom') },
}));
