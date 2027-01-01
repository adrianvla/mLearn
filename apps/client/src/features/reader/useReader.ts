import { useCallback, useEffect, useRef, useState } from 'react';
import { AppState } from 'react-native';
import { useFocusEffect } from 'expo-router';
import type { DocumentAnalysisBatch, DocumentAppearance, DocumentCheckpoint, DocumentContentsPage, DocumentPosition,
    DocumentWindow, OcrPage, PackageSummary, SourceAnchor } from '@mlearn/contracts';
import { failedAs, RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { text, type Said } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import { blockKey, blockPosition, byteLength, joinWindow, nextPassageOffset, positionKey, refreshedResults, type VisiblePassage } from './documentFlow';
import type { PagesReport, Visit } from './usePages';

const message = (cause: unknown) => cause instanceof Error ? cause.message : String(cause);
type Session = ReturnType<RuntimeClient['beginSourceSession']>;
type LocatedDocument = Extract<Awaited<ReturnType<RuntimeClient['returnSourceAnchor']>>,
    { type: 'document_material_source' | 'image_material_source' }>;

/** The view holds only the current bounded window and native projections. */
export function useReader(client: RuntimeClient, id: string, materialId?: string,
    reviewSessionId?: string, reviewEncounterId?: string, originalPages: boolean | null = null, proposalId?: string) {
    const [window, setWindow] = useState<DocumentWindow | null>(null);
    const [batch, setBatch] = useState<DocumentAnalysisBatch | null>(null);
    const [inView, setInView] = useState<readonly VisiblePassage[]>([]);
    const [contents, setContents] = useState<DocumentContentsPage | null>(null);
    const [languages, setLanguages] = useState<PackageSummary[]>([]);
    const [position, setPosition] = useState<DocumentPosition | null>(null);
    const [returned, setReturned] = useState<SourceAnchor | null>(null);
    const [returnedPage, setReturnedPage] = useState<OcrPage | null>(null);
    const [pending, setPending] = useState(false);
    const [analysisPending, setAnalysisPending] = useState(false);
    const [contentsPending, setContentsPending] = useState(false);
    const [error, setError] = useState<Said>('');
    const [analysisError, setAnalysisError] = useState<Failure | null>(null);
    const [contentsError, setContentsError] = useState('');
    const [saveError, setSaveError] = useState('');
    const [reload, setReload] = useState(0);
    const [analysisReload, setAnalysisReload] = useState(0);
    const [visit, setVisit] = useState<Visit | null>(null);
    /** Whether the open pages are the first or the last of the book. */
    const [edges, setEdges] = useState({ first: false, last: false });
    /** The pictures on the open pages. */
    const [pictures, setPictures] = useState<readonly string[]>([]);
    /** The side on which more of the book could not be read. */
    const [unread, setUnread] = useState<'previous' | 'next' | null>(null);
    /** The texts in view, as the viewport reported them. Null: not yet. None: only a picture is there. */
    const passages = useRef<VisiblePassage[] | null>(null);
    /** The pages that come next: their words are looked up in advance, so that no line moves once they are open. */
    const ahead = useRef<VisiblePassage[]>([]);
    const extending = useRef(new Set<'previous' | 'next'>());
    const projections = useRef(new Map<string, DocumentAnalysisBatch>());
    const fillVisible = useRef<(() => void) | null>(null);
    // Bumped by a Knowledge refresh: analyses requested before it carry stale status.
    const knowledgeGeneration = useRef(0);
    const scope = useRef<object | null>(null);
    const session = useRef<Session | null>(null);
    const operation = useRef<object | null>(null);
    const current = useRef<DocumentWindow | null>(null);
    const visible = useRef<DocumentPosition | null>(null);
    const desiredSave = useRef<DocumentCheckpoint | null>(null);
    const saveFlight = useRef<Promise<void> | null>(null);
    const saveFailure = useRef<{ sourceId: string; message: string } | null>(null);
    const contentsOwner = useRef<object | null>(null);

    const persist = useCallback((): Promise<void> => {
        const value = current.current;
        const point = visible.current;
        if (!value || !point) return Promise.resolve();
        desiredSave.current = { sourceId: value.source.id, contentRevision: value.source.contentRevision,
            appearance: value.source.appearance, position: point };
        if (saveFlight.current) return saveFlight.current;
        const active = scope.current;
        const save = async () => {
            while (desiredSave.current) {
                const checkpoint = desiredSave.current;
                desiredSave.current = null;
                try {
                    await client.checkpointDocument(checkpoint);
                    if (saveFailure.current?.sourceId === checkpoint.sourceId) saveFailure.current = null;
                    if (scope.current === active && active) setSaveError('');
                } catch (cause) {
                    saveFailure.current = { sourceId: checkpoint.sourceId, message: message(cause) };
                    if (scope.current === active && active) setSaveError(message(cause));
                    throw cause;
                }
            }
        };
        const flight = save().finally(() => { saveFlight.current = null; });
        saveFlight.current = flight;
        return flight;
    }, [client]);

    function publish(value: DocumentWindow, point?: DocumentPosition | null, inside = false) {
        const first = value.blocks[0];
        const target = point ?? value.source.position ?? (first ? blockPosition(value.source, first) : null);
        current.current = value; visible.current = target;
        passages.current = null; ahead.current = []; setInView([]);
        projections.current = new Map();
        setUnread(null);
        if (target) setVisit(previous => ({ turn: (previous?.turn ?? 0) + 1, point: target, inside }));
        setWindow(value); setPosition(target); setBatch(null);
    }

    useFocusEffect(useCallback(() => {
        const active = {}; scope.current = active;
        setSaveError(saveFailure.current?.sourceId === id ? saveFailure.current.message : '');
        const owned = client.beginSourceSession(); session.current = owned;
        const background = AppState.addEventListener('change', state => {
            if (state !== 'active' && scope.current === active)
                void persist().catch(() => { /* Save recovery remains beside Reader progress. */ });
        });
        setPending(true); setError(''); setBatch(null); setReturned(null); setReturnedPage(null); setContents(null);
        let returning: SourceAnchor | null = null;
        let image: OcrPage | null = null;
        void owned.ready.then(async () => {
            // Review owns a frozen source; ordinary Material Return follows the
            // current authored association instead.
            const result = reviewSessionId && reviewEncounterId
                ? await client.returnReviewSource(reviewSessionId, reviewEncounterId)
                : materialId ? await client.returnMaterialSource(materialId)
                : proposalId ? await client.returnMaterialProposalSource(proposalId) : null;
            if (result) {
                if (result.type === 'material_source' || result.type === 'conversation_material_source'
                    || result.window.source.id !== id)
                    throw new RuntimeError('declined', 'This source return does not match the selected document.');
                returning = result.anchor;
                if (result.type === 'image_material_source') image = result.page;
                return result.window;
            }
            return client.resumeDocument(id);
        }).then(value => {
            if (scope.current !== active || !owned.isCurrent()) return;
            let target = value.source.position;
            if (returning?.locator.kind === 'document') {
                target = { parserRevision: returning.locator.parserRevision, resource: returning.locator.resource,
                    blockId: returning.locator.blockId, offset: returning.locator.contextStart + returning.locator.selectionStart };
            }
            publish(value, target, returning !== null); setReturned(returning); setReturnedPage(image);
        }).catch((cause: unknown) => {
            if (scope.current === active && owned.isCurrent()) setError(message(cause));
        }).finally(() => { if (scope.current === active) setPending(false); });
        void client.snapshot().then(snapshot => {
            if (scope.current === active)
                setLanguages(snapshot.installedPackages.filter(item => item.capabilities.includes('read')));
        }).catch((cause: unknown) => { if (scope.current === active) setError(message(cause)); });
        return () => {
            background.remove();
            void persist().catch(() => { /* The initiating save retains visible recovery feedback on refocus. */ });
            if (scope.current === active) {
                const activeSession = session.current;
                scope.current = null; operation.current = null; contentsOwner.current = null;
                void activeSession?.cancel().catch((cause: unknown) => {
                    if (scope.current === active) setError(message(cause));
                });
            }
        };
    }, [client, id, materialId, proposalId, reviewSessionId, reviewEncounterId, reload, persist]));

    const imageMode = window?.source.format === 'images' || window?.source.format === 'pdf'
        && (originalPages ?? returnedPage !== null);
    // Until the viewport reports its passages, the landing position is the visible passage.
    function visiblePassages(value: DocumentWindow): readonly VisiblePassage[] {
        if (passages.current) return passages.current;
        const point = visible.current;
        const block = point && value.blocks.find(item => item.resource === point.resource && item.id === point.blockId);
        // The text of a picture is its description, which is not looked up.
        return point && block && !block.image ? [{ ...point, end: byteLength(block.text) }] : [];
    }
    function publishAnalysis(value: DocumentWindow, entries: Map<string, DocumentAnalysisBatch>) {
        const ordered = new Map(value.blocks.map((block, index) => [blockKey(block.resource, block.id), index]));
        const results = [...entries.values()];
        const latest = results.at(-1);
        if (!latest) { setBatch(null); return; }
        const order = (block: { resource: string; blockId: string }) => ordered.get(blockKey(block.resource, block.blockId)) ?? 0;
        const blocks = results.flatMap(item => item.blocks).sort((a, b) => order(a) - order(b) || a.start - b.start);
        setBatch({ ...latest, blocks, annotations: results.flatMap(item => item.annotations) });
    }
    useEffect(() => {
        const value = current.current;
        const owned = session.current;
        const active = scope.current;
        if (!value || !active || !owned?.isCurrent() || pending) return;
        if (imageMode) { setAnalysisPending(false); setAnalysisError(null); return; }
        const loaded: DocumentWindow = value;
        let live = true;
        let running = false;
        const entries = projections.current;
        const failed = new Map<string, Failure>();
        const valid = () => live && scope.current === active && owned.isCurrent() && projections.current === entries;
        const viewport = () => visiblePassages(loaded);
        function nextPassage(): DocumentPosition | null {
            const slices = [...entries.values()].flatMap(result => result.blocks).sort((a, b) => a.start - b.start);
            for (const passage of [...viewport(), ...ahead.current]) {
                const { resource, blockId, parserRevision } = passage;
                if (failed.has(blockKey(resource, blockId))) continue;
                const offset = nextPassageOffset(passage, slices);
                if (offset !== null) return { resource, blockId, parserRevision, offset };
            }
            return null;
        }
        async function fill() {
            if (running || !valid()) return;
            running = true;
            try {
                // The native request admits one bounded passage, analysed as one or more spans.
                // Keep one request in flight, taking the latest viewport after each reply.
                for (let point = nextPassage(); point && valid(); point = nextPassage()) {
                    const { resource, blockId } = point;
                    setAnalysisPending(viewport().some(passage => passage.resource === resource && passage.blockId === blockId));
                    try {
                        const generation = knowledgeGeneration.current;
                        const result = await client.analyzeDocument(loaded.source.id, point);
                        if (!valid()) return;
                        if (generation !== knowledgeGeneration.current) continue;
                        const { source } = loaded;
                        const slice = result.blocks.find(block => block.resource === resource && block.blockId === blockId
                            && block.start <= point.offset && block.start + byteLength(block.text) > point.offset);
                        if (!slice || result.contentRevision !== source.contentRevision || result.parserRevision !== source.parserRevision
                            || result.packageId !== source.packageId || result.packageVersion !== source.packageVersion) {
                            failed.set(blockKey(point.resource, point.blockId), { message: text('reader.lookUpFailed'), detail: null });
                            continue;
                        }
                        entries.set(positionKey({ ...point, offset: slice.start }), result);
                        publishAnalysis(loaded, entries);
                    } catch (cause) {
                        if (!valid() || failedAs(cause, 'cancelled')) return;
                        failed.set(blockKey(point.resource, point.blockId), failure(cause, text('reader.lookUpFailed')));
                    }
                }
            } finally {
                running = false;
                if (valid()) {
                    const error = viewport().map(point => failed.get(blockKey(point.resource, point.blockId))).find(Boolean);
                    setAnalysisError(error ?? null);
                    setAnalysisPending(false);
                }
            }
        }
        fillVisible.current = () => { void fill(); };
        fillVisible.current();
        return () => { live = false; fillVisible.current = null; };
    }, [client, window?.blocks, pending, analysisReload, imageMode]);

    async function change(read: () => Promise<DocumentWindow | LocatedDocument>, point?: DocumentPosition | null): Promise<boolean> {
        const active = scope.current;
        if (!active || operation.current) return false;
        const intent = {}; operation.current = intent;
        setPending(true); setError('');
        try {
            await persist();
            await session.current?.cancel();
            if (scope.current !== active || operation.current !== intent) return false;
            const owned = client.beginSourceSession(); session.current = owned;
            await owned.ready;
            if (scope.current !== active || operation.current !== intent) return false;
            const value = await read();
            if (scope.current === active && operation.current === intent && owned.isCurrent()) {
                publish('window' in value ? value.window : value, point, 'anchor' in value);
                setReturned('anchor' in value ? value.anchor : null);
                setReturnedPage('page' in value ? value.page : null);
                return true;
            }
            return false;
        } catch (cause) {
            if (scope.current === active && operation.current === intent) setError(message(cause));
            return false;
        } finally {
            if (scope.current === active && operation.current === intent) { operation.current = null; setPending(false); }
        }
    }
    function navigate(point: DocumentPosition | null) {
        return change(() => client.documentWindow(id, point), point);
    }
    function locate(anchor: SourceAnchor) {
        return change(async () => {
            const result = await client.returnSourceAnchor(anchor);
            if (result.type === 'material_source' || result.type === 'conversation_material_source'
                || result.window.source.id !== id)
                throw new RuntimeError('declined', 'This source return does not match the selected document.');
            return result;
        });
    }
    async function cancel() {
        const active = scope.current;
        operation.current = null;
        try {
            await session.current?.cancel();
            if (scope.current === active)
                setError(text('reader.loadingCancelled'));
        }
        catch (cause) { if (scope.current === active) setError(message(cause)); }
        if (scope.current === active) {
            setPending(false); setAnalysisPending(false);
        }
    }
    function onPosition(point: DocumentPosition, checkpoint: boolean, viewport?: VisiblePassage[]) {
        const value = current.current;
        if (!scope.current || !value || point.parserRevision !== value.source.parserRevision
            || !value.blocks.some(block => block.resource === point.resource && block.id === point.blockId)) return;
        visible.current = point; setPosition(point);
        if (viewport) {
            passages.current = viewport;
            setInView(viewport);
            fillVisible.current?.();
        }
        if (checkpoint) void persist().catch(() => { /* saveError is shown next to Reader progress. */ });
    }
    function onPages(report: PagesReport, turned: boolean) {
        ahead.current = report.ahead;
        setEdges(previous => previous.first === report.first && previous.last === report.last ? previous
            : { first: report.first, last: report.last });
        setPictures(previous => previous.join() === report.pictures.join() ? previous : report.pictures);
        onPosition(report.point, turned, report.passages);
    }
    /** Reads on where the loaded text ends, while the open pages stay as they are. */
    async function extend(direction: 'previous' | 'next') {
        const value = current.current, active = scope.current;
        const point = !value ? null : direction === 'next' ? value.next : value.previous && blockPosition(value.source, value.blocks[0]);
        if (!value || !active || !point || operation.current || extending.current.has(direction)) return;
        extending.current.add(direction); setUnread(null);
        try {
            const part = await client.documentPassages(id, point, direction === 'previous');
            const now = current.current;
            const edge = now && (direction === 'next' ? now.next : blockPosition(now.source, now.blocks[0]));
            if (scope.current !== active || !now || now.source.contentRevision !== part.source.contentRevision
                || positionKey(edge) !== positionKey(point)) return;
            const joined = joinWindow(now, part, direction === 'previous', visible.current);
            const shown = new Set(joined.blocks.map(block => blockKey(block.resource, block.id)));
            for (const [key, result] of projections.current)
                if (!result.blocks.some(block => shown.has(blockKey(block.resource, block.blockId)))) projections.current.delete(key);
            current.current = joined;
            setWindow(joined);
        } catch { if (scope.current === active) setUnread(direction); }
        finally { extending.current.delete(direction); }
    }
    /** Opens the page of a place, which is there at once if its text is loaded. */
    function visitPlace(point: DocumentPosition) {
        if (operation.current || !current.current?.blocks.some(block => block.resource === point.resource && block.id === point.blockId))
            return navigate(point);
        setReturned(null);
        setVisit(previous => ({ turn: (previous?.turn ?? 0) + 1, point, inside: false }));
        return Promise.resolve(true);
    }
    function appearance(value: DocumentAppearance) {
        const previous = current.current;
        if (!previous) return;
        const changed = { ...previous, source: { ...previous.source, appearance: value } };
        current.current = changed;
        setWindow(changed);
        // The renderer restores the retained visible byte before reporting its
        // post-reflow layout. This write also preserves settings on immediate exit.
        void persist().catch(() => { /* saveError provides explicit retry. */ });
    }
    async function loadContents(after: number | null = null) {
        const active = scope.current;
        const value = current.current;
        if (!active || !value) return;
        const request = {}; contentsOwner.current = request;
        setContentsPending(true); setContentsError('');
        try {
            const page = await client.documentContents(id, after);
            if (scope.current === active && contentsOwner.current === request
                && current.current?.source.parserRevision === page.parserRevision) setContents(page);
        } catch (cause) {
            if (scope.current === active && contentsOwner.current === request) setContentsError(message(cause));
        } finally {
            if (scope.current === active && contentsOwner.current === request) setContentsPending(false);
        }
    }
    async function refreshKnowledge() {
        const value = current.current;
        const active = scope.current;
        const owned = session.current;
        const entries = projections.current;
        if (!value || !active || !owned?.isCurrent() || imageMode) return;
        // The existing native analysis owner caches immutable tokenization under
        // source/package/chunk identity and refreshes Knowledge on every read.
        // Reuse that owner rather than reimplementing its status merge in React.
        const generation = ++knowledgeGeneration.current;
        const stillCurrent = () => scope.current === active && owned.isCurrent() && projections.current === entries;
        // Results touching nothing visible are dropped so they are analysed again, with current status, when shown.
        const { keep, drop } = refreshedResults(entries, visiblePassages(value));
        for (const key of drop) entries.delete(key);
        try {
            for (const key of keep) {
                const result = entries.get(key);
                const first = result?.blocks[0];
                if (!result || !first) continue;
                const refreshed = await client.analyzeDocument(result.sourceId, { parserRevision: result.parserRevision,
                    resource: first.resource, blockId: first.blockId, offset: first.start });
                // A newer refresh owns the entries now; an older reply must not overwrite its status.
                if (!stillCurrent() || generation !== knowledgeGeneration.current) return;
                // Re-insert last: publishAnalysis lets later entries win, so refreshed Knowledge beats off-screen passages.
                entries.delete(key);
                entries.set(key, refreshed);
            }
        } finally {
            // Publish even after a failed read, so dropped passages never keep their pre-claim status on screen.
            if (stillCurrent()) { publishAnalysis(value, entries); fillVisible.current?.(); }
        }
    }
    return { visit, edges, pictures, unread, onPages, extend, visitPlace, inView, window, batch, contents, languages, position, returned, returnedPage, imageMode, pending, analysisPending, contentsPending,
        error, analysisError, contentsError, saveError, persist, navigate, locate, cancel, onPosition, appearance,
        loadContents, refreshKnowledge, retry: () => setReload(value => value + 1),
        retryAnalysis: () => setAnalysisReload(value => value + 1),
        setLanguage: (packageId: string) => change(() => client.setDocumentLanguage(id, packageId)) };
}
