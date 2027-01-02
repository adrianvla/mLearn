import { LanguageScope, WritingNotice, languageOption, useLanguageLook } from '../linguistic';
import { useDrawnWriting } from '@mlearn/ui/writing';
import { Surface } from '@mlearn/ui/ground';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Platform, ScrollView, View, useWindowDimensions } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useNavigation, useRouter } from 'expo-router';
import { useIsFocused, usePreventRemove } from 'expo-router/react-navigation';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { AppShell, Row } from '@mlearn/ui/layout';
import { Dialog, dialogSidebarBreakpoint, dialogSidebarWidth } from '@mlearn/ui/dialog';
import { TextField } from '@mlearn/ui/text-field';
import { Select } from '@mlearn/ui/select';
import { useFormFactor } from '@mlearn/ui/form-factor';
import type { TextBounds } from '@mlearn/ui/inline-word';
import { StillWhilePressed } from '@mlearn/ui/still-while-pressed';
import type { Cue, SourceWindow, SourceAnchor, AnalysisBatch, PackageSummary, SubtitleDirection, SubtitleLimitation, SourceRecord } from '@mlearn/contracts';
import { candidatesOf, failedAs, failureOf, isWord, type RuntimeClient } from '@mlearn/runtime-client';
import { isOtherLanguage, text, type Phrase } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { useRuntime, useWindowControlsWidth } from '../../bootstrap/RuntimeProvider';
import { useWordMarks } from '../../bootstrap/ViewPreferences';
import { MediaTracks } from './MediaTracks';
import { useSpokenLanguage } from './spokenLanguage';
import { AnnotatedText } from '../annotated-text';
import { Inspector, type InspectedWord, type Inspection } from '../inspector';
import { cueHelp, cueMetText, lookUpMetText, useMeetings } from '../meeting';
import { Transcript } from './Transcript';
import { NearbyWords } from './NearbyWords';
import { MediaOverlay } from '@mlearn/ui/media-overlay';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, isFinal, type Failure } from '../failure';
import { cueAnchor, displayedText, emptyMaterial, MaterialEditor, type MaterialEditorHandle } from '../material';
import { SourceEntryScreen } from '../source-entry';
import { useWatchTogether, WatchTogetherPanel, type PlaybackState } from '../watch-together';

const web = Platform.OS === 'web';
type VideoSelection = SourceAnchor & {
    readonly locator: Extract<SourceAnchor['locator'], { kind: 'video' }>;
};
const limitationNames: Record<SubtitleLimitation, Phrase> = {
    styling: text('watch.styling'), positioning: text('watch.positioning'), effects: text('watch.effects'),
};
// The runtime rejects larger offsets (crates/runtime/src/watch.rs); the field names that limit before sending.
const offsetLimitMs = 24 * 60 * 60 * 1000;
const inspectionTriggers = [
    { value: 'click', label: text('reader.onClick') }, { value: 'immediate', label: text('reader.onHover') },
    { value: 'delayed', label: text('reader.onDelayedHover') }, { value: 'modifier', label: text('reader.onShiftHover') },
] as const;
/** The screen names the source, never its file: a title that is only the file name loses its extension. */
function displayTitle(source: SourceWindow['source']) {
    const file = source.mediaPath.split(/[\\/]/).pop() ?? '';
    const extension = file.lastIndexOf('.');
    return source.title === file && extension > 0 ? file.slice(0, extension) : source.title;
}
/** A moment inside the cue that was read, also when the film went on past its end meanwhile. */
function placeIn(source: SourceWindow['source'], cue: Cue, positionMs: number) {
    const clock = positionMs + source.subtitleOffsetMs;
    return clock < cue.startMs || clock >= cue.endMs ? Math.max(0, cue.startMs - source.subtitleOffsetMs) : positionMs;
}
/** Whether the subtitles are gone or are others now, while the film itself is there. */
function subtitleFileFailure(error: unknown) {
  const why = failureOf(error);
  return why?.kind === 'source_missing' && why.part === 'subtitles';
}

type SourceChange = (client: RuntimeClient) => Promise<SourceWindow>;
/** A change of speed, offset or source setting that was not saved, with what its Retry repeats: nothing, where no
 * subtitle line lies in the direction asked for. */
type SettingFailure = Failure & { readonly change: SourceChange | null; readonly reanalyze: boolean; readonly from: 'capsule' | 'settings' };
/** Nothing was lost, and a repeat finds no line either. */
function missingLine(error: unknown): Phrase | null {
  const why = failureOf(error);
  if (why?.kind !== 'missing') return null;
  return why.what === 'line_before' ? text('watch.noPreviousLine') : why.what === 'line_after' ? text('watch.noNextLine') : null;
}
/** The player bar has room for a sentence with its Retry from this width on. */
const roomInBar = 920;

/** Going back by less is a wobble of the player; by more, the learner is looking for another scene. */
const REPLAY_MS = { least: 300, most: 60_000 };

/** Whether these words were found in the subtitles that the film has now, by the package it has now. */
const isAnalysisOf = (batch: AnalysisBatch, source: SourceRecord) => batch.sourceId === source.id
    && batch.subtitleRevision === source.subtitleRevision && batch.packageId === source.packageId && batch.packageVersion === source.packageVersion;

