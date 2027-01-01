import { useEffect, useRef, useState } from 'react';
import type { Said } from '@mlearn/texts';
import { AppState } from 'react-native';
import type { DocumentPosition, DocumentRecord, ImagePageDescriptor, ImageReaderSettings, OcrAnalysisBatch,
    OcrPage, OcrProvider, OcrRect, OcrRequest } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import type { useRuntime } from '../../bootstrap/RuntimeProvider';
import { imageAnalysisWindow, pageSpread, recognitionProvider } from './imageFlow';
import { notices, type ReaderNotice } from './readerNotice';
import { failure } from '../failure';

export type ImageReaderNotice = ReaderNotice & { readonly detail: Said | null };
const noticeOf = (notice: ReaderNotice, cause?: unknown): ImageReaderNotice => {
    const mapped = cause === undefined ? null : failure(cause, notice.message);
    return { ...notice, message: mapped?.message ?? notice.message, detail: mapped?.detail ?? null };
};

/**
 * Reads a new spread at once. The native runtime admits one page job at a time, so a cancelled
 * recognition can still answer `busy` until it releases; only then wait for it and read again.
 */
async function whenReleased<T>(running: { readonly settled: Promise<void> } | null, read: () => Promise<T>): Promise<T> {
    try { return await read(); } catch (cause) {
        if (!running || !(cause instanceof RuntimeError && cause.code === 'busy')) throw cause;
        await running.settled;
        return read();
    }
}

export type PageLookup = 'fine' | 'failed' | 'too_much_text';
export type ImageReaderPage = {
    readonly descriptor: ImagePageDescriptor;
    /** Missing: the host could not deliver the picture, and the canvas treats the page like one it cannot draw. */
    readonly uri: string | null;
    readonly page: OcrPage | null;
    readonly batch: OcrAnalysisBatch | null;
    readonly analyzing: boolean;
    readonly analysisOffset: number;
    readonly lookup: PageLookup;
};
/** Why no page can be recognized: nothing is installed for the language, nothing exists on this device, or the app could not be asked. */
export type RecognitionGap = 'not_installed' | 'unavailable' | 'unasked';
export type RecognitionState = 'idle' | 'working' | 'stopped' | 'failed' | RecognitionGap;
type ImageHost = Pick<Extract<ReturnType<typeof useRuntime>, { available: true }>, 'client' | 'ocr'>;

/** Native owners retain work/evidence. React retains only the visible spread,
 * unsubmitted controls and one action identity for an uncertain transport retry.
 * Opening a page without saved recognition starts recognition automatically.
 */
