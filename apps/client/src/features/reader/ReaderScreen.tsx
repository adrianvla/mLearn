import { LanguageScope, WritingNotice, useLanguageLook } from '../linguistic';
import { useDrawnWriting } from '@mlearn/ui/writing';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Image, ScrollView, View, useWindowDimensions } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useNavigation, useRouter } from 'expo-router';
import { usePreventRemove } from 'expo-router/react-navigation';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { DocumentAppearance, SourceAnchor } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { useCapsuleClearance } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { Text } from '@mlearn/ui/text';
import { AppShell, Row } from '@mlearn/ui/layout';
import type { InspectionMode } from '@mlearn/ui/inline-word';
import type { SourceThumbnail } from '@mlearn/ui/source-preview';
import { useRuntime, useWindowControlsWidth } from '../../bootstrap/RuntimeProvider';
import { useDeveloperMode } from '../../bootstrap/presentationPreferences';
import { usePageRail } from '../../bootstrap/ViewPreferences';
import { Inspector, type InspectedWord, type Inspection } from '../inspector';
import { around, lookUpScene, passageHelp, passageScene, reads, regionScene, useMeetings } from '../meeting';
import { blockKey, blockPosition, documentAnchor } from './documentFlow';
import { DocumentViewport } from './DocumentViewport';
import { useReader } from './useReader';
import { useImageReader, type PageLookup } from './useImageReader';
import { usePageLayout } from './usePageLayout';
import { ImageViewport } from './ImageViewport';
import { imageAnchor, imageContext } from './imageFlow';
import { ImageRecognition } from './ImageRecognition';
import { SourceEntryScreen } from '../source-entry';
import { ImagePageTools, ReaderAppearancePanel, ReaderCapsule, ReaderOptionsPanel, ReaderSourceLanguage, ReaderStatusStrip, ReaderToolbar, type ReaderPanel } from './ReaderChrome';
import { ImageLayoutControls } from './ImageReaderControls';
import { VocabularyPanel, documentWords, imageWords } from './VocabularyPanel';
import { notices } from './readerNotice';
import { PageRail, type RailEntry } from './PageRail';
import { surface } from '@mlearn/ui/surface';
import { text } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';

export function ReaderScreen() {
    const host = useRuntime();
    const params = useLocalSearchParams<{ id: string; packageId?: string; materialId?: string; proposalId?: string; reviewSessionId?: string; reviewEncounterId?: string }>();
    const router = useRouter();
    if (!params.id && !params.materialId && !params.proposalId && !params.reviewSessionId && !params.reviewEncounterId)
        return <SourceEntryScreen kind="document" preferredPackage={typeof params.packageId === 'string' ? params.packageId : undefined} />;
    if (!host.available) return <AppShell header={<Row>
        <Button label={text('place.home')} icon="arrowLeft" size="compact" variant="secondary" onPress={() => router.dismissTo('/')} />
        <Text variant="heading" accessibilityRole="header">{text('place.reader')}</Text>
    </Row>}><Text accessibilityRole="alert">{host.reason}</Text></AppShell>;
    return <ReaderWorkspace client={host.client} id={typeof params.id === 'string' ? params.id : ''}
        materialId={typeof params.materialId === 'string' ? params.materialId : undefined}
        proposalId={typeof params.proposalId === 'string' ? params.proposalId : undefined}
        reviewSessionId={typeof params.reviewSessionId === 'string' ? params.reviewSessionId : undefined}
        reviewEncounterId={typeof params.reviewEncounterId === 'string' ? params.reviewEncounterId : undefined} />;
}

/** Reader regions: toolbar, page rail, source canvas, one right-hand panel and
 * the bottom status strip. Settings and recognition details open in the right
 * panel beside the source they change, never as a modal over it.
 */