export function WatchScreen() {
    const host = useRuntime();
    const router = useRouter();
    const params = useLocalSearchParams<{ id?: string; packageId?: string; materialId?: string; proposalId?: string; reviewSessionId?: string; reviewEncounterId?: string }>();
    if (!params.id && !params.materialId && !params.proposalId && !params.reviewSessionId && !params.reviewEncounterId)
        return <SourceEntryScreen kind="video" preferredPackage={typeof params.packageId === 'string' ? params.packageId : undefined} />;
    if (!host.available) return <AppShell header={{ title: text('activity.watch'), back: { label: text('place.home'), onPress: () => router.dismissTo('/') } }}><Text accessibilityRole="alert">{host.reason}</Text></AppShell>;
    return <WatchWorkspace />;
}
function WatchWorkspace() {
    const read = useTexts();
    const host = useRuntime();
    const MediaPlayer = host.available ? host.media.MediaPlayer : null;
    const windowControls = useWindowControlsWidth();
    const router = useRouter();
    const navigation = useNavigation();
    const routeFocused = useIsFocused();
    const params = useLocalSearchParams<{
        id: string;
        materialId?: string;
        proposalId?: string;
        reviewSessionId?: string;
        reviewEncounterId?: string;
    }>();
    const id = typeof params.id === 'string' ? params.id : '';
    const insets = useSafeAreaInsets();
    const viewport = useWindowDimensions();
    // Touch web: the way back leads the player's capsule. Native players keep their own transport.
    const formFactor = useFormFactor();
    const capsule = web && formFactor !== 'desktop';
    const [subtitleInset, setSubtitleInset] = useState(128);
    const [subtitleHeight, setSubtitleHeight] = useState(0);
    const [toolbarHeight, setToolbarHeight] = useState(0);
    const [stageHeight, setStageHeight] = useState(0);
    const [overlayHeight, setOverlayHeight] = useState(0);
    const [nearbyWordsTop, setNearbyWordsTop] = useState(0);
    const { theme } = useUnistyles();
    const [window, setWindow] = useState<SourceWindow | null>(null);
    const [batch, setBatch] = useState<AnalysisBatch | null>(null);
    const [transcriptBatch, setTranscriptBatch] = useState<AnalysisBatch | null>(null);
    const [position, setPosition] = useState(0);
    const [inspection, setInspection] = useState<Inspection | null>(null);
    // Words the learner inspected in this source feed the Vocabulary "Hovered words" view, as in the Reader.
    const [hovered, setHovered] = useState<ReadonlySet<string>>(new Set());
    const [playerAudioTracks, setPlayerAudioTracks] = useState(0);
    useEffect(() => { setHovered(new Set()); }, [id]);
    // The Inspector stays over the video, beside a docked transcript or vocabulary sidebar.
    const withRegion = <Value extends Pick<Inspection, 'anchor'>>(value: Value): Value => ({ ...value, anchor: { ...value.anchor, region: { x: 0, width: viewport.width - sidebarInset } } });
    function inspect(value: InspectedWord) {
        if (!window) return;
        setInspection(withRegion({ ...value, openedAt: meetings.opened(lookUpMetText('watch', window.source.packageId, writing, value)) }));
        setHovered(previous => value.words.every(word => previous.has(word.item)) ? previous
            : new Set([...previous, ...value.words.map(word => word.item)]));
    }
    const meetings = useMeetings(host.available ? host.client : null);
    const look = useLanguageLook(window?.source.packageId);
    const writing = useDrawnWriting(look.writing);
    const readings = useWordMarks().reading;
    const [meanings, setMeanings] = useState<ReadonlySet<string>>(new Set());
    const [audible, setAudible] = useState(false);
    const spoken = useSpokenLanguage(host.available ? host.client : null, window?.source);
    const heard = audible && spoken !== undefined && !isOtherLanguage(spoken, look.language);
    const filmHelp = useMemo(() => ({ meanings, readings, heard }), [meanings, readings, heard]);
    const [returnedSelection, setReturnedSelection] = useState<VideoSelection | null>(null);
    const returnedCue = useRef<View>(null);
    const restoredInspection = useRef<SourceAnchor | null>(null);
    const selectedSource = useRef(returnedSelection);
    selectedSource.current = returnedSelection;
    const [error, setError] = useState<(Failure & { readonly subtitles?: true }) | null>(null);
    const [analysisError, setAnalysisError] = useState<Failure | null>(null);
    const [momentError, setMomentError] = useState<Failure | null>(null);
    const [momentReload, setMomentReload] = useState(0);
    const [analysisPending, setAnalysisPending] = useState(false);
    const analysisStarted = useRef(0);
    useLayoutEffect(() => {
        if (!batch || !analysisStarted.current || process.env.EXPO_PUBLIC_MLEARN_METRICS !== '1') return;
        const started = analysisStarted.current;
        const frame = requestAnimationFrame(() => {
            console.info(`annotation-ui phase=caption_commit timestamp_ms=${Date.now()} request_to_frame_ms=${(performance.now() - started).toFixed(3)} cues=${batch.cues.length}`);
            analysisStarted.current = 0;
        });
        return () => cancelAnimationFrame(frame);
    }, [batch]);
    const [saveError, setSaveError] = useState<Failure | null>(null);
    const [busy, setBusy] = useState(false);
    const [replacement, setReplacement] = useState<{ from: string; to: string; owner: object | null } | null>(null);
    const [opening, setOpening] = useState(false);
    const [updating, setUpdating] = useState(false);
    const [transcriptOpen, setTranscriptOpen] = useState(false);
    const [vocabulary, setVocabulary] = useState(false);
    const [playbackOpen, setPlaybackOpen] = useState(false);
    // Transcript, Vocabulary and Playback options dock beside the video they act on.
    const sidebarInset = (transcriptOpen || playbackOpen) && web && viewport.width >= dialogSidebarBreakpoint ? dialogSidebarWidth : 0;
    const sourceCovered = transcriptOpen && (!vocabulary || sidebarInset === 0);
    const [synchronizationOpen, setSynchronizationOpen] = useState(false);
    const [nearbyWordsOpen, setNearbyWordsOpen] = useState(false);
    const [captureOpen, setCaptureOpen] = useState(false);
    const captureEditor = useRef<MaterialEditorHandle>(null);
    const [subtitleCapture, setSubtitleCapture] = useState<SourceAnchor | null>(null);
    const [captureText, setCaptureText] = useState('');
    // The golden player bar keeps one menu; the word lists, capture, sync and playback live in it.
    const moreTrigger = useRef<View>(null);
    const offsetTrigger = useRef<View>(null);
    const playbackOpener = useRef<'toolbar' | 'offset'>('toolbar');
    const [offsetDraft, setOffsetDraft] = useState('0');
    const [offsetError, setOffsetError] = useState<Phrase | null>(null);
    const [settingFailure, setSettingFailure] = useState<SettingFailure | null>(null);
    const [settingNoticeHeight, setSettingNoticeHeight] = useState(0);
    const [sidebarFailing, setSidebarFailing] = useState(false);
    const [subtitleError, setSubtitleError] = useState<Failure | null>(null);
    // Null until read: an unread list must not be mistaken for a missing package.
    const [languages, setLanguages] = useState<PackageSummary[] | null>(null);
    const languageUpdated = !!window && !!languages?.some(item => item.id === window.source.packageId && item.version !== window.source.packageVersion);
    const packageMissing = !!window && !!languages && !languages.some(item => item.id === window.source.packageId);
    // A video that could not be opened keeps its name and language from the library.
    const [recorded, setRecorded] = useState<{ readonly title: string; readonly packageId: string } | null>(null);
    const [sourceReload, setSourceReload] = useState(0);
    const [analysisReload, setAnalysisReload] = useState(0);
    const [analyzed, setAnalyzed] = useState<string | null>(null);
    const latest = useRef({
        position: 0, duration: 0
    });
    const lastSaved = useRef(0);
    const mounted = useRef(true);
    const session = useRef<ReturnType<RuntimeClient['beginSourceSession']> | null>(null);
    const consumedReturn = useRef('');
    const activeSource = useRef(id);
    const focused = useRef<object | null>(null);
    const departure = useRef<object | null>(null);
    activeSource.current = id;
    useEffect(() => {
        const node = returnedCue.current;
        if (!node || !returnedSelection || restoredInspection.current === returnedSelection || !batch
            || batch.sourceId !== returnedSelection.sourceId || batch.subtitleRevision !== returnedSelection.locator.subtitleRevision
            || batch.packageId !== returnedSelection.packageId || batch.packageVersion !== returnedSelection.packageVersion) return;
        const cue = batch.cues.find(item => item.cue.index === returnedSelection.locator.cueIndex && item.cue.text === returnedSelection.text);
        const token = cue?.tokens.find(item => item.start === returnedSelection.locator.selectionStart && item.end === returnedSelection.locator.selectionEnd);
        if (!isWord(token)) return;
        const current = session.current;
        const measure = (publish: (bounds: TextBounds) => void) => node.measureInWindow((x, y, width, height) => {
            if (selectedSource.current === returnedSelection && current?.isCurrent() && returnedCue.current === node) publish({ x, y, width, height });
        });
        measure(bounds => {
            restoredInspection.current = returnedSelection;
            const word = { sourceForm: token.displayText ?? token.text, words: candidatesOf(token), sourceAnchor: returnedSelection, ...cueHelp(token, filmHelp) };
            setInspection(withRegion({ ...word, context: displayedText(returnedSelection.text, cue?.tokens ?? []),
                packageRevision: batch.packageRevision, openedAt: meetings.opened(lookUpMetText('watch', batch.packageId, writing, word)),
                anchor: { ...bounds, measure, restoreFocus: () => node.focus() } }));
        });
    }, [batch, returnedSelection]);
    const saveFailed = useRef(false);
    const controller = useRef<{
        seekTo: (positionMs: number) => void;
        pauseAndRead: () => {
            positionMs: number;
            durationMs: number;
        };
        follow: (state: PlaybackState) => Promise<boolean>;
    } | null>(null);
    // Inspecting, capturing, explaining and dialogs never pause playback: the learner inspects in real time.
    const [togetherShown, setTogetherShown] = useState(true);
    const together = useWatchTogether(host.available ? host.client : null, routeFocused, window ? {
        sourceId: window.source.id, rate: window.source.playbackRate,
        positionMs: () => latest.current.position,
        follow: state => controller.current?.follow(state) ?? null,
    } : null);
    useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
    const unopened = !!error && !window;
    useEffect(() => {
        if (!host.available || !unopened) return;
        let active = true;
        void host.client.recentSources().then(sources => {
            const source = sources.find(item => item.id === id);
            if (active && source) setRecorded({ title: displayTitle(source), packageId: source.packageId });
        }).catch(() => {
            // The failure notice already names the problem; the title falls back to "Watch".
        });
        return () => { active = false; };
    }, [host, id, unopened]);
    useEffect(() => {
        // A failed analysis may only mean an updated package is installed; that recovery needs the list.
        if (!host.available || !playbackOpen && !analysisError) return;
        let active = true;
        void host.client.snapshot().then(snapshot => {
            if (active) setLanguages(snapshot.installedPackages.filter(item => item.capabilities.includes('read')));
        }).catch((cause: unknown) => {
            // Read only to explain a failed analysis, whose own notice already offers Retry.
            if (active && playbackOpen) setSettingFailure({ ...failure(cause, text('watch.settingsLost')),
                change: client => client.sourceWindow(id, latest.current.position), reanalyze: false, from: 'settings' });
        });
        return () => { active = false; };
    }, [host, playbackOpen, analysisError, momentReload]);
    useFocusEffect(useCallback(() => {
        if (!host.available)
            return;
        let active = true;
        const owner = {};
        focused.current = owner;
        const current = host.client.beginSourceSession();
        session.current = current;
        setBusy(false);
        setOpening(false);
        setUpdating(false);
        setWindow(previous => previous?.source.id === id ? previous : null);
        setBatch(null);
        setMomentError(null);
        setInspection(null);
        setReturnedSelection(null);
        setTranscriptOpen(false);
        setTranscriptBatch(null);
        setPlaybackOpen(false);
        setSynchronizationOpen(false);
        setNearbyWordsOpen(false);
        setCaptureOpen(false);
        setSubtitleCapture(null);
        void current.ready.then(async () => {
            const restored = typeof params.proposalId === 'string'
                ? await host.client.returnMaterialProposalSource(params.proposalId)
                : typeof params.reviewSessionId === 'string' && typeof params.reviewEncounterId === 'string'
                    ? await host.client.returnReviewSource(params.reviewSessionId, params.reviewEncounterId) : null;
            if (restored) {
                if (restored.type !== 'material_source' || restored.window.source.id !== id
                    || restored.anchor.locator.kind !== 'video')
                    throw new Error('This source return does not match the selected video.');
                if (active && current.isCurrent())
                    setReturnedSelection({ ...restored.anchor, locator: restored.anchor.locator });
                return restored.window;
            }
            if (typeof params.materialId === 'string' && consumedReturn.current !== params.materialId) {
                const restored = await host.client.returnMaterialSource(params.materialId);
                if (restored.type !== 'material_source') {
                    if (active && current.isCurrent()) {
                        if (restored.type === 'conversation_material_source') {
                            router.replace({ pathname: '../messenger', params: {
                                id: restored.conversation.id, materialId: params.materialId,
                                messageId: restored.message.id, messageSequence: String(restored.message.sequence),
                            } });
                        } else {
                            router.replace({ pathname: '../reader', params: {
                                id: restored.window.source.id, materialId: params.materialId,
                            } });
                        }
                    }
                    return null;
                }
                if (restored.anchor.locator.kind !== 'video') {
                    throw new Error('The returned source is not a video location.');
                }
                if (active && current.isCurrent()) {
                    consumedReturn.current = params.materialId;
                    setReturnedSelection({ ...restored.anchor, locator: restored.anchor.locator });
                }
                return restored.window;
            }
            return host.client.resumeSource(id);
        }).then(w => {
            if (!w) return;
            if (active && current.isCurrent()) {
                setWindow(w);
                setPosition(w.source.positionMs);
                // Focus clears the batch even when the retained source has the
                // same revision, cues and position. Reanalyze after admission.
                setAnalysisReload(value => value + 1);
                latest.current = {
                    position: w.source.positionMs, duration: w.source.durationMs
                };
            }
        }).catch(e => {
            if (active && current.isCurrent())
                setError(subtitleFileFailure(e)
                    ? { ...failure(e, text('watch.subtitlesGone')), subtitles: true }
                    : failure(e, text('watch.notOpened')));
        });
        return () => {
            active = false;
            departure.current = null;
            setNearbyWordsOpen(false);
            if (focused.current === owner) focused.current = null;
            const owned = session.current;
            void owned?.cancel().catch(e => {
                if (mounted.current && session.current === owned)
                    setError(failure(e, text('watch.closedBadly')));
            });
        };
    }, [host, id, params.materialId, params.proposalId, params.reviewSessionId, params.reviewEncounterId, sourceReload]));
    const bucket = Math.floor(position / 2000);
    const subtitleTime = position + (window?.source.subtitleOffsetMs ?? 0);
    const cues = window?.cues.filter(c => c.startMs <= subtitleTime && c.endMs > subtitleTime) ?? [];
    const cueKey = cues.map(c => c.index).join(',');
    const ready = window?.source.id === id;
    const subtitleRevision = window?.source.subtitleRevision;
    const subtitleOffset = window?.source.subtitleOffsetMs;
    const packageId = window?.source.packageId;
    const packageVersion = window?.source.packageVersion;
    const analysisKey = JSON.stringify([id, subtitleRevision, subtitleOffset, packageId, packageVersion, bucket, cueKey,
        analysisReload, sourceReload, momentReload]);
    useEffect(() => {
        const source = window?.source;
        const inView = routeFocused && !sourceCovered && source && batch?.sourceId === source.id
            && batch.subtitleRevision === source.subtitleRevision && batch.packageId === source.packageId ? cues : [];
        meetings.show(inView.flatMap(cue => {
            const tokens = batch?.cues.find(value => value.cue.index === cue.index)?.tokens;
            return source && tokens ? [cueMetText(source, source.packageId, writing, cue, tokens, filmHelp)] : [];
        }));
    }, [meetings, window?.source, batch, cueKey, sourceCovered, routeFocused, filmHelp, writing]);
    useEffect(() => {
        if (!host.available || !ready || !window || !subtitleRevision || sourceCovered)
            return;
        let active = true;
        const current = session.current;
        const source = window.source;
        void host.client.sourceWindow(id, latest.current.position).then(w => {
            if (active && current?.isCurrent() && w.source.id === source.id &&
                w.source.subtitleRevision === source.subtitleRevision &&
                w.source.packageId === source.packageId && w.source.packageVersion === source.packageVersion) {
                setWindow(w);
                setMomentError(null);
            }
        }).catch(e => {
            if (active && current?.isCurrent() && !failedAs(e, 'cancelled'))
                setMomentError(failure(e, text('watch.momentLost')));
        });
        return () => { active = false; };
    }, [host, id, ready, subtitleRevision, subtitleOffset, packageId, packageVersion, bucket, cueKey, sourceReload, momentReload, sourceCovered]);
    useEffect(() => {
        if (!host.available || !ready || !window || !subtitleRevision || sourceCovered)
            return;
        let active = true;
        const current = session.current;
        const source = window.source;
        setAnalysisPending(true);
        analysisStarted.current = performance.now();
        void host.client.analyzeSource(id, latest.current.position).then(b => {
            if (active && current?.isCurrent() && isAnalysisOf(b, source)) {
                setBatch(b);
                setAnalysisError(null);
            }
        }).catch(e => {
            if (active && current?.isCurrent() && !failedAs(e, 'cancelled')) {
                // Words that were found in these subtitles are still right.
                setBatch(kept => kept && isAnalysisOf(kept, source) ? kept : null);
                setAnalysisError(failure(e, text('watch.analysisLost')));
            }
        }).finally(() => { if (active) { setAnalysisPending(false); setAnalyzed(analysisKey); } });
        return () => { active = false; setAnalysisPending(false); };
    }, [host, ready, analysisKey, sourceCovered]);
    async function persist(positionMs = latest.current.position, durationMs = latest.current.duration) {
        if (!host.available || !Number.isFinite(durationMs) || durationMs <= 0)
            return;
        try {
            await host.client.savePosition(id, Math.min(positionMs, durationMs), durationMs);
            saveFailed.current = false;
            if (mounted.current)
                setSaveError(null);
        }
        catch (e) {
            saveFailed.current = true;
            if (mounted.current)
                setSaveError(failure(e, text('watch.placeNotSaved')));
            throw e;
        }
    }
    function retryMoment() {
        setMomentError(null);
        setAnalysisError(null);
        setSaveError(null);
        setMomentReload(value => value + 1);
        if (saveFailed.current) void persist().catch(() => {});
    }
    function progress(positionMs: number, durationMs: number, checkpoint: boolean) {
        if (activeSource.current !== id || !session.current?.isCurrent())
            return;
        const back = latest.current.position - positionMs;
        if (back > REPLAY_MS.least && back < REPLAY_MS.most)
            meetings.replayed([Math.round(positionMs), Math.round(latest.current.position)]);
        latest.current = {
            position: positionMs, duration: durationMs
        };
        together.keepUp();
        if (mounted.current) {
            setPosition(positionMs);
            if (checkpoint)
                setAnalysisReload(v => v + 1);
        }
        if (!saveFailed.current && (checkpoint || Date.now() - lastSaved.current > 2000)) {
            lastSaved.current = Date.now();
            void persist(positionMs, durationMs).catch(() => { });
        }
    }
    // Inspection, capture and options save the place without pausing: playback (and a shared room) carries on.
    function checkpoint() {
        void persist().catch(() => {});
    }
    async function pauseAndSave() {
        const point = controller.current?.pauseAndRead();
        if (point) {
            latest.current = {
                position: point.positionMs, duration: point.durationMs
            };
            setPosition(point.positionMs);
        }
        await persist();
    }
    async function changeSource(change: SourceChange, reanalyze = false, from: SettingFailure['from'] = 'settings') {
        if (!host.available || busy) return;
        const owner = focused.current;
        let current = session.current;
        const ownsOperation = () => mounted.current && owner !== null && focused.current === owner && activeSource.current === id;
        const repeated = settingFailure?.change === change;
        setBusy(true);
        if (!repeated) setSettingFailure(null);
        try {
            await pauseAndSave();
            if (!ownsOperation()) return;
            // A pending checkpoint must retain its recovery owner, not offer cancellation.
            setUpdating(true);
            if (reanalyze) {
                await current?.cancel();
                if (!ownsOperation()) return;
                current = host.client.beginSourceSession();
                session.current = current;
                await current.ready;
                if (!ownsOperation() || !current.isCurrent()) return;
                const changed = await change(host.client);
                if (ownsOperation() && current.isCurrent()) {
                    setWindow(changed);
                    setBatch(null);
                    setAnalysisReload(value => value + 1);
                }
            } else {
                const changed = await change(host.client);
                if (ownsOperation() && current?.isCurrent()) setWindow(changed);
            }
            if (ownsOperation() && repeated) {
                setSettingFailure(null);
                retryMoment();
            }
        } catch (cause) {
            const missing = missingLine(cause);
            if (ownsOperation()) setSettingFailure({ ...failure(cause, missing ?? text('watch.settingNotSaved')),
                change: missing ? null : change, reanalyze, from });
        } finally {
            if (ownsOperation()) {
                setUpdating(false);
                setBusy(false);
                // Focus cleanup owns the current replacement too. Re-enter that
                // lifetime only if cancellation invalidated it.
                if (!current?.isCurrent()) setSourceReload(value => value + 1);
            }
        }
    }
    async function cancelOpening() {
        if (!host.available) return;
        const owner = focused.current;
        try { await host.client.cancelSourceOpen(); }
        catch (cause) {
            if (focused.current === owner) setError(failure(cause, text('source.openingNotStopped')));
        } finally {
            if (owner !== null && focused.current === owner) {
                setBusy(false);
                setSourceReload(value => value + 1);
            }
        }
    }
    function applyOffset(value: number) {
        if (!Number.isInteger(value)) {
            setOffsetError(text('watch.offsetNotWhole'));
            return;
        }
        if (Math.abs(value) > offsetLimitMs) {
            setOffsetError(text('watch.offsetTooLarge'));
            setOffsetDraft(String(window?.source.subtitleOffsetMs ?? 0));
            return;
        }
        setOffsetError(null);
        void changeSource(client => client.setSubtitleOffset(id, value), true);
    }
    function alignSubtitle(direction: SubtitleDirection) {
        if (!host.available || !window || busy) return;
        const point = controller.current?.pauseAndRead();
        const command = host.client.prepareSubtitleAlignment(window.source, point?.positionMs ?? latest.current.position, direction);
        // Capture this relative intent once. After an uncertain receipt a repeat reads the saved
        // source first, and never silently chooses the following cue.
        let sent = false;
        void changeSource(async client => {
            if (sent) {
                const saved = await client.sourceWindow(id, latest.current.position);
                if (saved.source.subtitleOffsetRevision !== command.expectedOffsetRevision) return saved;
            }
            sent = true;
            return client.alignSubtitleOffset(command);
        }, true, 'capsule');
    }
    function seekTranscript(positionMs: number) {
        const player = controller.current;
        const previous = player?.pauseAndRead();
        if (!player || !previous || !Number.isFinite(previous.positionMs)
            || !Number.isFinite(previous.durationMs) || previous.durationMs <= 0) return null;
        player.seekTo(positionMs);
        together.publish({ playing: false, positionMs });
        setInspection(null);
        setTranscriptOpen(false);
        return previous.positionMs;
    }
    async function depart(complete: () => void) {
        if (busy || departure.current) return;
        const request = {}; departure.current = request;
        const owner = focused.current;
        const current = session.current;
        const ownsDeparture = () => mounted.current && focused.current === owner
            && activeSource.current === id && departure.current === request;
        let checkpointSaved = false;
        setBusy(true);
        try {
            await pauseAndSave();
            checkpointSaved = true;
            if (!ownsDeparture()) return;
            await current?.cancel();
            if (ownsDeparture()) complete();
        }
        catch (e) {
            if (checkpointSaved && ownsDeparture()) {
                setError(failure(e, text('watch.notClosed')));
                if (current && !current.isCurrent()) setSourceReload(v => v + 1);
            }
        }
        finally {
            if (departure.current === request) {
                if (ownsDeparture()) setBusy(false);
                departure.current = null;
            }
        }
    }
    usePreventRemove(host.available && routeFocused, ({ data }) => {
        void depart(() => navigation.dispatch(data.action));
    });
    useEffect(() => {
        if (busy || !replacement) return;
        setReplacement(null);
        if (focused.current === replacement.owner && activeSource.current === replacement.from) {
            router.replace({ pathname: '/watch', params: { id: replacement.to } });
        }
    }, [busy, replacement, router]);
    async function attach(droppedPath?: string) {
        if (!host.available)
            return;
        setBusy(true);
        setSubtitleError(null);
        let replacing = false;
        try {
            await pauseAndSave();
            const path = droppedPath ?? await host.media.pick(true);
            if (path) {
                replacing = true;
                await session.current?.cancel();
                let w;
                try {
                    w = await host.client.attachSubtitles(id, path);
                }
                finally {
                    await host.media.releasePicked(path);
                }
                setWindow(w);
                setError(previous => previous?.subtitles ? null : previous);
                setBatch(null);
                setAnalysisReload(v => v + 1);
            }
        }
        catch (e) {
            setSubtitleError(failure(e, text('watch.subtitlesRefused')));
        }
        finally {
            if (replacing)
                setSourceReload(v => v + 1);
            setBusy(false);
        }
    }
    useFocusEffect(useCallback(() => {
        if (!host.available || !host.media.subscribeDrop || !window)
            return;
        let active = true;
        let stop: (() => void) | undefined;
        function replaceWith(path: string) {
            if (!host.available || !window) return;
            setBusy(true);
            setError(null);
            const owner = focused.current;
            void (async () => {
                try {
                    await session.current?.cancel();
                    await pauseAndSave();
                    setOpening(true);
                    let opened;
                    try {
                        opened = await host.client.openSource(path, window.source.packageId);
                    } finally {
                        setOpening(false);
                    }
                    // Dispatch after the busy render has cleared, so the
                    // removal guard can admit this operation's own handoff.
                    setReplacement({ from: id, to: opened.source.id, owner });
                }
                catch (e) {
                    setError(failure(e, text('watch.notOpened')));
                    setSourceReload(v => v + 1);
                }
                finally {
                    setBusy(false);
                }
            })();
        }
        host.media.subscribeDrop(paths => {
            if (!active || busy)
                return;
            void host.client.whatIs(paths).then(kind => {
                if (!active) return;
                switch (kind) {
                    case 'subtitles': return void attach(paths[0]);
                    case 'video': return replaceWith(paths[0]);
                    // What belongs elsewhere does not take the film away.
                    case 'document': case 'images': case 'cards': case 'archive': case 'backup': case 'several': case 'unknown':
                        setError({ message: text('watch.dropOne'), detail: null });
                }
            }, (cause: unknown) => { if (active) setError(failure(cause, text('source.notOpened'))); });
        }).then(unsubscribe => {
            if (active)
                stop = unsubscribe;
            else
                unsubscribe();
        }).catch(() => {
            // Without host drag-and-drop the toolbar pickers remain the way to replace files.
        });
        return () => { active = false; stop?.(); };
    }, [host, id, !!window, window?.source.packageId, busy]));
    async function refreshKnowledge() {
        if (!host.available || !window || activeSource.current !== id)
            return;
        const current = session.current;
        const source = window.source;
        const b = await host.client.analyzeSource(id, latest.current.position);
        if (mounted.current && activeSource.current === id && current?.isCurrent() && isAnalysisOf(b, source)) setBatch(b);
    }
    async function changedInspection() {
        if (activeSource.current !== id) return;
        if (inspection?.onChanged) {
            // The transcript owns its current range; do not briefly expose the
            // caption's old classifications if it closes during the refresh.
            setBatch(null);
            try {
                await inspection.onChanged();
                await refreshKnowledge();
            } catch (cause) {
                setBatch(current => current ?? batch);
                throw cause;
            }
            return;
        }
        await refreshKnowledge();
    }
    const inspector = inspection && window && host.available ? (
        <Inspector key={JSON.stringify([inspection.sourceAnchor, inspection.words, inspection.initialItemId])}
            inspection={inspection} packageId={window.source.packageId} client={host.client}
            onBeforeNavigate={pauseAndSave}
            onChanged={changedInspection} onClose={() => { setInspection(null); setReturnedSelection(null); }} />
    ) : null;
    // Over the strip's lower edge, as in the pictures: the band's own padding brings the words back under the strip.
    const overlayTop = insets.top + toolbarHeight + (web && toolbarHeight ? -theme.spacing.small : theme.spacing.small);
    const renderSynchronizationControls = (focusTarget?: () => View | null) => window && synchronizationOpen && window.source.subtitleRevision ? (
        <MediaOverlay variant="synchronization" closeLabel={text('watch.hideSync')}
            backdrop={sidebarInset > 0 ? 'surface' : 'source'}
            focusTarget={focusTarget}
            onClose={() => setSynchronizationOpen(false)}
            controls={<>
                <Button label={text('watch.alignPrevious')} icon="previousCue" iconOnly size="compact" variant="adjust"
                    disabled={busy} onPress={() => alignSubtitle('previous')} />
                <Button ref={offsetTrigger} label={text('watch.offset', { seconds: window.source.subtitleOffsetMs / 1000 })}
                    accessibilityLabel={text('watch.offsetLabel')} accessibilityValue={{ text: read(text('watch.offsetSpoken', { count: window.source.subtitleOffsetMs })) }}
                    size="compact" variant="adjust" onPress={() => {
                        playbackOpener.current = 'offset';
                        setOffsetDraft(String(window.source.subtitleOffsetMs)); setPlaybackOpen(true);
                    }} />
                <Button label={text('watch.alignNext')} icon="nextCue" iconOnly size="compact" variant="adjust"
                    disabled={busy} onPress={() => alignSubtitle('next')} />
            </>}>
        </MediaOverlay>
    ) : null;
    const sourceSynchronization = sidebarInset === 0 ? renderSynchronizationControls(() => moreTrigger.current) : null;
    // Said once, beside the control that caused it: under the capsule, in the options, in the bar's free middle, or
    // where the bar has none, over the film above the subtitle.
    const settingPlace = !settingFailure ? null : settingFailure.from === 'capsule' && synchronizationOpen ? 'capsule'
        : playbackOpen ? 'options' : !settingFailure.change ? null : web && viewport.width - sidebarInset >= roomInBar ? 'bar' : 'film';
    const repeatable = settingFailure?.change;
    const settingNotice = settingFailure ? <FailureNotice testID="playback-preference-error"
        size={settingPlace === 'options' ? 'default' : 'bar'} message={settingFailure.message}>
        {repeatable ? <Button label={text('action.retry')} size="compact" variant="secondary" disabled={busy}
            onPress={() => void changeSource(repeatable, settingFailure.reanalyze, settingFailure.from)} /> : null}
    </FailureNotice> : null;
    const capsuleNotice = settingPlace === 'capsule' ? <Surface role="popover" style={styles.feedback}>{settingNotice}</Surface> : null;
    const nearbyWordsUnavailable = sourceCovered ? text('watch.translatorNeedsRoom')
        : batch ? null : !subtitleRevision ? text('watch.translatorNeedsSubtitles')
        : analysisError ? text('watch.translatorNeedsAnalysis') : text('watch.waitingForAnalysis');
    // A subtitle capture starts from the cue as read, which needs its analysis.
    const captureAnalysisPending = cues.some(cue => !batch?.cues.some(item => item.cue.index === cue.index && item.cue.text === cue.text));
    function openCapture() {
        if (!window) return;
        // The displayed cue, the one the menu state was computed for; never a cue the
        // playhead reached between render and press without its analysis.
        const cue = cues[0];
        const analysis = cue && batch?.cues.find(item => item.cue.index === cue.index && item.cue.text === cue.text);
        if (cue && !analysis) return;
        checkpoint();
        const point = latest.current.position;
        // Snapshot once per opening: the anchor keeps the exact source bytes, the draft the cue as read.
        setCaptureText(cue && analysis ? displayedText(cue.text, analysis.tokens) : '');
        setSubtitleCapture(cue
          ? cueAnchor(window.source, cue, { start: 0, end: new TextEncoder().encode(cue.text).length }, placeIn(window.source, cue, point))
          : { sourceId: id, contentRevision: window.source.mediaRevision, packageId: window.source.packageId,
            packageVersion: window.source.packageVersion, text: '',
            locator: { kind: 'video', subtitleRevision: window.source.subtitleRevision, cueIndex: null,
              selectionStart: 0, selectionEnd: 0, positionMs: Math.round(point),
              subtitleOffsetMs: window.source.subtitleOffsetMs, playbackRate: window.source.playbackRate } });
        setCaptureOpen(true);
    }
    const sourceActions = <>
                    {settingPlace === 'bar' ? settingNotice : null}
                    {web && window ? <Select label={text('watch.rateLabel')}
                      value={String(window.source.playbackRate)} disabled={busy}
                      options={[0.5, 0.75, 1, 1.25, 1.5, 1.75, 2].map(rate => ({ value: String(rate), label: text('watch.rate', { rate }) }))}
                      onValueChange={rate => void changeSource(client => client.setPlaybackRate(id, Number(rate)))} /> : null}
                    {window ? (
                        <Button label={window.source.subtitlePath ? text('watch.replaceSubtitles') : text('watch.openSubtitles')}
                            icon="subtitles" iconOnly size="compact" variant="quiet" disabled={busy} onPress={() => void attach()} />
                    ) : null}
                    {window && host.available ? (
                        <Button label={text('watch.translator')} icon="translatedSubtitles" iconOnly size="compact" variant="quiet"
                            disabled={!!nearbyWordsUnavailable} accessibilityHint={nearbyWordsUnavailable ?? undefined}
                            accessibilityState={{ selected: nearbyWordsOpen && !nearbyWordsUnavailable }}
                            onPress={() => setNearbyWordsOpen(value => !value)} />
                    ) : null}
                    {window && host.available ? <>
                      <Dialog open={captureOpen} title={text('watch.capture')} focusTarget={() => moreTrigger.current}
                        onOpenChange={open => {
                          if (open) setCaptureOpen(true);
                          else if (captureEditor.current) captureEditor.current.requestLeave(() => setCaptureOpen(false));
                          else setCaptureOpen(false);
                        }}>
                        {subtitleCapture ? <MaterialEditor ref={captureEditor} key={JSON.stringify(subtitleCapture)} client={host.client} authoredMedia={host.authoredMedia}
                           initial={{ ...emptyMaterial(subtitleCapture.packageId), phrase: captureText || window.source.title, context: captureText, source: subtitleCapture }} /> : null}
                       </Dialog>
                      <Transcript menuRef={moreTrigger} moreActions={[
                        { id: 'material', label: text('watch.materialOfSource'), onPress: () => {
                          void pauseAndSave().then(() => router.push({ pathname: '../materials', params: { sourceId: id } })).catch(() => {});
                        } },
                        { id: 'capture', label: !cues.length ? text('media.captureFrame') : captureAnalysisPending ? text('watch.captureWaits') : text('watch.captureSubtitle'),
                          disabled: cues.length > 0 && captureAnalysisPending, onPress: openCapture },
                        ...(window.source.subtitleRevision ? [{ id: 'synchronization', label: text('watch.sync'),
                          current: synchronizationOpen, onPress: () => setSynchronizationOpen(value => !value) }] : []),
                        { id: 'together', label: text('together.title'), current: !!together.session && togetherShown,
                          disabled: together.pending === 'create', onPress: () => {
                          setTogetherShown(true);
                          if (!together.session) void together.create(id);
                        } },
                        { id: 'playback', label: text('watch.options'), onPress: () => {
                          playbackOpener.current = 'toolbar';
                          setOffsetDraft(String(window.source.subtitleOffsetMs));
                          setOffsetError(null);
                          checkpoint();
                          setPlaybackOpen(true);
                        } },
                      ]} key={`${id}:${window.source.subtitleRevision}`} client={host.client}
                        source={window.source} open={transcriptOpen} vocabulary={vocabulary} onVocabularyChange={setVocabulary}
                        onFailing={setSidebarFailing} onRetry={retryMoment}
                        analyzingLine={ready && !!subtitleRevision && !sourceCovered && (analysisPending || analyzed !== analysisKey)}
                        floatingControls={sidebarInset > 0 && synchronizationOpen && window.source.subtitleRevision ? focusTarget => <View
                          style={styles.sidebarSynchronization(overlayTop)}>{renderSynchronizationControls(focusTarget)}{capsuleNotice}</View> : undefined}
                        analysis={transcriptBatch} onAnalysis={setTranscriptBatch} onInspect={inspect} hovered={hovered}
                        onOpenChange={value => {
                          setInspection(null); setTranscriptOpen(value);
                          if (value) setPlaybackOpen(false);
                          if (value) void pauseAndSave().catch(() => {});
                          else setTranscriptBatch(null);
                        }}
                        onSeek={seekTranscript}>{transcriptOpen ? inspector : null}</Transcript>
                      <Dialog open={playbackOpen} onOpenChange={setPlaybackOpen} title={text('watch.optionsTitle')}
                         presentation="sidebar" modal={false}
                         focusTarget={() => playbackOpener.current === 'offset' ? offsetTrigger.current : moreTrigger.current}>
                        {!web ? <><Text>{text('watch.rateLine', { rate: window.source.playbackRate })}</Text>
                        <Row>{[0.5, 0.75, 1, 1.25, 1.5, 1.75, 2].map(rate =>
                          <Button key={rate} label={text('watch.rate', { rate })} accessibilityLabel={text('watch.rateOf', { rate })}
                            variant="secondary" disabled={busy}
                            accessibilityState={{ selected: window.source.playbackRate === rate }}
                            onPress={() => void changeSource(client => client.setPlaybackRate(id, rate))} />)}</Row></> : null}
                        <Text>{text('language.ofSource')}</Text>
                        <Select label={text('language.ofSource')} value={window.source.packageId} disabled={busy}
                          options={(languages ?? []).map(item => ({ ...languageOption(item), testID: item.id }))}
                          onValueChange={id => {
                            const item = languages?.find(value => value.id === id);
                            if (item && (window.source.packageId !== item.id || window.source.packageVersion !== item.version)) {
                              if (process.env.EXPO_PUBLIC_MLEARN_METRICS === '1')
                                console.info(`annotation-ui phase=source_language_action timestamp_ms=${Date.now()}`);
                              void changeSource(client => client.setSourceLanguage(window.source.id, item.id), true);
                            }
                          }} />
                        {languageUpdated ? <>
                          <Text variant="caption" muted>{text('reader.languageUpdated')}</Text>
                          <Button label={text('reader.useInstalledLanguage')} variant="secondary" disabled={busy}
                            onPress={() => void changeSource(client => client.setSourceLanguage(id, window.source.packageId), true)} />
                        </> : null}
                        <MediaTracks client={host.client} source={window.source} busy={busy}
                          playerAudioTracks={playerAudioTracks} onChange={changeSource} />
                        {web ? <>
                          <Text>{text('watch.lookUpOn')}</Text>
                          <Select label={text('watch.lookUpOn')} value={window.source.inspectionTrigger} disabled={busy}
                            options={inspectionTriggers}
                            onValueChange={value => {
                              const trigger = inspectionTriggers.find(option => option.value === value);
                              if (trigger) void changeSource(client => client.setInspectionTrigger(id, trigger.value));
                            }} />
                        </> : null}
                        {window.source.subtitleRevision ? <>
                          <Text>{text('watch.sync')}</Text>
                          <Row>
                            <Button label={text('watch.alignPrevious')} icon="previousCue" variant="secondary" disabled={busy}
                              onPress={() => alignSubtitle('previous')} />
                            <Button label={text('watch.alignNext')} icon="nextCue" variant="secondary" disabled={busy}
                              onPress={() => alignSubtitle('next')} />
                          </Row>
                          <TextField testID="subtitle-offset-input" label={text('watch.offsetField')} value={offsetDraft}
                            help={text('watch.offsetHelp')}
                            onChangeText={value => { setOffsetDraft(value); setOffsetError(null); }} maxLength={12} autoCorrect={false} />
                          <Row>
                            <Button label={text('watch.applyOffset')} disabled={busy}
                              onPress={() => applyOffset(offsetDraft.trim() ? Number(offsetDraft) : NaN)} />
                            <Button label={text('watch.resetSync')} variant="secondary" disabled={busy}
                              onPress={() => { setOffsetDraft('0'); applyOffset(0); }} />
                          </Row>
                          {offsetError ? <Text variant="caption" accessibilityRole="alert">{offsetError}</Text> : null}
                          {window.source.subtitleLimitations.length ? <Text variant="caption" muted testID="subtitle-limitations">
                            {text('watch.textOnly', { missing: window.source.subtitleLimitations.map(limitation => limitationNames[limitation]) })}</Text> : null}
                        </> : null}
                        {settingPlace === 'options' ? settingNotice : null}
                      </Dialog>
                    </> : null}
    </>;
    const showNearbyWords = nearbyWordsOpen && batch && window && host.available && !sourceCovered;
    const togetherPanel = togetherShown && host.available && (together.session || together.error) ? <WatchTogetherPanel
        together={together} sourceId={id} copyText={host.copyText} focusTarget={() => moreTrigger.current}
        onHide={() => setTogetherShown(false)} onOpenCopy={() => router.push({ pathname: '/watch' })}
        onGoTo={sourceId => router.replace({ pathname: '/watch', params: { id: sourceId } })} /> : null;
    const overlayInset = showNearbyWords || sourceSynchronization || togetherPanel ? overlayHeight + 8 : 0;
    const nearbyWordsRoom = insets.top + toolbarHeight + stageHeight - overlayTop - nearbyWordsTop
        - subtitleInset - theme.spacing.large - theme.spacing.small - (cues.length ? subtitleHeight : 0)
        - (settingPlace === 'film' ? settingNoticeHeight + theme.spacing.small : 0);
    const title = window ? displayTitle(window.source) : recorded?.title;
    // A video or package that needs replacing is a notice in the top strip, above the picture.
    const reselectVideo = () => {
        const packageId = window?.source.packageId ?? recorded?.packageId;
        router.replace({ pathname: '/watch', params: packageId ? { packageId } : {} });
    };
    const videoNotice = error ? <FailureNotice message={error.message} detail={error.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('watch.retrySource')} variant="secondary" onPress={() => { setError(null); setSourceReload(v => v + 1); }} />
        {error.subtitles
            ? <Button label={text('watch.reselectSubtitles')} variant="secondary" disabled={busy} onPress={() => void attach()} />
            : <Button label={text('watch.reselectVideo')} variant="secondary" disabled={busy} onPress={reselectVideo} />}
    </FailureNotice> : null;
    const analysisNotice = !window || !analysisError ? null : packageMissing
        ? <FailureNotice testID="watch-package-missing" message={text('watch.packageMissing')} detail={analysisError.detail}>
            <Button label={text('language.getPackages')} variant="secondary" onPress={() => {
                void pauseAndSave().catch(() => {}).then(() => router.push({ pathname: '/settings', params: { section: 'languages' } }));
            }} />
        </FailureNotice>
        : languageUpdated ? <FailureNotice message={text('reader.languageUpdated')} detail={analysisError.detail}>
            <Button label={text('reader.useInstalledLanguage')} variant="secondary" disabled={busy}
                onPress={() => void changeSource(client => client.setSourceLanguage(id, window.source.packageId), true)} />
            <Button label={text('action.retry')} accessibilityLabel={text('watch.retryAnalysis')} variant="secondary" onPress={() => setAnalysisReload(v => v + 1)} />
        </FailureNotice> : null;
    // One outage fails every read and save of the moment at once: the first failure speaks for all of them, its Retry
    // repeats them all, and it floats with the playback status so the picture and subtitle never move.
    const readError = momentError ?? (analysisNotice ? null : analysisError);
    const momentFailure = settingFailure?.change || sidebarFailing ? null : readError ?? saveError;
    const subtitleHidden = sourceCovered || (!web && !!inspection);
    // On touch screens the way back leads the player's capsule, and a strip without anything in it takes no height.
    const homeInStrip = !(capsule && window && host.available);
    const stripUsed = homeInStrip || !web || opening || updating || !!returnedSelection
        || !!window && !!error || !!subtitleError || !!analysisNotice;
    const statusShown = !window?.source.subtitlePath || (analysisPending && !batch && !sourceCovered) || !!momentFailure;
    return (
        <LanguageScope packageId={window?.source.packageId}>
        <Surface role="stage" style={[styles.screen(insets.top, insets.bottom), { paddingRight: sidebarInset }]}>
            <Surface role="stage" testID="watch-toolbar" style={[styles.toolbar, stripUsed ? { paddingLeft: Math.max(16, windowControls) } : styles.emptyToolbar]}
                onLayout={event => setToolbarHeight(event.nativeEvent.layout.height)}>
                <Row>
                    {homeInStrip ? <Button label={text('place.home')} icon="arrowLeft" size="compact" variant="secondary" recessive tooltip={title}
                        disabled={busy} onPress={() => router.dismissTo('/')} /> : null}
                    {(opening || updating) && host.available ? (
                        <Button label={opening ? text('source.cancelOpening') : text('watch.cancelUpdate')} variant="secondary" size="compact"
                            onPress={() => {
                                if (opening) void cancelOpening();
                                else setSourceReload(value => value + 1);
                            }} />
                    ) : null}
                    {returnedSelection ? <Text testID="returned-source-selection" variant="caption" selectable>
                        {returnedSelection.locator.cueIndex === null
                            ? text('watch.returnedFrame', { seconds: returnedSelection.locator.positionMs / 1000 })
                            : text('watch.returnedSelection', { words: new TextDecoder().decode(new TextEncoder().encode(returnedSelection.text)
                                .slice(returnedSelection.locator.selectionStart, returnedSelection.locator.selectionEnd)) })}
                    </Text> : null}
                    {returnedSelection ? <Button label={text('watch.clearReturned')} variant="secondary" size="compact"
                        onPress={() => { setReturnedSelection(null); setInspection(null); }} /> : null}
                    {!web ? sourceActions : null}
                </Row>
                {window ? videoNotice : null}
                {subtitleError ? <FailureNotice message={subtitleError.message} detail={subtitleError.detail}>
                    <Button label={text('watch.reselectSubtitles')} variant="secondary" disabled={busy} onPress={() => void attach()} />
                </FailureNotice> : null}
                {analysisNotice}
                <WritingNotice />
            </Surface>
            {showNearbyWords || sourceSynchronization || togetherPanel ? <View testID="watch-source-overlays"
                onLayout={event => setOverlayHeight(event.nativeEvent.layout.height)}
                style={[styles.overlays(viewport.width - sidebarInset < 720),
                     { top: overlayTop, right: sidebarInset + 10 }]}>
            {showNearbyWords && batch ? <View style={styles.nearbyWords} onLayout={event => setNearbyWordsTop(event.nativeEvent.layout.y)}>
                <NearbyWords key={JSON.stringify([id, batch.subtitleRevision, batch.packageId, batch.packageVersion, batch.packageRevision])}
                     client={host.client} batch={batch} ready={analyzed === analysisKey && !analysisPending} room={nearbyWordsRoom}
                     source={window.source} cueKey={cueKey} focusFallback={moreTrigger}
                     onClose={() => setNearbyWordsOpen(false)} onInspect={value => {
                        checkpoint();
                        inspect(value);
                     }} onShown={setMeanings} />
            </View> : null}
            {sourceSynchronization ? <View style={styles.synchronization(viewport.width - sidebarInset < 720)}>
              {sourceSynchronization}
              {capsuleNotice}
            </View> : null}
            {togetherPanel ? <View style={styles.synchronization(viewport.width - sidebarInset < 720)}>
              {togetherPanel}
            </View> : null}
            </View> : null}
            {window && host.available && MediaPlayer ? <>
                <Surface role="stage" style={styles.stage} onLayout={event => setStageHeight(event.nativeEvent.layout.height)}>
                    <MediaPlayer key={window.source.id} uri={host.media.uri(window.source)} centred={sidebarInset > 0}
                        controls={web ? sourceActions : undefined}
                        leading={capsule ? <Button label={text('place.home')} icon="home" iconOnly variant="capsule" size="compact" tooltip={title}
                            disabled={busy} onPress={() => router.dismissTo('/')} /> : undefined}
                        initialPositionMs={window.source.positionMs} playbackRate={window.source.playbackRate}
                        audioTrack={window.source.audioTrack} onAudioTracks={setPlayerAudioTracks} onAudible={setAudible}
                        onUserPlayback={together.publish}
                        onController={value => {
                            controller.current = value;
                            setSubtitleInset(value.subtitleBottomInset);
                            together.keepUp();
                        }}
                        onProgress={progress} onError={(message, detail) => setError(failure(detail, message))} />
                    <StillWhilePressed>{cues.length ? <View pointerEvents={subtitleHidden ? 'none' : 'box-none'} aria-hidden={subtitleHidden}
                        style={[styles.subtitle(overlayInset, subtitleInset), subtitleHidden && styles.hidden]}>
                      <ScrollView testID="subtitle-window" accessibilityLabel={read(text('source.subtitles'))}
                        style={styles.subtitleScroll}
                        onContentSizeChange={(_, height) => setSubtitleHeight(height)}
                        contentContainerStyle={styles.subtitleContent}
                        keyboardShouldPersistTaps="handled">
                        {cues.map(cue => {
                            const analysis = batch?.subtitleRevision === window.source.subtitleRevision
                                ? batch.cues.find(a => a.cue.index === cue.index) : null;
                            return (
                                <View key={JSON.stringify([window.source.id, window.source.subtitleRevision, window.source.packageId, window.source.packageVersion, cue.index])}
                                    ref={returnedSelection?.locator.cueIndex === cue.index ? returnedCue : undefined}
                                    focusable={returnedSelection?.locator.cueIndex === cue.index} style={styles.cue}>
                                <AnnotatedText rawText={cue.text} analysis={analysis ?? null}
                                    annotations={batch?.annotations ?? []}
                                    inspectionMode={window.source.inspectionTrigger}
                                    onInspect={(token, anchor) => {
                                        checkpoint();
                                        inspect({ ...cueHelp(token, filmHelp), sourceForm: token.displayText ?? token.text, context: displayedText(cue.text, analysis?.tokens ?? []), words: candidatesOf(token), anchor,
                                            sourceAnchor: cueAnchor(window.source, cue, token, placeIn(window.source, cue, latest.current.position)),
                                            packageRevision: batch?.packageRevision });
                                    }} />
                                </View>
                            );
                        })}
                      </ScrollView>
                    </View> : null}</StillWhilePressed>
                    {settingPlace === 'film' ? <Surface role="popover" onLayout={event => setSettingNoticeHeight(event.nativeEvent.layout.height)}
                        style={[styles.feedback, styles.settingNotice(subtitleInset + theme.spacing.small
                            + (cues.length ? theme.spacing.large - theme.spacing.small + subtitleHeight : 0))]}>{settingNotice}</Surface> : null}
                </Surface>
                {statusShown ? <Surface role="popover" pointerEvents="box-none"
                    style={[styles.status(sidebarInset), { top: insets.top + toolbarHeight + 8 + overlayInset }, styles.feedback]}>
                    {!window.source.subtitlePath ? <Text>{text('watch.noSubtitles')}</Text> : null}
                    {analysisPending && !batch && !sourceCovered ? <Text accessibilityLiveRegion="polite">{text('watch.analyzing')}</Text> : null}
                    {momentFailure ? <FailureNotice message={momentFailure.message} detail={momentFailure.detail}>
                        {isFinal(momentFailure) ? null : <Button label={text('action.retry')} accessibilityLabel={readError ? undefined : text('watch.retryPlace')} variant="secondary" onPress={retryMoment} />}
                    </FailureNotice> : null}
                </Surface> : null}
                {!transcriptOpen ? inspector : null}
            </> : error ? <Surface role="stage" style={styles.unopened}>
                <Surface role="popover" style={[styles.feedback, styles.unopenedNotice]}>
                    {title ? <Text testID="watch-source-title" variant="mediaTitle" accessibilityRole="header">{title}</Text> : null}
                    {videoNotice}
                </Surface>
            </Surface> : <Surface role="popover" style={[styles.status(0), styles.feedback, { top: insets.top + toolbarHeight + 8 }]}>
                <Text accessibilityLiveRegion="polite">{text('source.opening')}</Text>
            </Surface>}
        </Surface></LanguageScope>
    );
}
const styles = StyleSheet.create(theme => ({
    cue: { alignSelf: 'stretch' },
    overlays: (compact: boolean) => ({
        position: 'absolute', zIndex: 2, left: theme.spacing.comfortable / 2,
        flexDirection: compact ? 'column-reverse' : 'row', gap: theme.spacing.small,
        justifyContent: compact ? 'flex-start' : 'flex-end',
        alignItems: compact ? 'stretch' : 'flex-start',
    }),
    nearbyWords: { flexGrow: 1, flexShrink: 1, minWidth: 0, maxWidth: '100%' },
    synchronization: (compact: boolean) => ({
        alignSelf: compact ? 'flex-end' : 'flex-start', flexShrink: 0, maxWidth: '100%',
        alignItems: 'flex-end', gap: theme.spacing.small,
    }),
    sidebarSynchronization: (top: number) => ({
        position: 'absolute', top, right: 10, maxWidth: '100%', alignItems: 'flex-end', gap: theme.spacing.small,
    }),
    settingNotice: (bottom: number) => ({ position: 'absolute', right: theme.spacing.medium, bottom }),
    // Laid out for its place, but neither seen, reached nor read out.
    hidden: { opacity: 0, _web: { visibility: 'hidden' } },
    screen: (top: number, bottom: number) => ({
        flex: 1, paddingTop: top, paddingBottom: bottom
    }), toolbar: {
        zIndex: 2,
        paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.small, gap: theme.spacing.small,
    }, emptyToolbar: {
        paddingVertical: 0
    }, stage: {
        flex: 1, minHeight: 240
    }, unopened: {
        flex: 1, padding: theme.spacing.medium, alignItems: 'center', justifyContent: 'center'
    }, unopenedNotice: {
        width: '100%', maxWidth: 480, gap: theme.spacing.compact
    }, subtitle: (overlayInset: number, controlsHeight: number) => ({
        position: 'absolute', left: theme.spacing.comfortable, right: theme.spacing.comfortable,
        top: overlayInset + theme.spacing.small, bottom: controlsHeight + theme.spacing.large - theme.spacing.small,
        alignItems: 'center', justifyContent: 'flex-end', overflow: 'hidden'
    }), subtitleScroll: {
        width: '100%', maxHeight: '100%', flexGrow: 0, flexShrink: 1
    }, subtitleContent: {
        // Readings stand a little above their line and a word's focus ring outside it; the scroll area would cut them off.
        alignItems: 'center', gap: theme.spacing.small, paddingVertical: theme.spacing.small
    }, status: (sidebarInset: number) => ({
        position: 'absolute', left: theme.spacing.medium, right: sidebarInset + theme.spacing.medium, gap: theme.spacing.small
    }), feedback: {
        padding: theme.spacing.compact
    }
}));