export function useImageReader(host: ImageHost | null, source: DocumentRecord | undefined,
    pageIndex: number, enabled: boolean, frozen: OcrPage | null, canInterpret: boolean,
    onNavigate: (position: DocumentPosition) => Promise<boolean>) {
    const [settings, setSettings] = useState<ImageReaderSettings | null>(null);
    const [providers, setProviders] = useState<OcrProvider[] | null>(null);
    const [isUnasked, setUnasked] = useState(false);
    const [asked, setAsked] = useState(0);
    const [pages, setPages] = useState<ImageReaderPage[]>([]);
    const [pending, setPending] = useState(false);
    const [saving, setSaving] = useState(false);
    const [recognizing, setRecognizing] = useState<string | null>(null);
    const [recognitionFailed, setRecognitionFailed] = useState(false);
    const [stopped, setStopped] = useState(false);
    const stopping = useRef(false);
    const [notice, setNotice] = useState<ImageReaderNotice | null>(null);
    // A picture that arrived but could not be drawn is read from the source again; the count tells the canvas to draw anew.
    const reread = useRef(false);
    const [pictures, setPictures] = useState(0);
    const [reload, setReload] = useState(0);
    const [pageReload, setPageReload] = useState(0);
    const scope = useRef<object | null>(null);
    const currentPages = useRef(pages); currentPages.current = pages;
    const operation = useRef<{ readonly owner: object; readonly controller: AbortController;
        readonly settled: Promise<void> } | null>(null);
    /** The page a failed turn was heading to; Retry turns there again. */
    const failedTurn = useRef<number | null>(null);
    const retry = useRef<{ readonly owner: object; readonly request: OcrRequest } | null>(null);
    const attempted = useRef(new Set<string>());
    // Pages recognized by another provider are recognized again only when the learner asks:
    // a new revision would hide corrections made on the current one.
    const [upgrade, setUpgrade] = useState(false);
    const analyses = useRef(new Map<string, object>());
    const preparedPages = useRef<ImageReaderPage[] | null>(null);
    const navigating = useRef(false);
    const settingsFlight = useRef(false);
    const displayFlight = useRef<Promise<void>>(Promise.resolve());
    const sourceKey = source ? JSON.stringify([source.id, source.contentRevision, source.packageId, source.packageVersion]) : '';
    const callbacks = useRef({ navigate: onNavigate }); callbacks.current = { navigate: onNavigate };
    const provider = recognitionProvider(providers, source?.packageId);

    async function displayImage(resourceId: string, live: () => boolean = () => true) {
        const owner = scope.current;
        if (!host || !source || !owner) throw new RuntimeError('cancelled', 'Image display was cancelled.');
        // The desktop conversion slot is shared by the visible spread and the rail.
        // Each caller queues only its next page, not the rest of the spread or rail.
        const read = displayFlight.current.then(() => {
            if (scope.current !== owner || !live()) throw new RuntimeError('cancelled', 'Image display was cancelled.');
            return host.ocr.uri(source.id, resourceId);
        });
        displayFlight.current = read.then(() => undefined, () => undefined);
        return read;
    }

    /** The picture of the next page of a spread. One that cannot be delivered does not take the rest of the spread along. */
    async function spreadPicture(resourceId: string, opened: readonly ImageReaderPage[], isLast: boolean, live?: () => boolean) {
        try { return await displayImage(resourceId, live); }
        catch (cause) {
            const isRefused = cause instanceof RuntimeError && (cause.code === 'cancelled' || cause.code === 'busy');
            if (isRefused || isLast && opened.every(item => item.uri === null)) throw cause;
            return null;
        }
    }

    useEffect(() => {
        if (!host || !source || !enabled) return;
        const owner = {}; scope.current = owner;
        attempted.current = new Set();
        setSettings(null); setPages([]); setNotice(null); setPending(true);
        setRecognizing(null); setRecognitionFailed(false); setStopped(false); setUpgrade(false);
        const background = AppState.addEventListener('change', state => {
            if (state !== 'active') operation.current?.controller.abort();
        });
        void host.client.imageReaderSettings(source.id)
            .then(view => { if (scope.current === owner) setSettings(view); })
            .catch(cause => { if (scope.current === owner) setNotice(noticeOf(notices.openFailed, cause)); })
            .finally(() => { if (scope.current === owner) setPending(false); });
        return () => {
            background.remove();
            if (scope.current === owner) {
                scope.current = null; analyses.current.clear(); retry.current = null; preparedPages.current = null;
                operation.current?.controller.abort(); operation.current = null;
            }
        };
    }, [host, sourceKey, enabled, reload]);
    // Pages are shown while this is still being asked, and also when it cannot be answered.
    useEffect(() => {
        if (!host || !sourceKey || !enabled) return;
        let live = true;
        setProviders(null); setUnasked(false);
        host.ocr.providers().then(available => { if (live) setProviders(available); }, () => { if (live) setUnasked(true); });
        return () => { live = false; };
    }, [host, sourceKey, enabled, reload, asked]);

    const indices = settings && source?.totalPages
        ? pageSpread(pageIndex, source.totalPages, settings.paired, settings.firstPageSingle) : [];
    const spreadKey = indices.join(',');
    function update(resource: string, change: (page: ImageReaderPage) => ImageReaderPage) {
        setPages(value => value.map(page => page.descriptor.resourceId === resource ? change(page) : page));
    }
    async function analyze(page: OcrPage, offset = 0) {
        if (!host) return;
        const owner = scope.current;
        if (!owner) return;
        const selected = imageAnalysisWindow(page, offset);
        const token = {}; analyses.current.set(page.resourceId, token);
        update(page.resourceId, item => ({ ...item,
            batch: item.page?.ocrRevision === page.ocrRevision && item.analysisOffset === offset ? item.batch : null,
            analyzing: selected.ids.length > 0,
            analysisOffset: offset, lookup: selected.total && !selected.ids.length ? 'too_much_text' : 'fine' }));
        if (!selected.ids.length) return;
        try {
            const batch = await host.client.analyzeOcr(page, selected.ids);
            if (scope.current === owner && analyses.current.get(page.resourceId) === token)
                update(page.resourceId, item => item.page?.ocrRevision === page.ocrRevision
                    ? { ...item, batch, analyzing: false } : item);
        } catch {
            if (scope.current === owner && analyses.current.get(page.resourceId) === token)
                update(page.resourceId, item => ({ ...item, analyzing: false, lookup: 'failed' }));
        }
    }
    async function receive(raw: OcrPage, original = false) {
        if (!host) return;
        const owner = scope.current;
        analyses.current.delete(raw.resourceId);
        update(raw.resourceId, item => ({ ...item, page: raw, batch: item.page?.ocrRevision === raw.ocrRevision ? item.batch : null, analyzing: canInterpret && !original, lookup: 'fine' }));
        try {
            const interpreted = canInterpret && !original ? await host.client.postprocessOcr(raw) : raw;
            if (!owner || scope.current !== owner) return;
            update(raw.resourceId, item => ({ ...item, page: interpreted }));
            await analyze(interpreted);
        } catch {
            if (scope.current === owner)
                update(raw.resourceId, item => ({ ...item, lookup: 'failed', analyzing: false }));
        }
    }
    useEffect(() => {
        const owner = scope.current;
        if (!host || !source || !enabled || !settings || !indices.length || !owner) return;
        let live = true;
        setPending(true); setNotice(null); failedTurn.current = null;
        const again = reread.current; reread.current = false;
        const previous = again ? [] : preparedPages.current ?? currentPages.current;
        preparedPages.current = null;
        void (async () => {
            // Cancel the departing spread's recognition; the new spread does not wait for it.
            const running = operation.current;
            running?.controller.abort();
            const read = async () => {
                const loaded: ImageReaderPage[] = [];
                for (const index of indices) {
                    const retained = previous.find(item => item.descriptor.pageIndex === index);
                    if (retained) loaded.push(retained);
                    else {
                        const descriptor = await host.client.imagePage(source.id, index);
                        const uri = await spreadPicture(descriptor.resourceId, loaded, index === indices.at(-1), () => live);
                        const original = frozen?.resourceId === descriptor.resourceId ? frozen : null;
                        const page = original ?? await host.client.readOcr(source.id, descriptor.resourceId);
                        if (page && page.contentRevision !== source.contentRevision)
                            throw new RuntimeError('protocol', 'Cached recognition belongs to a different source revision.');
                        loaded.push({ descriptor, uri, page, batch: null, analyzing: false, analysisOffset: 0, lookup: 'fine' });
                    }
                }
                return loaded;
            };
            const loaded = await whenReleased(running, read);
            if (!live || scope.current !== owner) return;
            setPages(loaded);
            if (again) setPictures(value => value + 1);
            for (const item of loaded) {
                if (item.page && !item.batch) void receive(item.page, item.page === frozen);
            }
        })().catch(cause => { if (live && scope.current === owner) setNotice(noticeOf(notices.pagesFailed, cause)); })
            .finally(() => { if (live && scope.current === owner) setPending(false); });
        return () => { live = false; };
    }, [host, sourceKey, enabled, spreadKey, settings === null, frozen, canInterpret, pageReload]);

    async function changeSettings(change: Partial<ImageReaderSettings>) {
        if (!host || !source || !settings || settingsFlight.current) return;
        const owner = scope.current;
        settingsFlight.current = true; setSaving(true); setNotice(null); failedTurn.current = null;
        try {
            const accepted = await host.client.saveImageReaderSettings(source.id, { ...settings, ...change });
            if (scope.current === owner) setSettings(accepted);
        } catch (cause) { if (scope.current === owner) setNotice(noticeOf(notices.settingsFailed, cause)); }
        finally { settingsFlight.current = false; if (scope.current === owner) setSaving(false); }
    }
    async function recognize(resourceId: string, crop: OcrRect | null = null, retryAction = false) {
        if (!host || !source || operation.current) return;
        const owner = scope.current;
        if (!owner) return;
        let request: OcrRequest;
        if (retryAction && retry.current?.owner === owner) request = retry.current.request;
        else {
            if (!provider) return;
            request = host.client.prepareOcr(source, resourceId, provider, [], crop);
        }
        attempted.current.add(resourceId);
        const controller = new AbortController();
        let settle = () => {};
        const work = { owner, controller, settled: new Promise<void>(resolve => { settle = resolve; }) };
        operation.current = work;
        retry.current = { owner, request }; setRecognizing(resourceId); setRecognitionFailed(false); setStopped(false);
        try {
            if (retryAction) {
                const recovery = await host.client.ocrRecovery(request);
                if (scope.current !== owner || controller.signal.aborted) return;
                if (recovery.state === 'completed') {
                    retry.current = null;
                    await receive(recovery.page);
                    return;
                }
                if (recovery.state === 'cancelled') {
                    const original = providers?.find(value => value.id === request.providerId);
                    if (!original) throw new RuntimeError('unavailable', 'The original recognition provider is unavailable.');
                    request = host.client.prepareOcr(source, request.resourceId, original, request.recognitionLanguages, request.crop);
                    retry.current = { owner, request };
                }
            }
            const result = await host.ocr.recognize(request, controller.signal);
            if (scope.current === owner) {
                retry.current = null;
                await receive(result);
            }
        } catch (cause) {
            const stoppedByLearner = controller.signal.aborted && stopping.current;
            if (controller.signal.aborted && !stoppedByLearner) attempted.current.delete(resourceId);
            if (scope.current === owner) {
                if (controller.signal.aborted) retry.current = null;
                if (stoppedByLearner) setStopped(true);
                else if (!(controller.signal.aborted && cause instanceof RuntimeError && cause.code === 'cancelled'))
                    setRecognitionFailed(true);
            }
        } finally {
            stopping.current = false;
            if (operation.current === work) { operation.current = null; setRecognizing(null); }
            settle();
        }
    }
    // One page at a time: each completion re-renders and admits the next
    // unrecognized page of the visible spread. A failed page waits for an
    // explicit retry; a page whose work was cancelled restarts when shown again.
    useEffect(() => {
        if (!enabled || pending || recognizing || !provider || operation.current) return;
        // While a turn settles, the pages are still those of the spread just left.
        if (pages.map(item => item.descriptor.pageIndex).join(',') !== spreadKey) return;
        const next = pages.find(item => (!item.page || upgrade && item.page.provider.id !== provider.id)
            && !attempted.current.has(item.descriptor.resourceId));
        if (next) void recognize(next.descriptor.resourceId);
    }, [enabled, pending, recognizing, provider?.id, pages, spreadKey, upgrade]);
    const outdated = !!provider && pages.some(item => item.page && item.page.provider.id !== provider.id);

    function go(direction: 'previous' | 'next') {
        if (!indices.length) return Promise.resolve();
        return turnTo(direction === 'next' ? indices[indices.length - 1] + 1 : indices[0] - 1);
    }
    /** Shows the spread holding `index`, any page of the collection. */
    async function turnTo(index: number) {
        if (!host || !source || !settings || navigating.current) return;
        if (index < 0 || index >= (source.totalPages ?? 0) || indices.includes(index)) return;
        const owner = scope.current;
        navigating.current = true; setPending(true); setNotice(null); failedTurn.current = null;
        const running = operation.current;
        running?.controller.abort();
        try {
            // Do not checkpoint a spread of which nothing can be displayed.
            const prepared = await whenReleased(running, async () => {
                const spread: ImageReaderPage[] = [];
                const targets = pageSpread(index, source.totalPages ?? 0, settings.paired, settings.firstPageSingle);
                for (const target of targets) {
                    const descriptor = await host.client.imagePage(source.id, target);
                    const uri = await spreadPicture(descriptor.resourceId, spread, target === targets.at(-1));
                    const page = await host.client.readOcr(source.id, descriptor.resourceId);
                    spread.push({ descriptor, uri, page, batch: null, analyzing: false, analysisOffset: 0, lookup: 'fine' });
                }
                return spread;
            });
            if (!owner || scope.current !== owner) return;
            preparedPages.current = prepared;
            const target = prepared.find(item => item.descriptor.pageIndex === index);
            if (target && !await callbacks.current.navigate(target.descriptor.position)) preparedPages.current = null;
        } catch (cause) {
            // The current spread is still on screen; only the turn failed.
            if (scope.current === owner) { failedTurn.current = index; setNotice(noticeOf(notices.pageTurnFailed, cause)); }
        }
        finally { navigating.current = false; if (scope.current === owner) setPending(false); }
    }
    async function navigate(position: DocumentPosition) {
        operation.current?.controller.abort();
        return callbacks.current.navigate(position);
    }
    async function refreshKnowledge() {
        for (const item of currentPages.current)
            if (item.page && item.batch) await analyze(item.page, item.analysisOffset);
    }
    // A page just left can still hold the recognizer while it is being cancelled; the pages on screen wait for it.
    const working = pages.find(item => item.descriptor.resourceId === recognizing)?.descriptor.resourceId ?? null;
    const waiting = recognizing ? pages.map(item => item.descriptor.resourceId).filter((id, index) =>
        id !== working && !pages[index].page && !attempted.current.has(id)) : [];
    const unrecognized = pages.some(item => !item.page);
    const gap: RecognitionGap | null = isUnasked ? 'unasked' : !providers || provider ? null : providers.length ? 'not_installed' : 'unavailable';
    const recognition: RecognitionState = working || waiting.length ? 'working'
        : recognitionFailed ? 'failed'
        : stopped && unrecognized ? 'stopped'
        : gap && unrecognized ? gap
        : 'idle';
    const recognizingIndex = pages.findIndex(item => item.descriptor.resourceId === (working ?? waiting[0]));
    return { pages, settings, provider, working, waiting, pending, saving, recognizing, recognition, gap, notice, indices, outdated,
        recognizeAgain: () => {
            for (const item of pages) if (item.page && item.page.provider.id !== provider?.id) attempted.current.delete(item.descriptor.resourceId);
            setUpgrade(true);
        },
        progress: recognizingIndex >= 0 ? { current: recognizingIndex + 1, total: pages.length } : null,
         changeSettings, recognize, go, turnTo, navigate, refreshKnowledge, analyze, receive, displayImage,
        cancel: () => operation.current?.controller.abort(),
        stop: () => { if (operation.current) { stopping.current = true; operation.current.controller.abort(); } },
        retry: () => {
            const previous = retry.current;
            const turn = failedTurn.current;
            setRecognitionFailed(false); setStopped(false);
            if (isUnasked) {
                setAsked(value => value + 1);
                if (!notice) return;
            }
            if (turn !== null) void turnTo(turn);
            else if (previous) void recognize(previous.request.resourceId, previous.request.crop, true);
            // A failed pixel load already has accepted settings. Retry that
            // spread directly, rather than depending on a transient null
            // settings render during full initialization.
            else if (settings) { attempted.current = new Set(); setPageReload(value => value + 1); }
            else setReload(value => value + 1);
        },
        pictures, rereadPictures: () => { reread.current = true; setPageReload(value => value + 1); },
        retryLookup: () => { for (const item of pages) if (item.lookup === 'failed' && item.page) void receive(item.page, item.page === frozen); },
    };
}