function ReaderWorkspace({ client, id, materialId, proposalId, reviewSessionId, reviewEncounterId }: {
    readonly client: RuntimeClient; readonly id: string; readonly materialId?: string; readonly proposalId?: string;
    readonly reviewSessionId?: string; readonly reviewEncounterId?: string;
}) {
    const read = useTexts();
    const [imageView, setImageView] = useState<boolean | null>(null);
    const reader = useReader(client, id, materialId, reviewSessionId, reviewEncounterId, imageView, proposalId);
    const router = useRouter();
    const routeNavigation = useNavigation();
    const host = useRuntime();
    const [developerMode] = useDeveloperMode();
    const windowControls = useWindowControlsWidth();
    const viewport = useWindowDimensions();
    const { theme } = useUnistyles();
    const insets = useSafeAreaInsets();
    // Touch: the book fills the screen and its controls are one capsule in the page's bottom margin.
    const touch = useFormFactor() !== 'desktop';
    const capsule = useCapsuleClearance();
    const [noticeHeight, setNoticeHeight] = useState(0);
    const [pageUnshown, setPageUnshown] = useState(false);
    const [pictureUnshown, setPictureUnshown] = useState<{ readonly retry: () => void } | null>(null);
    const wide = viewport.width >= 900 * theme.textScale;
    const [inspection, setInspection] = useState<Inspection | null>(null);
    const [focused, setFocused] = useState(true);
    const [departing, setDeparting] = useState(false);
    const departure = useRef<object | null>(null);
    const [thumbnails, setThumbnails] = useState<Record<string, SourceThumbnail>>({});
    const [panel, setPanel] = useState<ReaderPanel | null>(null);
    const [railOpen, setRailOpen] = usePageRail(client);
    /** The rail choice that could not be saved. */
    const [railUnsaved, setRailUnsaved] = useState<boolean | null>(null);
    const showPages = (open: boolean) => { setRailUnsaved(null); void setRailOpen(open).catch(() => setRailUnsaved(open)); };
    const [narrowRailOpen, setNarrowRailOpen] = useState(false);
    const [navigationFailed, setNavigationFailed] = useState(false);
    const [cropMode, setCropMode] = useState(false);
    const [magnifier, setMagnifier] = useState(false);
    const explaining = useRef(false);
    /** The magnifier needs the page: the Inspector over it goes, an explanation beside it stays. */
    const uncoverPage = () => { if (!explaining.current) setInspection(null); };
    const [highlighted, setHighlighted] = useState<SourceAnchor | null>(null);
    const [inspectionMode, setInspectionMode] = useState<InspectionMode>('modifier');
    const [annotations, setAnnotations] = useState(true);
    const [hovered, setHovered] = useState<ReadonlySet<string>>(new Set());
    const [recognized, setRecognized] = useState<ReadonlySet<string>>(new Set());
    useFocusEffect(useCallback(() => {
        setFocused(true);
        return () => { departure.current = null; setDeparting(false); setFocused(false); setInspection(null); setThumbnails({}); };
    }, []));
    const source = reader.window?.source;
    const textLayout = usePageLayout(client, source && !reader.imageMode ? id : null);
    const { paged } = textLayout;
    const turner = useRef<(direction: 'previous' | 'next') => void>(null);
    // Pages read on in the book by themselves, so what is loaded says nothing about what is open.
    const sourceIdentity = JSON.stringify([id, source?.contentRevision, source?.parserRevision,
        source?.packageId, source?.packageVersion, paged ? reader.visit?.turn : reader.window?.blocks.map(block => [block.resource, block.id])]);
    useEffect(() => { setInspection(null); }, [sourceIdentity, reader.pending]);
    useEffect(() => { setHovered(new Set()); setRecognized(new Set()); setRailResources(new Map()); }, [id, source?.contentRevision]);
    const current = useRef(sourceIdentity); current.current = sourceIdentity;
    const sourceWindow = reader.window;
    const visibleBlock = Math.max(0, sourceWindow?.blocks.findIndex(block =>
        block.resource === reader.position?.resource && block.id === reader.position.blockId) ?? 0);
    const currentBlock = sourceWindow?.blocks[visibleBlock];
    const imageMode = reader.imageMode;
    // A text shows pictures of its loaded window only; page images keep theirs while the pages turn.
    useEffect(() => { setThumbnails({}); }, [imageMode || paged ? JSON.stringify([id, source?.contentRevision]) : sourceIdentity]);
    useEffect(() => {
        if (!paged) return;
        const loaded = new Set(sourceWindow?.blocks.map(block => block.image?.resourceId));
        setThumbnails(previous => Object.keys(previous).every(resource => loaded.has(resource)) ? previous
            : Object.fromEntries(Object.entries(previous).filter(([resource]) => loaded.has(resource))));
    }, [paged, sourceWindow?.blocks]);
    const pageIndex = currentBlock?.page
        ?? (reader.returned?.locator.kind === 'image' ? reader.returned.locator.pageIndex ?? 0 : 0);
    const imageReader = useImageReader(host.available ? host : null, source, pageIndex,
        imageMode && focused, reader.returnedPage,
        reader.languages.some(plugin => plugin.id === source?.packageId && plugin.capabilities.includes('image.ocr.postprocess.v1')),
        reader.navigate);
    const showRail = wide ? railOpen : narrowRailOpen;
    /** Which resource each page near the open spread shows. */
    const [railResources, setRailResources] = useState<ReadonlyMap<number, string>>(new Map());
    // A page-image rail lists every page of the source, not only the bounded window around
    // the reading position, so any page (and the whole visible spread) is one press away.
    const railPages = useMemo(() => {
        if (!imageMode || !sourceWindow?.source.totalPages) return [];
        const known = new Map<number, { readonly resourceId: string; readonly alt: string }>();
        for (const block of sourceWindow.blocks)
            if (block.page !== null && block.image) known.set(block.page, { resourceId: block.image.resourceId, alt: block.image.alt });
        for (const [page, resourceId] of railResources) if (!known.has(page)) known.set(page, { resourceId, alt: '' });
        for (const item of imageReader.pages)
            if (!known.has(item.descriptor.pageIndex)) known.set(item.descriptor.pageIndex, { resourceId: item.descriptor.resourceId, alt: '' });
        return Array.from({ length: sourceWindow.source.totalPages }, (_, page) => ({ page, image: known.get(page) ?? null }));
    }, [imageMode, sourceWindow, imageReader.pages, railResources]);
    const optionsToggle = useRef<View>(null);
    const known = useRef({ thumbnails, recognized, railResources });
    known.current = { thumbnails, recognized, railResources };
    const totalPages = source?.totalPages ?? 0;
    const [firstOpen, lastOpen] = [imageReader.indices[0], imageReader.indices[imageReader.indices.length - 1]];
    // The rail pictures the pages around the open spread, on both sides of it, and lets go of the others.
    useEffect(() => {
        if (!imageMode || !showRail || !source || !host.available || firstOpen === undefined) return;
        const sourceId = source.id;
        const near = (page: number) => page >= firstOpen - 4 && page <= lastOpen + 6;
        const far = new Set([...known.current.railResources].filter(([page]) => !near(page)).map(([, resourceId]) => resourceId));
        if (far.size) {
            setRailResources(previous => new Map([...previous].filter(([page]) => near(page))));
            setThumbnails(previous => Object.fromEntries(Object.entries(previous).filter(([resourceId]) => !far.has(resourceId))));
        }
        const wanted = Array.from({ length: totalPages }, (_, page) => page).filter(near);
        let live = true;
        void (async () => {
            for (const page of [...wanted.filter(page => page >= firstOpen), ...wanted.filter(page => page < firstOpen).reverse()]) {
                if (!live) return;
                // A page whose pixels or saved text cannot be read keeps its
                // numbered placeholder; opening the page reports the failure.
                try {
                    const resourceId = known.current.railResources.get(page) ?? (await host.client.imagePage(sourceId, page)).resourceId;
                    if (!live) return;
                    if (!known.current.railResources.has(page)) setRailResources(previous => new Map([...previous, [page, resourceId]]));
                    // The open spread publishes its own pictures and recognition.
                    if (page >= firstOpen && page <= lastOpen) continue;
                    if (!known.current.thumbnails[resourceId]) {
                        const uri = await imageReader.displayImage(resourceId, () => live);
                        const size = await new Promise<{ width: number; height: number }>((resolve, reject) =>
                            Image.getSize(uri, (width, height) => resolve({ width, height }), reject));
                        if (live) setThumbnails(previous => previous[resourceId] ? previous : { ...previous, [resourceId]: { uri, ...size } });
                    }
                    if (!known.current.recognized.has(resourceId)) {
                        const saved = await host.client.readOcr(sourceId, resourceId);
                        if (live && saved?.regions.length) setRecognized(previous => new Set([...previous, resourceId]));
                    }
                } catch { continue; }
            }
        })();
        return () => { live = false; };
    }, [imageMode, showRail, source?.id, source?.contentRevision, totalPages, firstOpen, lastOpen]);
    const imageRevision = JSON.stringify(imageReader.pages.map(item => [item.descriptor.resourceId, item.page?.ocrRevision]));
    useEffect(() => { setImageView(null); }, [id, materialId, reviewSessionId, reviewEncounterId]);
    useEffect(() => { setInspection(null); setCropMode(false); setMagnifier(false); setHighlighted(null); }, [imageRevision]);
    useEffect(() => {
        const done = imageReader.pages.filter(item => item.page?.regions.length).map(item => item.descriptor.resourceId);
        if (done.some(resource => !recognized.has(resource))) setRecognized(previous => new Set([...previous, ...done]));
    }, [imageRevision]);
    const previousBlock = sourceWindow?.blocks[visibleBlock - 1];
    const nextBlock = sourceWindow?.blocks[visibleBlock + 1];
    const previous = sourceWindow && previousBlock
        ? blockPosition(sourceWindow.source, previousBlock) : sourceWindow?.previous;
    const next = sourceWindow && nextBlock
        ? blockPosition(sourceWindow.source, nextBlock) : sourceWindow?.next;
    async function depart(complete: () => void) {
        if (departure.current) return;
        const request = {}; departure.current = request;
        const identity = current.current;
        setDeparting(true); setNavigationFailed(false);
        try {
            await reader.persist();
            if (departure.current === request && current.current === identity) complete();
        } catch {
            if (departure.current === request && current.current === identity) setNavigationFailed(true);
        } finally {
            if (departure.current === request) { departure.current = null; setDeparting(false); }
        }
    }
    usePreventRemove(focused, ({ data }) => { void depart(() => routeNavigation.dispatch(data.action)); });
    function changeAppearance(change: Partial<DocumentAppearance>) {
        if (!source || reader.pending) return;
        setInspection(null);
        reader.appearance({ ...source.appearance, ...change });
    }
    const pageSettings = textLayout.settings;
    const textPages = useMemo(() => paged && pageSettings && reader.visit && sourceWindow ? {
        fit: pageSettings.fit, paired: pageSettings.paired, firstPageSingle: pageSettings.firstPageSingle, direction: pageSettings.direction,
        visit: reader.visit, before: sourceWindow.previous !== null && reader.unread !== 'previous',
        after: sourceWindow.next !== null && reader.unread !== 'next',
    } : null, [paged, pageSettings, reader.visit, reader.unread, sourceWindow?.previous, sourceWindow?.next]);
    // A text in pages has the most controls; where they don't fit in one row they are in the More menu.
    const fullToolbar = wide && (!textPages || viewport.width >= 1240 * theme.textScale);
    async function showInPages(on: boolean) {
        setInspection(null);
        // Both ways of reading start where the learner is.
        const place = reader.position;
        if (on && place) await reader.visitPlace(place);
        if (await textLayout.changeSettings({ paged: on }) && !on && place) await reader.navigate(place);
    }
    const meetings = useMeetings(host.available ? client : null);
    const writing = useDrawnWriting(useLanguageLook(source?.packageId).writing);
    useEffect(() => {
        const window = reader.window;
        if (!focused || !window) { meetings.show([]); return; }
        const { source } = window;
        meetings.show(imageMode ? imageReader.pages.flatMap(({ descriptor, page, batch }) => page && batch?.packageId === source.packageId
            ? batch.regions.map(region => regionScene(source, batch.packageId, descriptor.resourceId, page.ocrRevision, region.regionId,
                region.tokens, imageReader.settings?.showAnnotations ?? false)) : [])
            : reader.inView.flatMap(passage => {
                const same = (block: { resource: string; blockId: string }) => block.resource === passage.resource && block.blockId === passage.blockId;
                const tokens = reader.batch?.blocks.filter(same).flatMap(block => block.tokens) ?? [];
                const authored = window.blocks.find(block => block.resource === passage.resource && block.id === passage.blockId)?.readings ?? [];
                return tokens.length ? [passageScene(source, source.packageId, writing, passage, tokens, authored, annotations)] : [];
            }));
    }, [meetings, focused, imageMode, reader.window, reader.batch, reader.inView, imageReader.pages, imageReader.settings, annotations, writing]);
    function inspect(value: InspectedWord) {
        if (!source) return;
        const openedAt = meetings.opened(lookUpScene('reader', source.packageId, writing, value));
        // The Inspector stays over the page, beside the page rail and any open side panel.
        // Only the wide layout docks the rail and panel; narrow layouts overlay them.
        const left = wide && showRail ? 160 : 0;
        const right = wide && panel ? Math.min(360, viewport.width * 0.4) : 0;
        setInspection({ ...value, openedAt, anchor: { ...value.anchor, ...(wide ? { region: { x: left, width: viewport.width - left - right } } : {}) } });
        setHovered(previous => value.words.every(word => previous.has(word.item)) ? previous
            : new Set([...previous, ...value.words.map(word => word.item)]));
    }
    function togglePanel(value: ReaderPanel) {
        setInspection(null); setPanel(previous => previous === value ? null : value);
    }
    const imageNavigationDisabled = (direction: 'previous' | 'next') => reader.pending || imageReader.pending
        || !imageReader.indices.length || (direction === 'previous' ? imageReader.indices[0] === 0
            : imageReader.indices[imageReader.indices.length - 1] + 1 >= (source?.totalPages ?? 0));
    const position = imageMode
        ? imageReader.indices.length && source?.totalPages ? `${imageReader.indices[0] + 1}/${source.totalPages}` : null
        : currentBlock?.page != null && source?.totalPages ? `${currentBlock.page + 1}/${source.totalPages}`
        // A source without pages counts its passages in reading order.
        : currentBlock && sourceWindow && source?.totalBlocks ? `${sourceWindow.firstOrdinal + visibleBlock + 1}/${source.totalBlocks}` : null;
    const words = useMemo(() => !source || panel !== 'vocabulary' ? []
        : imageMode ? imageWords(source, imageReader.pages) : documentWords(source, reader.batch),
    [source, panel, imageMode, imageReader.pages, reader.batch]);
    const analyzing = imageMode ? imageReader.pages.some(item => item.analyzing) : reader.analysisPending;
    const status = imageMode && imageReader.progress ? text('reader.processing', { done: imageReader.progress.current, all: imageReader.progress.total })
        : reader.pending || imageReader.pending ? text('state.opening') : analyzing ? text('reader.lookingUp') : null;
    // Recognition is set up in Settings › Components, where its models are installed.
    const recognitionSettings = () => void depart(() => router.push({ pathname: '/settings', params: { section: 'components' } }));
    // Recognition that isn't set up is a state of the reader, reported in the strip; it never covers the page.
    const recognitionGap = imageMode && imageReader.gap ? {
        not_installed: { ...notices.recognitionNotInstalled, onAction: recognitionSettings },
        unavailable: { ...notices.recognitionUnavailable, onAction: recognitionSettings },
        unasked: { ...notices.recognitionUnasked, onAction: imageReader.retry },
    }[imageReader.gap] : null;
    const lookupIs = (lookup: PageLookup) => imageMode && imageReader.pages.some(item => item.lookup === lookup);
    const imageLookup = lookupIs('failed') ? notices.lookupFailed : lookupIs('too_much_text') ? notices.tooMuchText : null;
    // While the shown spread is being recognized the strip reports only that
    // progress; a failure returns once recognition settles.
    const languageUpdated = !!source && reader.languages.some(plugin => plugin.id === source.packageId && plugin.version !== source.packageVersion);
    const strip = reader.error ? null
        : navigationFailed || reader.saveError ? { ...notices.saveFailed, onAction: () => void reader.persist().then(() => setNavigationFailed(false), () => setNavigationFailed(true)) }
        : imageMode && imageReader.notice && imageReader.recognition !== 'working' ? { ...imageReader.notice, onAction: imageReader.retry }
        : imageMode && pageUnshown ? { ...notices.pagesFailed, onAction: imageReader.rereadPictures }
        : recognitionGap && imageReader.recognition === imageReader.gap ? recognitionGap
        : imageMode && imageReader.recognition === 'failed' ? { ...notices.recognitionFailed, onAction: imageReader.retry }
        : imageMode && imageReader.recognition === 'stopped' ? { ...notices.recognitionStopped, onAction: imageReader.retry }
        : imageLookup ? { ...imageLookup, onAction: imageReader.retryLookup }
        : !imageMode && reader.analysisError && source && languageUpdated ? { ...notices.languageUpdated, detail: reader.analysisError, onAction: () => void reader.setLanguage(source.packageId), onRetry: reader.retryAnalysis }
        : !imageMode && reader.analysisError ? { ...notices.lookupFailed, onAction: reader.retryAnalysis }
        : textLayout.failed ? { ...notices.settingsFailed, onAction: textLayout.failed.retry }
        : pictureUnshown ? { ...notices.pictureFailed, onAction: pictureUnshown.retry }
        : paged && reader.unread ? { ...notices.pageTurnFailed, onAction: () => void reader.extend(reader.unread ?? 'next') }
        : railUnsaved !== null ? { ...notices.railFailed, onAction: () => showPages(railUnsaved) }
        : null;
    // A failure stays until it is resolved, so what is read keeps clear of it.
    const clearance = capsule + (strip ? noticeHeight + theme.spacing.small : 0);
    const languageControls = source ? <ReaderOptionsPanel client={client} source={source} reader={reader} imageMode={imageMode}
        focused={focused} onClose={null} onInspect={() => setInspection(null)}
        onTogglePdf={() => { setInspection(null); setImageView(!imageMode); }}
        onLocate={hit => { if (imageMode) imageReader.cancel(); return reader.locate(hit.anchor); }}
        onReturn={point => imageMode ? imageReader.navigate(point) : reader.navigate(point)}
        onOpenDocument={() => void depart(() => router.push({ pathname: '/reader', params: { packageId: source.packageId } }))} /> : null;
    const recognizedWithoutWords = imageMode && !analyzing && !imageReader.pending && !words.length
        && imageReader.pages.some(item => item.page?.regions.some(region => !region.readingOf && region.text.trim()));
    const vocabularyPanel = source ? <View style={panel === 'vocabulary' ? undefined : styles.hidden}><VocabularyPanel client={client} source={source} words={words} hovered={hovered}
            ready={!analyzing && !reader.pending && !imageReader.pending}
            status={imageMode && imageReader.recognition === 'working' && !words.length ? text('reader.recognizing')
                : analyzing && !words.length ? text('reader.lookingUp')
                // A failed lookup is never an empty page: the panel names it, the strip offers Retry.
                : !imageMode && reader.analysisError ? languageUpdated ? notices.languageUpdated.message : notices.lookupFailed.message
                : recognizedWithoutWords ? languageUpdated ? notices.languageUpdated.message
                    : imageLookup ? imageLookup.message
                    : text('reader.noWordsFound') : null}
            languageRecovery={imageMode && imageReader.outdated && !imageReader.recognizing
                && imageReader.provider?.packageId === source.packageId ? <>
                <Text variant="caption" muted>{text('reader.ownRecognition')}</Text>
                <Button label={text('reader.recognizeAgain')} variant="secondary" size="compact" disabled={imageReader.pending}
                    onPress={imageReader.recognizeAgain} />
            </> : recognizedWithoutWords ? languageUpdated
                ? <Button label={text('reader.useInstalledLanguage')} variant="secondary" size="compact" disabled={reader.pending}
                    onPress={() => void reader.setLanguage(source.packageId)} />
                : imageLookup ? null : <ReaderSourceLanguage source={source} reader={reader} /> : null}
            pages={imageMode ? imageReader.pages : undefined} onAnalyze={imageReader.analyze}
            onInspect={inspect} onClose={() => setPanel(null)}
            onLocate={anchor => {
                setInspection(null);
                if (!wide) setPanel(null);
                if (anchor.locator.kind === 'image') {
                    const locator = anchor.locator;
                    const item = imageReader.pages.find(page => page.descriptor.resourceId === locator.resourceId);
                    if (item) { reader.onPosition(item.descriptor.position, true); setHighlighted(anchor); }
                } else void reader.locate(anchor);
            }} /></View> : null;
    const sidePanel = !source ? null
        : panel === 'appearance' && !imageMode ? <ReaderAppearancePanel appearance={source.appearance} disabled={reader.pending}
            pages={textLayout.settings ? { on: paged, disabled: textLayout.saving, onChange: on => void showInPages(on) } : null}
            layoutControls={touch && paged ? textLayout : null}
            onChange={changeAppearance} onClose={() => setPanel(null)}
            onAppAppearance={() => void depart(() => router.push('/settings'))} />
        : panel === 'options' && !imageMode ? <ReaderOptionsPanel client={client} source={source} reader={reader} imageMode={false}
            focused={focused} onClose={() => setPanel(null)} onInspect={() => setInspection(null)}
            onTogglePdf={() => { setInspection(null); setImageView(true); setPanel(null); }}
            onLocate={hit => reader.locate(hit.anchor)} onReturn={point => reader.navigate(point)}
            onOpenDocument={() => void depart(() => router.push({ pathname: '/reader', params: { packageId: source.packageId } }))} />
        : null;
    // Vocabulary and recognition stay mounted while hidden so an uncertain
    // Practice admission or correction keeps its command identity for retry.
    const toolsDisabled = !source || reader.pending || !imageReader.settings || imageReader.saving;
    // A narrow panel covers the page; a tool that acts on the page reveals it.
    const revealPage = () => { if (!wide) setPanel(null); };
    const pageTools = imageMode ? <ImagePageTools disabled={toolsDisabled}
        magnifier={magnifier} onMagnifier={() => { uncoverPage(); setCropMode(false); if (!magnifier) revealPage(); setMagnifier(!magnifier); }}
        annotations={imageReader.settings?.showOverlay ?? true}
        covers={imageReader.settings ? !imageReader.settings.showAnnotations : false}
        onCovers={() => {
            if (!imageReader.settings) return;
            setInspection(null); void imageReader.changeSettings({ showAnnotations: !imageReader.settings.showAnnotations });
        }} /> : null;
    const recognitionPanel = imageMode && source ? <View style={panel === 'options' ? undefined : styles.hidden}>
        <ImageRecognition client={client} reader={imageReader} onClose={() => {
            setPanel(null); requestAnimationFrame(() => optionsToggle.current?.focus());
        }}>{touch ? <Row><ImageLayoutControls reader={imageReader} onBeforeAction={() => setInspection(null)} /></Row> : null}{pageTools}{languageControls}</ImageRecognition>
    </View> : null;
    // An image collection has no title of its own (only the picked folder's
    // name), so it is named by what it is.
    // A collection keeps the name it was opened with; only an unnamed one is described by its pages.
    const title = !source ? '' : source.title.trim() || (source.format === 'images'
        ? text('source.images', { count: source.totalPages }) : '');
    const controlsDisabled = !source || reader.pending || (imageMode && (!imageReader.settings || imageReader.saving));
    const readingAnnotations = {
        on: imageMode ? imageReader.settings?.showOverlay ?? true : annotations, disabled: controlsDisabled,
        onToggle: () => {
            setInspection(null);
            if (!imageMode) setAnnotations(value => !value);
            else if (imageReader.settings) void imageReader.changeSettings({ showOverlay: !imageReader.settings.showOverlay });
        },
    };
    const crop = imageMode ? { active: cropMode, disabled: toolsDisabled || !imageReader.provider,
        reason: toolsDisabled ? null : recognitionGap?.message ?? null, onToggle: () => {
            setInspection(null); setMagnifier(false); if (!cropMode) revealPage(); setCropMode(!cropMode);
        } } : null;
    const toolbar = {
        crop, title, position, imageMode, wide: fullToolbar, roomy: viewport.width >= (textPages ? 1400 : 1200) * theme.textScale, optionsRef: optionsToggle, annotations: readingAnnotations,
        leadingInset: Math.max(windowControls, theme.spacing.small),
        railOpen: showRail, panelOpen: panel === 'vocabulary', appearanceOpen: panel === 'appearance', optionsOpen: panel === 'options',
        disabled: !source || reader.pending, homeDisabled: departing,
        writingMode: source?.appearance.writingMode ?? 'auto', pageLayout: imageMode ? imageReader : paged ? textLayout : null,
        previousDisabled: imageMode ? imageNavigationDisabled('previous') : reader.pending || (paged ? reader.edges.first : !previous),
        nextDisabled: imageMode ? imageNavigationDisabled('next') : reader.pending || (paged ? reader.edges.last : !next),
        onRail: () => { if (wide) showPages(!railOpen); else { setPanel(null); setNarrowRailOpen(value => !value); } },
        onHome: () => router.dismissTo('/'),
        onWritingMode: (writingMode: DocumentAppearance['writingMode']) => changeAppearance({ writingMode }),
        onAppearance: () => { setNarrowRailOpen(false); togglePanel('appearance'); },
        onOptions: () => { setNarrowRailOpen(false); togglePanel('options'); },
        onPanel: () => { setNarrowRailOpen(false); togglePanel('vocabulary'); },
        onBeforeLayout: () => setInspection(null),
        onPrevious: () => { setInspection(null); if (imageMode) void imageReader.go('previous'); else if (paged) turner.current?.('previous'); else if (previous) void reader.navigate(previous); },
        onNext: () => { setInspection(null); if (imageMode) void imageReader.go('next'); else if (paged) turner.current?.('next'); else if (next) void reader.navigate(next); },
    };
    // Of a text, everything in view is open, as both pages of a spread are.
    const inView = new Set(reader.inView.length ? reader.inView.map(passage => blockKey(passage.resource, passage.blockId))
        : currentBlock ? [blockKey(currentBlock.resource, currentBlock.id)] : []);
    if (paged) for (const block of sourceWindow?.blocks ?? [])
        if (block.image && reader.pictures.includes(block.image.resourceId)) inView.add(blockKey(block.resource, block.id));
    // Of the text around the open pages the rail shows the nearest passages.
    const railBlocks = !sourceWindow ? [] : sourceWindow.blocks.map((block, index) => ({ block, index }))
        .slice(paged ? Math.max(0, visibleBlock - 12) : 0, paged ? visibleBlock + inView.size + 24 : undefined);
    const railEntries: readonly RailEntry[] = !sourceWindow ? [] : imageMode ? railPages.map(({ page, image }) => ({
        key: String(page), text: image?.alt ?? '', thumbnail: image ? thumbnails[image.resourceId] : undefined, page,
        open: imageReader.indices.includes(page), recognized: !!image && recognized.has(image.resourceId),
        onPress: () => { setNarrowRailOpen(false); setInspection(null); void imageReader.turnTo(page); },
    })) : railBlocks.map(({ block, index }) => ({
        key: blockKey(block.resource, block.id), ordinal: sourceWindow.firstOrdinal + index, page: block.page,
        text: block.image ? block.image.alt : block.text || read(text('reader.noText')),
        thumbnail: block.image ? thumbnails[block.image.resourceId] : undefined, open: inView.has(blockKey(block.resource, block.id)),
        onPress: () => {
            setNarrowRailOpen(false);
            const point = blockPosition(sourceWindow.source, block);
            void (paged ? reader.visitPlace(point) : reader.navigate(point));
        },
    }));
    const statusStrip = {
        position, status, inspectionMode, onInspectionMode: setInspectionMode, compact: !wide,
        pageTurns: fullToolbar ? null : { unit: toolbar.pageLayout ? 'page' as const : 'passage' as const, opening: toolbar.disabled,
            previousDisabled: toolbar.previousDisabled, nextDisabled: toolbar.nextDisabled, onPrevious: toolbar.onPrevious, onNext: toolbar.onNext },
        annotations: readingAnnotations.on, onAnnotations: readingAnnotations.onToggle,
        crop,
        options: imageMode ? { ref: optionsToggle, open: panel === 'options', disabled: toolbar.disabled, onToggle: toolbar.onOptions } : null,
        engine: developerMode && imageMode ? [...new Set(imageReader.pages.flatMap(item => item.page ? [item.page.provider.label] : []))].join(' · ') || null : null,
        controlsDisabled, notice: strip,
    };
    return <LanguageScope packageId={source?.packageId}>
        <View style={[styles.screen(insets.top, touch ? 0 : insets.bottom), touch && styles.page(imageMode)]}>
        {touch ? <View style={styles.touchTitle}><Text variant="detail" tone={imageMode ? 'media' : 'content'} muted numberOfLines={1}
            accessibilityRole="header" testID="reader-title">{title}</Text></View> : <ReaderToolbar {...toolbar} />}
        {/* A page image shows its own print; only what the app draws over it or beside it can have other shapes. */}
        {!imageMode || readingAnnotations.on || panel ? <WritingNotice tone={touch && imageMode ? 'media' : 'content'} /> : null}
        <View style={[styles.workspace, touch && { paddingBottom: clearance }]}>
            {showRail && sourceWindow ? <PageRail entries={railEntries} partial={paged} docked={wide} clearance={touch ? clearance : 0}
                disabled={reader.pending || imageMode && imageReader.pending} /> : null}
            <View style={styles.canvas} testID="reader-canvas">
                {sourceWindow && focused && imageMode && imageReader.settings ? <ImageViewport source={sourceWindow.source}
                    pages={imageReader.pages} settings={imageReader.settings} returned={highlighted ?? reader.returned} cropMode={cropMode}
                    magnifier={magnifier} inspectionMode={inspectionMode}
                    recognizing={imageReader.working} waiting={imageReader.waiting} inset={wide ? theme.spacing.medium : 0} pictures={imageReader.pictures} debug={developerMode} onCancelRecognition={imageReader.stop}
                    onUnshown={setPageUnshown}
                    onDismissInspection={uncoverPage}
                    onThumbnail={(resourceId, thumbnail) => setThumbnails(previous => previous[resourceId]?.uri === thumbnail.uri
                        ? previous : { ...previous, [resourceId]: thumbnail })}
                    onCrop={(resourceId, crop) => { setCropMode(false); void imageReader.recognize(resourceId, crop); }}
                    onNavigate={direction => { if (!reader.pending) { setInspection(null); void imageReader.go(direction); } }}
                    onInspect={(resourceId, regionId, start, anchor) => {
                        const item = imageReader.pages.find(page => page.descriptor.resourceId === resourceId);
                        const region = item?.page?.regions.find(value => value.id === regionId);
                        const analyzed = item?.batch?.regions.find(value => value.regionId === regionId);
                        const token = analyzed?.tokens.find(value => value.start === start);
                        if (!item?.page || !item.batch || !region || !token?.candidates.length || reader.pending
                            || item.batch.packageId !== sourceWindow.source.packageId
                            || item.batch.packageVersion !== sourceWindow.source.packageVersion) return;
                        reader.onPosition(item.descriptor.position, true);
                        inspect({ ...around({ sound: (imageReader.settings?.showAnnotations ?? false) && reads(token) }),
                            sourceForm: token.displayText ?? token.text, context: imageContext(item.page, region), words: token.candidates, anchor,
                            sourceAnchor: imageAnchor(sourceWindow.source, item.page, item.descriptor.pageIndex, region, token),
                            packageRevision: item.batch.packageRevision });
                    }} /> : sourceWindow && focused && !imageMode && textLayout.known ? <DocumentViewport window={sourceWindow} batch={reader.batch}
                    pages={textPages} openPictures={reader.pictures} turner={turner} onNeed={direction => void reader.extend(direction)} onUnshown={setPictureUnshown}
                    onPages={(report, turned) => { if (turned) setInspection(null); reader.onPages(report, turned); }}
                    annotations={annotations} inspectionMode={inspectionMode} target={reader.position}
                    returned={reader.returned} inspecting={inspection !== null} onPosition={reader.onPosition}
                    onThumbnail={(resourceId, thumbnail) => setThumbnails(previous => previous[resourceId]?.uri === thumbnail.uri
                        ? previous : { ...previous, [resourceId]: thumbnail })}
                    onNavigate={direction => {
                        if (reader.pending) return;
                        const point = direction === 'next' ? next : previous;
                        if (point) void reader.navigate(point);
                    }}
                    onInspect={(resource, blockId, start, anchor) => {
                        const batch = reader.batch;
                        const block = batch?.blocks.find(item => item.resource === resource && item.blockId === blockId
                            && item.tokens.some(token => token.start === start));
                        const token = block?.tokens.find(item => item.start === start);
                        if (!batch || !block || !token?.candidates.length || reader.pending) return;
                        const authored = sourceWindow.blocks.find(item => item.resource === resource && item.id === blockId)?.readings ?? [];
                        inspect({ ...passageHelp(token, authored, annotations), sourceForm: token.displayText ?? token.text, context: block.text, words: token.candidates, anchor,
                            sourceAnchor: documentAnchor(sourceWindow.source, block, token), packageRevision: batch.packageRevision });
                    }} /> : <View style={styles.empty}>
                    {reader.error ? <>
                        <Text accessibilityRole="alert">{notices.openFailed.message}</Text>
                        <Row><Button label={text('action.retry')} variant="secondary" size="compact" onPress={reader.retry} /></Row>
                    </> : reader.pending ? <>
                        <Text accessibilityLiveRegion="polite">{text('state.opening')}</Text>
                        <Row><Button label={text('action.cancel')} variant="secondary" size="compact" onPress={() => void reader.cancel()} /></Row>
                    </> : null}
                </View>}
            </View>
            {source ? <ScrollView style={[wide ? styles.panel : styles.overlayPanel, !panel && styles.hidden]}
                contentContainerStyle={[styles.panelContent, touch && { paddingBottom: clearance }]}>
                {vocabularyPanel}{sidePanel}{recognitionPanel}
            </ScrollView> : null}
        </View>
        {touch ? <ReaderCapsule toolbar={toolbar} strip={statusStrip} onNoticeHeight={setNoticeHeight} /> : <ReaderStatusStrip {...statusStrip} />}
        {inspection && source && host.available ? <Inspector inspection={inspection} packageId={source.packageId} client={client}
            onBeforeNavigate={reader.persist} onExplaining={value => { explaining.current = value; }}
            onChanged={async () => {
                if (imageMode) await imageReader.refreshKnowledge();
                else await reader.refreshKnowledge();
            }} onClose={() => setInspection(null)} /> : null}
    </View></LanguageScope>;
}
const styles = StyleSheet.create(theme => ({
    screen: (top: number, bottom: number) => ({ flex: 1, paddingTop: top, paddingBottom: bottom,
        ...surface(theme, 'pane') }),
    workspace: { flex: 1, width: '100%', minWidth: 0, minHeight: 0, flexDirection: 'row', overflow: 'hidden' },
    canvas: { flexGrow: 1, flexShrink: 1, flexBasis: 0, width: 0, minWidth: 0, minHeight: 0, position: 'relative', overflow: 'hidden' },
    empty: { flex: 1, padding: theme.spacing.large, gap: theme.spacing.small },
    // The side panel sits on the window's base look, below its tiles.
    panel: { width: 360, maxWidth: '40%', minWidth: 0, flexGrow: 0, flexShrink: 0, ...surface(theme, 'pane', { edges: ['left'] }) },
    overlayPanel: { position: 'absolute', top: 0, right: 0, bottom: 0, width: '100%', maxWidth: 360,
        ...surface(theme, 'pane', { edges: ['left'] }) },
    hidden: { display: 'none' },
    // The page's own ground continues under the title and the capsule, so the controls float on the page.
    page: (image: boolean) => surface(theme, image ? 'stage' : 'page'),
    touchTitle: { flexShrink: 0, alignItems: 'center', justifyContent: 'center', minHeight: 28,
        paddingHorizontal: theme.spacing.large, _web: { userSelect: 'none' } },
    panelContent: { padding: theme.spacing.medium, gap: theme.spacing.compact },
}));
