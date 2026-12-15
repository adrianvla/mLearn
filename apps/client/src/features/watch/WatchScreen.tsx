import { TextColoringScope } from '../linguistic';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Platform, ScrollView, View, useWindowDimensions } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useNavigation, useRouter } from 'expo-router';
import { useIsFocused, usePreventRemove } from 'expo-router/react-navigation';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { AppShell, Row } from '@mlearn/ui/layout';
import { Dialog, dialogSidebarBreakpoint, dialogSidebarWidth } from '@mlearn/ui/dialog';
import { TextField } from '@mlearn/ui/text-field';
import { Select } from '@mlearn/ui/select';
import { useFormFactor } from '@mlearn/ui/form-factor';
import type { TextBounds } from '@mlearn/ui/inline-word';
import type { SourceWindow, SourceAnchor, AnalysisBatch, PluginSummary, SubtitleDirection, SubtitleLimitation } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { useRuntime, useWindowControlsWidth } from '../../bootstrap/RuntimeProvider';
import { MediaSurface } from '../../bootstrap/MediaSurface';
import { MediaTracks } from './MediaTracks';
import { AnnotatedText } from '../annotated-text';
import { Inspector, type Inspection } from '../inspector';
import { Transcript } from './Transcript';
import { LiveWordCards } from './LiveWordCards';
import { MediaOverlay } from '@mlearn/ui/media-overlay';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { cueAnchor, displayedText, emptyMaterial, MaterialEditor, type MaterialEditorHandle } from '../material';
import { SourceEntryScreen } from '../source-entry';
import { useWatchTogether, WatchTogetherPanel, type PlaybackState } from '../watch-together';
type VideoSelection = SourceAnchor & {
    readonly locator: Extract<SourceAnchor['locator'], { kind: 'video' }>;
};
const limitationNames: Record<SubtitleLimitation, string> = { styling: 'styling', positioning: 'positioning', effects: 'effects' };
/** The top bar names the source, never its file: a title that is only the file name loses its extension. */
function displayTitle(source: SourceWindow['source']) {
    const file = source.mediaPath.split(/[\\/]/).pop() ?? '';
    const extension = file.lastIndexOf('.');
    return source.title === file && extension > 0 ? file.slice(0, extension) : source.title;
}
function listLimitations(values: readonly SubtitleLimitation[]) {
  const names = values.map(value => limitationNames[value]);
  return names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}` : names[0];
}

export function WatchScreen() {
    const host = useRuntime();
    const router = useRouter();
    const params = useLocalSearchParams<{ id?: string; packageId?: string; materialId?: string; proposalId?: string; reviewSessionId?: string; reviewEncounterId?: string }>();
    if (!params.id && !params.materialId && !params.proposalId && !params.reviewSessionId && !params.reviewEncounterId)
        return <SourceEntryScreen kind="video" preferredPackage={typeof params.packageId === 'string' ? params.packageId : undefined} />;
    if (!host.available) return <AppShell header={<Row>
        <Button label="Home" icon="arrowLeft" size="compact" variant="secondary" onPress={() => router.dismissTo('/')} />
        <Text variant="heading" accessibilityRole="header">Watch</Text>
    </Row>}><Text accessibilityRole="alert">{host.reason}</Text></AppShell>;
    return <WatchWorkspace />;
}
function WatchWorkspace() {
    const host = useRuntime();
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
    const capsule = Platform.OS === 'web' && formFactor !== 'desktop';
    const [subtitleInset, setSubtitleInset] = useState(128);
    const [subtitleHeight, setSubtitleHeight] = useState(0);
    const [toolbarHeight, setToolbarHeight] = useState(64);
    const [overlayHeight, setOverlayHeight] = useState(0);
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
    const withRegion = (value: Inspection): Inspection => ({ ...value, anchor: { ...value.anchor, region: { x: 0, width: viewport.width - sidebarInset } } });
    function inspect(value: Inspection) {
        setInspection(withRegion(value));
        setHovered(previous => value.targets.every(target => previous.has(target)) ? previous
            : new Set([...previous, ...value.targets]));
    }
    const [returnedSelection, setReturnedSelection] = useState<VideoSelection | null>(null);
    const returnedCue = useRef<View>(null);
    const restoredInspection = useRef<SourceAnchor | null>(null);
    const selectedSource = useRef(returnedSelection);
    selectedSource.current = returnedSelection;
    const [error, setError] = useState<Failure | null>(null);
    const [analysisError, setAnalysisError] = useState<Failure | null>(null);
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
    const sidebarInset = transcriptOpen && Platform.OS === 'web' && viewport.width >= dialogSidebarBreakpoint ? dialogSidebarWidth : 0;
    const sourceCovered = transcriptOpen && (!vocabulary || sidebarInset === 0);
    const [playbackOpen, setPlaybackOpen] = useState(false);
    const [synchronizationOpen, setSynchronizationOpen] = useState(false);
    const [liveWordsOpen, setLiveWordsOpen] = useState(false);
    const [captureOpen, setCaptureOpen] = useState(false);
    const captureEditor = useRef<MaterialEditorHandle>(null);
    const [subtitleCapture, setSubtitleCapture] = useState<SourceAnchor | null>(null);
    const [captureText, setCaptureText] = useState('');
    // The golden player bar keeps one menu; capture, translator, sync and playback live in it.
    const moreTrigger = useRef<View>(null);
    const offsetTrigger = useRef<View>(null);
    const playbackOpener = useRef<'toolbar' | 'offset'>('toolbar');
    const [offsetDraft, setOffsetDraft] = useState('0');
    const [playbackError, setPlaybackError] = useState<Failure | null>(null);
    const [languages, setLanguages] = useState<PluginSummary[]>([]);
    const languageUpdated = !!window && languages.some(plugin => plugin.id === window.source.packageId && plugin.version !== window.source.packageVersion);
    const [sourceReload, setSourceReload] = useState(0);
    const [analysisReload, setAnalysisReload] = useState(0);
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
        if (!token?.targets.length) return;
        const current = session.current;
        const measure = (publish: (bounds: TextBounds) => void) => node.measureInWindow((x, y, width, height) => {
            if (selectedSource.current === returnedSelection && current?.isCurrent() && returnedCue.current === node) publish({ x, y, width, height });
        });
        measure(bounds => {
            restoredInspection.current = returnedSelection;
            setInspection(withRegion({ sourceForm: token.displayText ?? token.text, context: displayedText(returnedSelection.text, cue?.tokens ?? []), targets: token.targets,
                packageRevision: batch.packageRevision, sourceAnchor: returnedSelection,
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
        follow: state => controller.current?.follow(state) ?? Promise.resolve(true),
    } : null);
    useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
    useEffect(() => {
        // A failed analysis may only mean an updated package is installed; that recovery needs the list.
        if (!host.available || !playbackOpen && !analysisError) return;
        let active = true;
        void host.client.snapshot().then(snapshot => {
            if (active) setLanguages(snapshot.installedPlugins.filter(plugin => plugin.capabilities.includes('text.analyze.v1')));
        }).catch((cause: unknown) => {
            if (active) setPlaybackError(failure(cause, 'Playback settings couldn’t be loaded.'));
        });
        return () => { active = false; };
    }, [host, playbackOpen, analysisError]);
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
        setInspection(null);
        setReturnedSelection(null);
        setTranscriptOpen(false);
        setTranscriptBatch(null);
        setPlaybackOpen(false);
        setSynchronizationOpen(false);
        setLiveWordsOpen(false);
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
                setError(failure(e, 'This video couldn’t be opened.'));
        });
        return () => {
            active = false;
            departure.current = null;
            setLiveWordsOpen(false);
            if (focused.current === owner) focused.current = null;
            const owned = session.current;
            void owned?.cancel().catch(e => {
                if (mounted.current && session.current === owned)
                    setError(failure(e, 'This video didn’t close cleanly. Open it again.'));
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
    useEffect(() => {
        if (!host.available || !ready || !window || !subtitleRevision || sourceCovered)
            return;
        let active = true;
        const current = session.current;
        const source = window.source;
        void host.client.sourceWindow(id, latest.current.position).then(w => {
            if (active && current?.isCurrent() && w.source.id === source.id &&
                w.source.subtitleRevision === source.subtitleRevision &&
                w.source.packageId === source.packageId && w.source.packageVersion === source.packageVersion)
                setWindow(w);
        }).catch(e => {
            if (active && current?.isCurrent() && e.code !== 'cancelled')
                setError(failure(e, 'Subtitles for this moment couldn’t be loaded.'));
        });
        return () => { active = false; };
    }, [host, id, ready, subtitleRevision, subtitleOffset, packageId, packageVersion, bucket, cueKey, sourceReload, sourceCovered]);
    useEffect(() => {
        if (!host.available || !ready || !window || !subtitleRevision || sourceCovered)
            return;
        let active = true;
        const current = session.current;
        const source = window.source;
        setAnalysisPending(true);
        analysisStarted.current = performance.now();
        void host.client.analyzeSource(id, latest.current.position, { waitForGuest: true }).then(b => {
            if (active && current?.isCurrent() && b.sourceId === source.id &&
                b.subtitleRevision === source.subtitleRevision &&
                b.packageId === source.packageId && b.packageVersion === source.packageVersion) {
                setBatch(b);
                setAnalysisError(null);
            }
        }).catch(e => {
            if (active && current?.isCurrent() && e.code !== 'cancelled') {
                setBatch(null);
                setAnalysisError(failure(e, 'Words in these subtitles couldn’t be analyzed.'));
            }
        }).finally(() => { if (active) setAnalysisPending(false); });
        return () => { active = false; setAnalysisPending(false); };
    }, [host, id, ready, subtitleRevision, subtitleOffset, packageId, packageVersion, bucket, cueKey, analysisReload, sourceReload, sourceCovered]);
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
                setSaveError(failure(e, 'Your place in this video wasn’t saved.'));
            throw e;
        }
    }
    function progress(positionMs: number, durationMs: number, checkpoint: boolean) {
        if (activeSource.current !== id || !session.current?.isCurrent())
            return;
        latest.current = {
            position: positionMs, duration: durationMs
        };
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
    async function changeSource(operation: (client: RuntimeClient) => Promise<SourceWindow>, reanalyze = false) {
        if (!host.available || busy) return;
        const owner = focused.current;
        let current = session.current;
        const ownsOperation = () => mounted.current && owner !== null && focused.current === owner && activeSource.current === id;
        setBusy(true);
        setPlaybackError(null);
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
                const changed = await operation(host.client);
                if (ownsOperation() && current.isCurrent()) {
                    setWindow(changed);
                    setBatch(null);
                    setAnalysisReload(value => value + 1);
                }
            } else {
                const changed = await operation(host.client);
                if (ownsOperation() && current?.isCurrent()) setWindow(changed);
            }
        } catch (cause) {
            if (ownsOperation()) setPlaybackError(failure(cause, 'This playback setting wasn’t saved.'));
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
            if (focused.current === owner) setError(failure(cause, 'Opening couldn’t be stopped.'));
        } finally {
            if (owner !== null && focused.current === owner) {
                setBusy(false);
                setSourceReload(value => value + 1);
            }
        }
    }
    function applyOffset(value: number) {
        if (!Number.isInteger(value)) {
            setPlaybackError({ message: 'Enter a whole number of milliseconds.', detail: null });
            return;
        }
        void changeSource(client => client.setSubtitleOffset(id, value), true);
    }
    function alignSubtitle(direction: SubtitleDirection) {
        if (!host.available || !window || busy) return;
        const point = controller.current?.pauseAndRead();
        const command = host.client.prepareSubtitleAlignment(window.source, point?.positionMs ?? latest.current.position, direction);
        // Capture this relative intent once. An uncertain receipt is recovered by
        // reading the saved source, never by silently choosing the following cue.
        void changeSource(client => client.alignSubtitleOffset(command), true);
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
                setError(failure(e, 'This video couldn’t be closed. Try again.'));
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
        setError(null);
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
                setBatch(null);
                setAnalysisReload(v => v + 1);
            }
        }
        catch (e) {
            setError(failure(e, 'These subtitles couldn’t be used.'));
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
        host.media.subscribeDrop(paths => {
            if (!active || busy)
                return;
            if (paths.length !== 1) {
                setError({ message: 'Drop one video or subtitle file at a time.', detail: null });
                return;
            }
            const path = paths[0];
            if (/\.(srt|vtt|ass|ssa)$/i.test(path)) {
                void attach(path);
                return;
            }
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
                    setError(failure(e, 'This video couldn’t be opened.'));
                    setSourceReload(v => v + 1);
                }
                finally {
                    setBusy(false);
                }
            })();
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
        const b = await host.client.analyzeSource(id, latest.current.position, { waitForGuest: true });
        if (mounted.current && activeSource.current === id && current?.isCurrent() && b.sourceId === source.id &&
            b.subtitleRevision === source.subtitleRevision &&
            b.packageId === source.packageId && b.packageVersion === source.packageVersion)
            setBatch(b);
    }
    async function changedInspection() {
        if (activeSource.current !== id) return;
        if (inspection?.onChanged) {
            // The transcript owns its current range; do not briefly expose the
            // caption's old classifications if it closes during the refresh.
            setBatch(null);
            await inspection.onChanged();
        }
        await refreshKnowledge();
    }
    const inspector = inspection && window && host.available ? (
        <Inspector key={JSON.stringify([inspection.sourceAnchor, inspection.targets, inspection.initialTargetId])}
            inspection={inspection} packageId={window.source.packageId} client={host.client}
            onBeforeNavigate={pauseAndSave}
            onChanged={changedInspection} onClose={() => { setInspection(null); setReturnedSelection(null); }} />
    ) : null;
    const overlayTop = insets.top + toolbarHeight + (Platform.OS === 'web' ? -2 : 8);
    const renderSynchronizationControls = (focusTarget?: () => View | null) => window && synchronizationOpen && window.source.subtitleRevision ? (
        <MediaOverlay variant="synchronization" closeLabel="Hide synchronization"
            backdrop={sidebarInset > 0 ? 'surface' : 'source'}
            focusTarget={focusTarget}
            onClose={() => setSynchronizationOpen(false)}
            controls={<>
                <Button label="Align previous subtitle" icon="previousCue" iconOnly size="compact" variant="mediaSync"
                    disabled={busy} onPress={() => alignSubtitle('previous')} />
                <Button ref={offsetTrigger} label={(window.source.subtitleOffsetMs / 1000).toFixed(2)}
                    accessibilityLabel="Subtitle offset" accessibilityValue={{ text: `${window.source.subtitleOffsetMs} milliseconds` }}
                    size="compact" variant="mediaSync" onPress={() => {
                        playbackOpener.current = 'offset';
                        setOffsetDraft(String(window.source.subtitleOffsetMs)); setPlaybackOpen(true);
                    }} />
                <Button label="Align next subtitle" icon="nextCue" iconOnly size="compact" variant="mediaSync"
                    disabled={busy} onPress={() => alignSubtitle('next')} />
            </>}>
            {playbackError ? <><Text tone="media" variant="caption" accessibilityRole="alert">{playbackError.message}</Text>
                <Button label="Refresh synchronization" size="compact" variant="media" disabled={busy}
                    onPress={() => void changeSource(client => client.sourceWindow(id, latest.current.position))} /></> : null}
        </MediaOverlay>
    ) : null;
    const sourceSynchronization = sidebarInset === 0 ? renderSynchronizationControls(() => moreTrigger.current) : null;
    const liveWordsUnavailable = sourceCovered ? 'Close the sidebar to use the live word translator.'
        : batch ? null : !subtitleRevision ? 'Add subtitles to translate words.'
        : analysisError ? 'Retry subtitle analysis to translate words.' : 'Waiting for subtitle analysis…';
    // A subtitle capture starts from the cue as read, which needs its analysis.
    const captureAnalysisPending = cues.some(cue => !batch?.cues.some(item => item.cue.index === cue.index && item.cue.text === cue.text));
    function openCapture() {
        if (!window) return;
        // The displayed cue, the one the menu state was computed for; never a cue the
        // playhead reached between render and press without its analysis.
        const cue = cues[0];
        const analysis = cue && batch?.cues.find(item => item.cue.index === cue.index && item.cue.text === cue.text);
        if (cue && !analysis) return;
        void pauseAndSave().catch(() => {});
        const point = latest.current.position;
        // Snapshot once per opening: the anchor keeps the exact source bytes, the draft the cue as read.
        setCaptureText(cue && analysis ? displayedText(cue.text, analysis.tokens) : '');
        // The anchor time must lie inside the captured cue even if playback crossed its end.
        const clock = point + window.source.subtitleOffsetMs;
        const cuePoint = cue && (clock < cue.startMs || clock >= cue.endMs)
            ? Math.max(0, cue.startMs - window.source.subtitleOffsetMs) : point;
        setSubtitleCapture(cue
          ? cueAnchor(window.source, cue, { start: 0, end: new TextEncoder().encode(cue.text).length }, cuePoint)
          : { sourceId: id, contentRevision: window.source.mediaRevision, packageId: window.source.packageId,
            packageVersion: window.source.packageVersion, text: '',
            locator: { kind: 'video', subtitleRevision: window.source.subtitleRevision, cueIndex: null,
              selectionStart: 0, selectionEnd: 0, positionMs: Math.round(point),
              subtitleOffsetMs: window.source.subtitleOffsetMs, playbackRate: window.source.playbackRate } });
        setCaptureOpen(true);
    }
    const sourceActions = <>
                    {Platform.OS === 'web' && window ? <Select label="Playback rate" variant="media"
                      value={String(window.source.playbackRate)} disabled={busy}
                      options={[0.5, 0.75, 1, 1.25, 1.5, 1.75, 2].map(rate => ({ value: String(rate), label: `${rate}×` }))}
                      onValueChange={rate => void changeSource(client => client.setPlaybackRate(id, Number(rate)))} /> : null}
                    {Platform.OS === 'web' && playbackError && !playbackOpen ? <View style={styles.preferenceFeedback}>
                      <Text testID="playback-preference-error" accessibilityRole="alert" variant="caption" tone="media">{playbackError.message}</Text>
                    </View> : null}
                    {window ? (
                        <Button label={window.source.subtitlePath ? 'Replace subtitles' : 'Open subtitles'}
                            icon="subtitles" iconOnly size="compact" variant="media" recessive disabled={busy} onPress={() => void attach()} />
                    ) : null}
                    {window && host.available ? <>
                      <Dialog open={captureOpen} title="Capture source" focusTarget={() => moreTrigger.current}
                        onOpenChange={open => {
                          if (open) setCaptureOpen(true);
                          else if (captureEditor.current) captureEditor.current.requestLeave(() => setCaptureOpen(false));
                          else setCaptureOpen(false);
                        }}>
                        {subtitleCapture ? <MaterialEditor ref={captureEditor} key={JSON.stringify(subtitleCapture)} client={host.client} authoredMedia={host.authoredMedia}
                           initial={{ ...emptyMaterial(subtitleCapture.packageId), phrase: captureText || window.source.title, context: captureText, source: subtitleCapture }} /> : null}
                       </Dialog>
                      <Transcript menuRef={moreTrigger} moreActions={[
                        { id: 'material', label: 'Material from this source', onPress: () => {
                          void pauseAndSave().then(() => router.push({ pathname: '../materials', params: { sourceId: id } })).catch(() => {});
                        } },
                        { id: 'capture', label: !cues.length ? 'Capture frame' : captureAnalysisPending ? 'Capture subtitle · Waiting for subtitle analysis…' : 'Capture subtitle',
                          disabled: cues.length > 0 && captureAnalysisPending, onPress: openCapture },
                        { id: 'live-words', label: liveWordsUnavailable ? `Live word translator · ${liveWordsUnavailable}` : 'Live word translator',
                          current: liveWordsOpen && !liveWordsUnavailable, disabled: !!liveWordsUnavailable,
                          onPress: () => setLiveWordsOpen(value => !value) },
                        ...(window.source.subtitleRevision ? [{ id: 'synchronization', label: 'Subtitle synchronization',
                          current: synchronizationOpen, onPress: () => setSynchronizationOpen(value => !value) }] : []),
                        { id: 'together', label: 'Watch together', current: !!together.session && togetherShown,
                          disabled: together.pending === 'create', onPress: () => {
                          setTogetherShown(true);
                          if (!together.session) void together.create(id);
                        } },
                        { id: 'playback', label: 'Playback options', onPress: () => {
                          playbackOpener.current = 'toolbar';
                          setOffsetDraft(String(window.source.subtitleOffsetMs));
                          setPlaybackError(null);
                          void pauseAndSave().catch(() => {});
                          setPlaybackOpen(true);
                        } },
                      ]} key={`${id}:${window.source.subtitleRevision}`} client={host.client}
                        source={window.source} open={transcriptOpen} vocabulary={vocabulary} onVocabularyChange={setVocabulary}
                        floatingControls={sidebarInset > 0 && synchronizationOpen && window.source.subtitleRevision ? focusTarget => <View
                          style={styles.sidebarSynchronization(overlayTop)}>{renderSynchronizationControls(focusTarget)}</View> : undefined}
                        analysis={transcriptBatch} onAnalysis={setTranscriptBatch} onInspect={inspect} hovered={hovered}
                        onOpenChange={value => {
                          setInspection(null); setTranscriptOpen(value);
                          if (value) void pauseAndSave().catch(() => {});
                          else setTranscriptBatch(null);
                        }}
                        onSeek={seekTranscript}>{transcriptOpen ? inspector : null}</Transcript>
                      <Dialog open={playbackOpen} onOpenChange={setPlaybackOpen} title="Playback and subtitles"
                         focusTarget={() => playbackOpener.current === 'offset' ? offsetTrigger.current : moreTrigger.current}>
                        {Platform.OS !== 'web' ? <><Text>Playback rate · {window.source.playbackRate}×</Text>
                        <Row>{[0.5, 0.75, 1, 1.25, 1.5, 1.75, 2].map(rate =>
                          <Button key={rate} label={`${rate}×`} accessibilityLabel={`Playback rate ${rate}`}
                            variant="secondary" disabled={busy}
                            accessibilityState={{ selected: window.source.playbackRate === rate }}
                            onPress={() => void changeSource(client => client.setPlaybackRate(id, rate))} />)}</Row></> : null}
                        <Text>Source language</Text>
                        <Select label="Source language" value={window.source.packageId} disabled={busy}
                          options={languages.map(plugin => ({ value: plugin.id, label: plugin.displayName ?? plugin.id, testID: plugin.id }))}
                          onValueChange={id => {
                            const plugin = languages.find(value => value.id === id);
                            if (plugin && (window.source.packageId !== plugin.id || window.source.packageVersion !== plugin.version)) {
                              if (process.env.EXPO_PUBLIC_MLEARN_METRICS === '1')
                                console.info(`annotation-ui phase=source_language_action timestamp_ms=${Date.now()}`);
                              void changeSource(client => client.setSourceLanguage(window.source.id, plugin.id), true);
                            }
                          }} />
                        {languageUpdated ? <>
                          <Text variant="caption" muted>Another version of this language package is installed.</Text>
                          <Button label="Use installed language version" variant="secondary" disabled={busy}
                            onPress={() => void changeSource(client => client.setSourceLanguage(id, window.source.packageId), true)} />
                        </> : null}
                        <MediaTracks client={host.client} source={window.source} busy={busy}
                          playerAudioTracks={playerAudioTracks} onChange={changeSource} />
                        {Platform.OS === 'web' ? <>
                          <Text>Desktop inspection</Text>
                          <Row>{([
                            ['click', 'Click'], ['immediate', 'Immediate hover'],
                            ['delayed', 'Delayed hover (300 ms)'], ['modifier', 'Shift + hover'],
                          ] as const).map(([trigger, label]) => <Button key={trigger}
                            label={label}
                            accessibilityLabel={label}
                            variant="secondary" disabled={busy}
                            accessibilityState={{ selected: window.source.inspectionTrigger === trigger }}
                            onPress={() => void changeSource(client => client.setInspectionTrigger(id, trigger))} />)}</Row>
                           <Text variant="caption" muted>Hold Shift when entering a word.</Text>
                        </> : null}
                        {window.source.subtitleRevision ? <>
                          <Text>Subtitle synchronization</Text>
                          <Row>
                            <Button label="Align previous subtitle" icon="previousCue" disabled={busy}
                              onPress={() => alignSubtitle('previous')} />
                            <Button label="Align next subtitle" icon="nextCue" disabled={busy}
                              onPress={() => alignSubtitle('next')} />
                          </Row>
                           <Text variant="caption" muted>Positive values show cues earlier.</Text>
                          <TextField testID="subtitle-offset-input" label="Subtitle offset in milliseconds" value={offsetDraft}
                            onChangeText={setOffsetDraft} maxLength={12} autoCorrect={false} />
                          <Row>
                            <Button label="Apply subtitle offset" disabled={busy}
                              onPress={() => applyOffset(offsetDraft.trim() ? Number(offsetDraft) : NaN)} />
                            <Button label="Reset synchronization" variant="secondary" disabled={busy}
                              onPress={() => { setOffsetDraft('0'); applyOffset(0); }} />
                          </Row>
                          <Text>Current offset: {window.source.subtitleOffsetMs} ms</Text>
                          {window.source.subtitleLimitations.length ? <Text variant="caption" muted testID="subtitle-limitations">
                            {`Only the text and timing of these subtitles are shown; their ${listLimitations(window.source.subtitleLimitations)} aren’t.`}</Text> : null}
                        </> : null}
                        {playbackError ? <><Text accessibilityRole="alert">{playbackError.message}</Text>
                          <Button label="Refresh playback settings" variant="secondary" disabled={busy}
                            onPress={() => void changeSource(client => client.sourceWindow(id, latest.current.position))} /></> : null}
                      </Dialog>
                    </> : null}
    </>;
    const showLiveWords = liveWordsOpen && batch && window && host.available && !sourceCovered;
    const togetherPanel = togetherShown && host.available && (together.session || together.error) ? <WatchTogetherPanel
        together={together} sourceId={id} copyText={host.copyText} focusTarget={() => moreTrigger.current}
        onHide={() => setTogetherShown(false)} onOpenCopy={() => router.push({ pathname: '/watch' })}
        onGoTo={sourceId => router.replace({ pathname: '/watch', params: { id: sourceId } })} /> : null;
    const overlayInset = showLiveWords || sourceSynchronization || togetherPanel ? overlayHeight + 8 : 0;
    return (
        <TextColoringScope packageId={window?.source.packageId}>
        <View style={[styles.screen(insets.top, insets.bottom), { paddingRight: sidebarInset }]}>
            <View testID="watch-toolbar" style={[styles.toolbar, { top: insets.top, right: sidebarInset,
                paddingLeft: Math.max(16, windowControls) }]} onLayout={event => setToolbarHeight(event.nativeEvent.layout.height)}>
                <Row>
                    {/* Chrome over the video recedes until the learner reaches for it. */}
                    {capsule && window && host.available ? null : <Button label="Home" icon="arrowLeft" size="compact" variant="media" recessive
                        disabled={busy} onPress={() => router.dismissTo('/')} />}
                    <View style={styles.title}><Text testID="watch-source-title" numberOfLines={1} variant="mediaTitle" tone="media" muted>
                        {window ? displayTitle(window.source) : 'Watch'}
                    </Text></View>
                    {(opening || updating) && host.available ? (
                        <Button label={opening ? 'Cancel opening' : 'Cancel source update'} variant="secondary"
                            onPress={() => {
                                if (opening) void cancelOpening();
                                else setSourceReload(value => value + 1);
                            }} />
                    ) : null}
                    {returnedSelection ? <Text testID="returned-source-selection" tone="media" variant="caption" selectable>
                        {returnedSelection.locator.cueIndex === null
                            ? `Returned frame at ${(returnedSelection.locator.positionMs / 1000).toFixed(1)}s`
                            : `Returned selection: ${new TextDecoder().decode(new TextEncoder().encode(returnedSelection.text)
                                .slice(returnedSelection.locator.selectionStart, returnedSelection.locator.selectionEnd))}`}
                    </Text> : null}
                    {returnedSelection ? <Button label="Clear returned selection" variant="media" size="compact"
                        onPress={() => { setReturnedSelection(null); setInspection(null); }} /> : null}
                    {Platform.OS !== 'web' ? sourceActions : null}
                </Row>
                {error ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
                    <Button label="Retry" accessibilityLabel="Retry source" variant="secondary" onPress={() => { setError(null); setSourceReload(v => v + 1); }} />
                    <Button label="Reselect subtitles" variant="secondary" disabled={busy} onPress={() => void attach()} />
                    <Button label="Reselect from Home" variant="secondary" disabled={busy} onPress={() => router.dismissTo('/')} />
                </FailureNotice> : null}
                {saveError ? <FailureNotice tone="media" message={saveError.message} detail={saveError.detail}>
                    <Button label="Retry" accessibilityLabel="Retry saving position" variant="secondary" onPress={() => void persist().catch(() => {})} />
                </FailureNotice> : null}
            </View>
            {showLiveWords || sourceSynchronization || togetherPanel ? <View testID="watch-source-overlays"
                onLayout={event => setOverlayHeight(event.nativeEvent.layout.height)}
                style={[styles.overlays(viewport.width - sidebarInset < 720),
                     { top: overlayTop, right: sidebarInset + 10 }]}>
            {showLiveWords && batch ? <View style={styles.liveWords}>
                <LiveWordCards key={JSON.stringify([id, batch.subtitleRevision, batch.packageId, batch.packageVersion, batch.packageRevision])}
                     client={host.client} batch={batch} source={window.source} cueKey={cueKey} focusFallback={moreTrigger}
                     onClose={() => setLiveWordsOpen(false)} onInspect={value => {
                        void pauseAndSave().catch(() => {});
                        setInspection(withRegion(value));
                     }} />
            </View> : null}
            {sourceSynchronization ? <View style={styles.synchronization(viewport.width - sidebarInset < 720)}>
              {sourceSynchronization}
            </View> : null}
            {togetherPanel ? <View style={styles.synchronization(viewport.width - sidebarInset < 720)}>
              {togetherPanel}
            </View> : null}
            </View> : null}
            {window && host.available ? <>
                <View style={styles.stage(Platform.OS === 'web' ? 0 : toolbarHeight)}>
                    <MediaSurface key={window.source.id} uri={host.media.uri(window.source)}
                        controls={Platform.OS === 'web' ? sourceActions : undefined}
                        leading={capsule ? <Button label="Home" icon="home" iconOnly variant="capsule" size="compact"
                            disabled={busy} onPress={() => router.dismissTo('/')} /> : undefined}
                        initialPositionMs={window.source.positionMs} playbackRate={window.source.playbackRate}
                        audioTrack={window.source.audioTrack} onAudioTracks={setPlayerAudioTracks}
                        onUserPlayback={together.publish}
                        onController={value => {
                            controller.current = value;
                            setSubtitleInset(value.subtitleBottomInset);
                        }}
                        onProgress={progress} onError={(message, detail) => setError({ message, detail: detail ?? null })} />
                    {cues.length ? <View pointerEvents="box-none" style={[styles.subtitle(toolbarHeight + overlayInset, subtitleInset), {
                        opacity: sourceCovered || (Platform.OS !== 'web' && inspection) ? 0 : 1,
                    }]}>
                      <ScrollView testID="subtitle-window" accessibilityLabel="Subtitles"
                        style={[styles.subtitleScroll, { height: subtitleHeight }]}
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
                                        void pauseAndSave().catch(() => {});
                                        inspect({ sourceForm: token.displayText ?? token.text, context: displayedText(cue.text, analysis?.tokens ?? []), targets: token.targets, anchor,
                                            sourceAnchor: cueAnchor(window.source, cue, token, latest.current.position),
                                            packageRevision: batch?.packageRevision });
                                    }} />
                                </View>
                            );
                        })}
                      </ScrollView>
                    </View> : null}
                </View>
                <View pointerEvents="box-none"
                    style={[styles.status, { top: insets.top + toolbarHeight + 8 + overlayInset }, (!window.source.subtitlePath || analysisError || (analysisPending && !batch)) ? styles.feedback : null]}>
                    {!window.source.subtitlePath ? <Text tone="media">No subtitles</Text> : null}
                    {analysisPending && !batch && !sourceCovered ? <Text tone="media" accessibilityLiveRegion="polite">Analyzing subtitles…</Text> : null}
                    {analysisError && languageUpdated ? <FailureNotice tone="media" message="Another version of this language package is installed." detail={analysisError.detail}>
                        <Button label="Use installed language version" variant="secondary" disabled={busy}
                            onPress={() => void changeSource(client => client.setSourceLanguage(id, window.source.packageId), true)} />
                        <Button label="Retry" accessibilityLabel="Retry analysis" variant="secondary" onPress={() => setAnalysisReload(v => v + 1)} />
                    </FailureNotice> : analysisError ? <FailureNotice tone="media" message={analysisError.message} detail={analysisError.detail}>
                        <Button label="Retry" accessibilityLabel="Retry analysis" variant="secondary" onPress={() => setAnalysisReload(v => v + 1)} />
                    </FailureNotice> : null}
                </View>
                {!transcriptOpen ? inspector : null}
            </> : !error ? <View style={[styles.status, styles.feedback, { top: insets.top + toolbarHeight + 8 }]}>
                <Text tone="media" accessibilityLiveRegion="polite">Opening source…</Text>
            </View> : null}
        </View></TextColoringScope>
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
    liveWords: { flexGrow: 1, flexShrink: 1, minWidth: 0, maxWidth: '100%' },
    synchronization: (compact: boolean) => ({
        alignSelf: compact ? 'flex-end' : 'flex-start', flexShrink: 0, maxWidth: '100%',
    }),
    sidebarSynchronization: (top: number) => ({
        position: 'absolute', top, right: 10, maxWidth: '100%',
    }),
    preferenceFeedback: { maxWidth: 320, flexShrink: 1 },
    screen: (top: number, bottom: number) => ({
        flex: 1, paddingTop: top, paddingBottom: bottom, backgroundColor: theme.media.background
    }), toolbar: {
        position: 'absolute', top: 0, left: 0, right: 0, zIndex: 2, backgroundColor: theme.media.background,
        paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.small, gap: theme.spacing.small,
        _web: { paddingVertical: theme.spacing.tiny },
    }, title: {
        flex: 1, flexBasis: 120, minWidth: 0
    }, stage: (toolbarHeight: number) => ({
        flex: 1, minHeight: 240, paddingTop: toolbarHeight, backgroundColor: theme.media.background
    }), subtitle: (toolbarHeight: number, controlsHeight: number) => ({
        position: 'absolute', left: theme.spacing.comfortable, right: theme.spacing.comfortable,
        top: toolbarHeight + theme.spacing.small, bottom: controlsHeight + theme.spacing.large,
        alignItems: 'center', justifyContent: 'flex-end', overflow: 'hidden'
    }), subtitleScroll: {
        width: '100%', maxHeight: '100%', flexGrow: 0, flexShrink: 1
    }, subtitleContent: {
        alignItems: 'center', gap: theme.spacing.small
    }, status: {
        position: 'absolute', top: 80, left: theme.spacing.medium, right: theme.spacing.medium, gap: theme.spacing.small
    }, feedback: {
        padding: theme.spacing.compact, borderRadius: theme.radius, backgroundColor: theme.media.chrome
    }
}));
