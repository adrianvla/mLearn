'use dom';

import { memo, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode, type Ref } from 'react';
import { useDOMImperativeHandle, type DOMImperativeFactory, type DOMProps } from 'expo/dom';
import type { DocumentAnalysisBatch, DocumentAppearance, DocumentBlock, DocumentFlow, DocumentPosition, ImageReaderSettings } from '@mlearn/contracts';
import { DocumentFigure, DocumentWord, InlineDocumentBlock, DocumentWordContent, type InlineDocumentFlow, type TextAnchor, type TextBounds } from '@mlearn/ui/document';
import { blockKey, byteLength, documentSegments, sliceSegments, type VisiblePassage } from './documentFlow';
import { layoutSpread } from './imageFlow';
import { cutAfterPage, cutBeforePage, passageGap, pictureRoom, sheetFor, type Piece, type Sheet } from './pageFlow';
import { usePageTurns } from './pageTurns';
import { usePages, type PageSheet, type PagesReport, type Visit } from './usePages';
import type { SourceThumbnail } from '@mlearn/ui/source-preview';
import { text, worded, type Language, type Said } from '@mlearn/texts';
import { TextsProvider, useTexts } from '@mlearn/texts/react';
import type { DocumentWriting } from '@mlearn/ui/writing';

export type DocumentCanvasRef = {
    measure: DOMImperativeFactory[string];
    restoreFocus: () => void;
    turn: DOMImperativeFactory[string];
};
/** How a text is shown in pages; without it the text scrolls. */
export type TextPages = Pick<ImageReaderSettings, 'fit' | 'paired' | 'firstPageSingle' | 'direction'> & {
    readonly visit: Visit;
    /** Whether the book goes on outside the given blocks. */
    readonly before: boolean;
    readonly after: boolean;
};
export type DocumentDisplay = InlineDocumentFlow & {
    readonly background: string;
    readonly muted: string;
    readonly selection: string;
    readonly writing: DocumentWriting;
    /** The language of the interface: a web view has a tree of its own. */
    readonly language: Language;
    readonly textScale: number;
    readonly caption: Parameters<typeof DocumentFigure>[0]['caption'];
};
export type DocumentImageView = { readonly resourceId: string; readonly uri: string | null; readonly error: Said };
type Selection = { readonly resource: string; readonly blockId: string; readonly start: number; readonly end: number };

const flowOf = (block: DocumentBlock, writingMode: DocumentAppearance['writingMode']): DocumentFlow =>
    writingMode === 'horizontal' ? 'horizontal-tb'
        // Keep explicitly horizontal content readable within the vertical track.
        : writingMode === 'vertical' ? block.writingMode === 'horizontal-tb' ? 'horizontal-tb' : 'vertical-rl'
        : block.writingMode ?? 'horizontal-tb';
const ground = (display: DocumentDisplay): CSSProperties => ({ position: 'absolute', inset: 0, background: display.background,
    color: display.color, boxSizing: 'border-box', overscrollBehavior: 'contain' });
/** The box of one passage inside a page or a scrolled text whose own lines run in `around`. */
const passageBox = (own: DocumentFlow, around: DocumentFlow): CSSProperties => ({ flexShrink: 0, minWidth: 0, writingMode: own,
    width: own === 'horizontal-tb' ? around === 'horizontal-tb' ? '100%' : 'fit-content' : 'max-content',
    maxWidth: own === 'horizontal-tb' ? '100%' : undefined, height: own === 'horizontal-tb' ? undefined : '100%' });
type DrawPassage = (block: DocumentBlock, piece: Piece | null, onPicture: () => void, room?: ReturnType<typeof pictureRoom>) => ReactNode;

/** Specialist content boundary only. No runtime client, host APIs, stores,
 * language execution or native-module scripting bridge enter this WebView.
 */
export default function DocumentCanvas({ ref, identity, parserRevision, blocks, batch, appearance, target, pages, inspecting,
    selection, images, display, onPosition, onPages, onNeed, onInspect, onMeasured, onImageError, onThumbnail, onNavigate }: {
    readonly ref?: Ref<DocumentCanvasRef>;
    readonly dom?: DOMProps;
    readonly identity: string;
    readonly parserRevision: string;
    readonly blocks: DocumentBlock[];
    readonly batch: DocumentAnalysisBatch | null;
    readonly appearance: DocumentAppearance;
    readonly target: DocumentPosition | null;
    readonly pages: TextPages | null;
    readonly inspecting: boolean;
    readonly selection: Selection | null;
    readonly images: DocumentImageView[];
    readonly display: DocumentDisplay;
    readonly onPosition: (identity: string, position: DocumentPosition, checkpoint: boolean, passages: VisiblePassage[]) => Promise<void>;
    readonly onPages: (identity: string, report: PagesReport, turned: boolean) => Promise<void>;
    readonly onNeed: (identity: string, direction: 'previous' | 'next') => Promise<void>;
    readonly onInspect: (identity: string, occurrence: number, resource: string, blockId: string, tokenStart: number, bounds: TextBounds) => Promise<void>;
    readonly onMeasured: (identity: string, occurrence: number, request: number, bounds: TextBounds) => Promise<void>;
    readonly onImageError: (identity: string, resourceId: string) => Promise<void>;
    readonly onThumbnail: (identity: string, resourceId: string, thumbnail: SourceThumbnail) => Promise<void>;
    readonly onNavigate: (identity: string, direction: 'previous' | 'next') => Promise<void>;
}) {
    const activeAnchor = useRef<TextAnchor | null>(null);
    const activeOccurrence = useRef(0);
    const stopAnchor = useRef<(() => void) | null>(null);
    const turn = useRef<((direction: 'previous' | 'next') => void) | null>(null);

    useDOMImperativeHandle<DocumentCanvasRef>(ref ?? null, () => ({
        measure(request) {
            if (typeof request !== 'number') return;
            const occurrence = activeOccurrence.current;
            activeAnchor.current?.measure(bounds => { void onMeasured(identity, occurrence, request, bounds); });
        },
        restoreFocus() { activeAnchor.current?.restoreFocus(); },
        turn(direction) { if (direction === 'previous' || direction === 'next') turn.current?.(direction); },
    }), [identity, onMeasured]);
    useEffect(() => () => { stopAnchor.current?.(); }, []);
    useEffect(() => {
        stopAnchor.current?.(); stopAnchor.current = null; activeAnchor.current = null;
    }, [identity]);
    useEffect(() => {
        if (!inspecting) { stopAnchor.current?.(); stopAnchor.current = null; }
    }, [inspecting]);
    function activate(resource: string, blockId: string, start: number, anchor: TextAnchor) {
        stopAnchor.current?.();
        const occurrence = ++activeOccurrence.current;
        activeAnchor.current = anchor;
        stopAnchor.current = anchor.subscribe?.(() => anchor.measure(bounds => { void onMeasured(identity, occurrence, 0, bounds); })) ?? null;
        void onInspect(identity, occurrence, resource, blockId, start,
            { x: anchor.x, y: anchor.y, width: anchor.width, height: anchor.height, line: anchor.line });
    }
    const draw: DrawPassage = (block, piece, onPicture, room) => {
        if (block.image) {
            const { resourceId, alt } = block.image;
            const image = images.find(item => item.resourceId === resourceId);
            return <DocumentFigure uri={image?.uri ?? null} alt={alt} error={image?.error ?? ''} room={room}
                caption={display.caption} writing={display.writing} muted={display.muted} onLoad={onPicture}
                onError={() => { void onImageError(identity, resourceId); }}
                onThumbnail={thumbnail => { void onThumbnail(identity, resourceId, thumbnail); }} />;
        }
        const segments = documentSegments(block, batch?.blocks ?? []);
        return <InlineDocumentBlock appearance={appearance} flow={flowOf(block, appearance.writingMode)} display={display} kind={block.kind}
            page={piece?.start ? null : block.page}>
            <DocumentWordContent documentFlow={display} segments={(piece ? sliceSegments(segments, piece.start, piece.end) : segments).map(segment => ({
                text: segment.text,
                reading: segment.reading ? { text: segment.reading.text, attribution: worded(display.language, text('reader.publisherReading')).text } : undefined,
                content: segment.phrases.map(phrase => {
                    const token = phrase.token;
                    const selected = selection?.resource === block.resource && selection.blockId === block.id
                        && phrase.start < selection.end && phrase.end > selection.start;
                    const source = <span data-source-start={phrase.start} data-source-end={phrase.end}
                        style={{ background: selected ? display.selection : undefined }}>{phrase.text}</span>;
                    if (!token || token.content.kind === 'text') return <span key={phrase.start}>{source}</span>;
                    const status = token.content.kind === 'no_entry' ? undefined : batch?.annotations.find(item => item.resource === block.resource && item.blockId === block.id
                        && item.tokenStart === token.start)?.status ?? 'untracked';
                    // Authored readings wrap occurrences; inferred readings are
                    // displayed only on a whole uncovered token.
                    return <DocumentWord key={phrase.start} text={phrase.text} label={token.displayText ?? token.text} display={display} highlighted={selected}
                        presentation={phrase.text === token.text
                            ? segment.reading && token.presentation ? { ...token.presentation, readings: [] } : token.presentation
                            : phrase.cut && token.presentation ? { ...token.presentation, readings: [], levels: [] } : undefined}
                        status={status} onActivate={anchor => activate(block.resource, block.id, token.start, anchor)}
                        sourceStart={phrase.start} />;
                }),
            }))} />
            {!block.text ? <span role="status" style={{ color: display.muted }}>{worded(display.language, text(block.page === null ? 'reader.noTextHere' : 'reader.noTextOnPage')).text}</span> : null}
        </InlineDocumentBlock>;
    };
    return <TextsProvider value={display.language}>{pages ? <PagedText ref={turn} pages={pages} parserRevision={parserRevision} blocks={blocks} batch={batch} appearance={appearance}
            selection={selection} images={images} display={display} draw={draw}
            onPages={(report, turned) => { void onPages(identity, report, turned); }} onNeed={direction => { void onNeed(identity, direction); }} />
        : <ScrolledText identity={identity} parserRevision={parserRevision} blocks={blocks} batch={batch} appearance={appearance} target={target}
            display={display} draw={draw} onPosition={onPosition} onNavigate={onNavigate} />}</TextsProvider>;
}

function ScrolledText({ identity, parserRevision, blocks, batch, appearance, target, display, draw, onPosition, onNavigate }: {
    readonly identity: string;
    readonly parserRevision: string;
    readonly blocks: readonly DocumentBlock[];
    readonly batch: DocumentAnalysisBatch | null;
    readonly appearance: DocumentAppearance;
    readonly target: DocumentPosition | null;
    readonly display: DocumentDisplay;
    readonly draw: DrawPassage;
    readonly onPosition: (identity: string, position: DocumentPosition, checkpoint: boolean, passages: VisiblePassage[]) => Promise<void>;
    readonly onNavigate: (identity: string, direction: 'previous' | 'next') => Promise<void>;
}) {
    const viewport = useRef<HTMLDivElement>(null);
    const nodes = useRef(new Map<string, HTMLDivElement>());
    const frame = useRef<number | null>(null);
    const callback = useRef(onPosition);
    callback.current = onPosition;
    const lastPosition = useRef(target);
    const pendingCheckpoint = useRef(false);

    useEffect(() => () => { if (frame.current !== null) cancelAnimationFrame(frame.current); }, []);
    const flow = (block: DocumentBlock) => flowOf(block, appearance.writingMode);
    const firstFlow = appearance.writingMode === 'vertical' ? 'vertical-rl'
        : blocks[0] ? flow(blocks[0]) : 'horizontal-tb';
    function visibleRect(rect: DOMRect, box: DOMRect) {
        return rect.width > 0 && rect.height > 0 && rect.bottom > box.top + 1 && rect.top < box.bottom - 1
            && rect.right > box.left + 1 && rect.left < box.right - 1;
    }
    /** Find a visible source boundary, not the first token or
     * display column. Range subdivision avoids one DOM node per character.
     * Reading text is excluded by traversing source-marked leaves only.
     */
    function visibleText(node: Element, box: DOMRect, edge: 'start' | 'end'): number | null {
        const leaves = [...node.querySelectorAll<HTMLElement>('[data-source-start]')];
        if (edge === 'end') leaves.reverse();
        for (const leaf of leaves) {
            const text = leaf.firstChild;
            if (!(text instanceof globalThis.Text)) continue;
            const offsets = [0];
            let units = 0;
            for (const char of text.data) { units += char.length; offsets.push(units); }
            const range = document.createRange();
            const intersects = (start: number, end: number) => {
                range.setStart(text, offsets[start]); range.setEnd(text, offsets[end]);
                return [...range.getClientRects()].some(rect => visibleRect(rect, box));
            };
            let start = 0, end = offsets.length - 1;
            if (!end || !intersects(start, end)) continue;
            while (end - start > 1) {
                const middle = Math.floor((start + end) / 2);
                if (edge === 'start' ? intersects(start, middle) : !intersects(middle, end)) end = middle;
                else start = middle;
            }
            return Number(leaf.dataset.sourceStart) + byteLength(text.data.slice(0, offsets[edge === 'start' ? start : end]));
        }
        return null;
    }
    function report(checkpoint: boolean) {
        pendingCheckpoint.current ||= checkpoint;
        if (frame.current !== null) return;
        frame.current = requestAnimationFrame(() => {
            frame.current = null;
            const container = viewport.current;
            if (!container) return;
            const box = container.getBoundingClientRect();
            let leading: DocumentPosition | undefined;
            const passages: VisiblePassage[] = [];
            for (const block of blocks) {
                const node = nodes.current.get(blockKey(block.resource, block.id));
                if (!node || !visibleRect(node.getBoundingClientRect(), box)) continue;
                const start = block.image ? null : visibleText(node, box, 'start');
                const point = { parserRevision, resource: block.resource, blockId: block.id, offset: start ?? 0 };
                leading ??= point;
                const end = start === null ? null : visibleText(node, box, 'end');
                if (end !== null && end > point.offset) passages.push({ ...point, end });
            }
            const commit = pendingCheckpoint.current;
            pendingCheckpoint.current = false;
            if (leading) {
                lastPosition.current = leading;
                void callback.current(identity, leading, commit, passages);
            }
        });
    }
    function restore(point: DocumentPosition | null) {
        if (!point) return;
        const container = viewport.current;
        const block = nodes.current.get(blockKey(point.resource, point.blockId));
        if (!container || !block) return;
        let rect = block.getBoundingClientRect();
        for (const leaf of block.querySelectorAll<HTMLElement>('[data-source-start]')) {
            if (point.offset === 0) break;
            const start = Number(leaf.dataset.sourceStart);
            const end = Number(leaf.dataset.sourceEnd);
            if (point.offset < start || point.offset >= end) continue;
            const text = leaf.firstChild;
            if (!(text instanceof globalThis.Text)) continue;
            let bytes = start, units = 0;
            for (const char of text.data) {
                if (bytes >= point.offset) break;
                bytes += byteLength(char); units += char.length;
            }
            const range = document.createRange();
            range.setStart(text, units);
            const scalar = text.data.codePointAt(units) ?? 0;
            range.setEnd(text, Math.min(text.length, units + (scalar > 0xffff ? 2 : 1)));
            rect = range.getBoundingClientRect();
            break;
        }
        const box = container.getBoundingClientRect();
        container.scrollTop += rect.top - box.top - 24;
        container.scrollLeft += firstFlow === 'vertical-rl'
            ? rect.right - box.right + 24 : rect.left - box.left - 24;
    }
    const layoutKey = JSON.stringify([identity, blocks.map(block => [block.resource, block.id]), appearance, display.textScale, display.writing,
        batch?.blocks.map(block => [block.resource, block.blockId, block.start, byteLength(block.text)])]);
    useLayoutEffect(() => {
        lastPosition.current = target;
        restore(target);
        const container = viewport.current;
        if (!container) return;
        const observer = new ResizeObserver(() => { restore(lastPosition.current); report(true); });
        observer.observe(container);
        return () => observer.disconnect();
    }, [layoutKey]);
    useEffect(() => {
        const container = viewport.current;
        if (!container) return;
        const finished = () => report(true);
        container.addEventListener('scrollend', finished);
        return () => container.removeEventListener('scrollend', finished);
    }, [layoutKey]);
    return <div ref={viewport} role="document" aria-label={useTexts()(text('reader.documentText'))} tabIndex={0}
        onScroll={() => report(false)} onPointerUp={() => report(true)} onKeyUp={() => report(true)}
        onBlur={() => report(true)}
        onKeyDown={event => {
            if (event.target !== viewport.current || event.altKey || event.ctrlKey || event.metaKey) return;
            if (event.key === 'PageDown' || event.key === 'PageUp') {
                event.preventDefault();
                const container = viewport.current;
                if (!container) return;
                const direction = event.key === 'PageDown' ? 1 : -1;
                const horizontal = firstFlow !== 'horizontal-tb';
                const before = horizontal ? container.scrollLeft : container.scrollTop;
                container.scrollBy(horizontal
                    ? { left: direction * container.clientWidth * 0.85 * (firstFlow === 'vertical-rl' ? -1 : 1) }
                    : { top: direction * container.clientHeight * 0.85 });
                if (before === (horizontal ? container.scrollLeft : container.scrollTop))
                    void onNavigate(identity, direction === 1 ? 'next' : 'previous');
                report(true);
            }
        }}
        style={{ ...ground(display), overflow: 'auto', padding: 24,
            writingMode: firstFlow, display: 'flex', flexDirection: 'column', alignItems: 'start', gap: 24 }}>
        {blocks.map(block => <div key={blockKey(block.resource, block.id)}
            ref={node => { const key = blockKey(block.resource, block.id); if (node) nodes.current.set(key, node); else nodes.current.delete(key); }}
            style={passageBox(flow(block), firstFlow)}>
            {draw(block, null, () => { restore(lastPosition.current); report(true); })}
        </div>)}
    </div>;
}

/** One page. What it holds is measured in the frame it is drawn in, before anything of it can be seen. */
const TextPage = memo(function TextPage({ sheet, size, line, left, shown, flows, draw, onPicture }: {
    readonly sheet: PageSheet;
    readonly size: Sheet;
    readonly line: number;
    readonly left: number;
    readonly shown: boolean;
    readonly flows: readonly DocumentFlow[];
    readonly draw: DrawPassage;
    readonly onPicture: (resourceId: string) => void;
    /** Everything drawn that is not part of the sheet; the page is drawn again only when it changes. */
    readonly look: string;
}) {
    const content = useRef<HTMLDivElement>(null);
    const around = sheet.role === 'before' ? flows[flows.length - 1] : flows[0];
    useLayoutEffect(() => {
        const node = content.current;
        if (!node || !sheet.settle) return;
        sheet.settle(sheet.role === 'before'
            ? cutBeforePage(node, sheet.pieces, flows, around === 'horizontal-tb' ? node.clientHeight : node.clientWidth)
            : cutAfterPage(node, sheet.pieces, flows));
    });
    return <div data-page={shown ? 'open' : sheet.role} aria-hidden={!shown || undefined}
        style={{ position: 'absolute', top: 0, left, width: size.width, height: size.height, overflow: 'hidden', contain: 'strict', visibility: shown ? 'visible' : 'hidden' }}>
        <div ref={content} style={{ position: 'absolute', inset: size.margin, writingMode: around,
            display: 'flex', flexDirection: 'column', alignItems: 'start', gap: passageGap }}>
            {sheet.pieces.map((piece, index) => <div key={blockKey(piece.block.resource, piece.block.id)} style={passageBox(piece.block.image ? 'horizontal-tb' : flows[index], around)}>
                {draw(piece.block, piece, () => { if (piece.block.image) onPicture(piece.block.image.resourceId); },
                    pictureRoom(sheet.pieces, index, size, line, around === 'horizontal-tb'))}
            </div>)}
        </div>
    </div>;
}, (before, after) => before.look === after.look && before.shown === after.shown && before.left === after.left && before.line === after.line
    && before.size.width === after.size.width && before.size.height === after.size.height && before.size.margin === after.size.margin
    && before.sheet.stamp === after.sheet.stamp && before.sheet.role === after.sheet.role
    && !before.sheet.settle === !after.sheet.settle);

function PagedText({ ref, pages, parserRevision, blocks, batch, appearance, selection, images, display, draw, onPages, onNeed }: {
    readonly ref: Ref<((direction: 'previous' | 'next') => void) | null>;
    readonly pages: TextPages;
    readonly parserRevision: string;
    readonly blocks: readonly DocumentBlock[];
    readonly batch: DocumentAnalysisBatch | null;
    readonly appearance: DocumentAppearance;
    readonly selection: Selection | null;
    readonly images: readonly DocumentImageView[];
    readonly display: DocumentDisplay;
    readonly draw: DrawPassage;
    readonly onPages: (report: PagesReport, turned: boolean) => void;
    readonly onNeed: (direction: 'previous' | 'next') => void;
}) {
    const root = useRef<HTMLDivElement>(null);
    const [size, setSize] = useState({ width: 0, height: 0 });
    const [pictures, setPictures] = useState<ReadonlySet<string>>(new Set());
    useLayoutEffect(() => {
        const node = root.current;
        if (!node) return;
        const measure = () => setSize(previous => previous.width === node.clientWidth && previous.height === node.clientHeight
            ? previous : { width: node.clientWidth, height: node.clientHeight });
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(node);
        return () => observer.disconnect();
    }, []);
    const letter = appearance.fontSize * display.textScale;
    const opening = blocks.find(block => block.resource === pages.visit.point.resource && block.id === pages.visit.point.blockId) ?? blocks[0];
    const { sheet, double } = sheetFor(size, pages.paired, pages.fit === 'width', letter, letter * appearance.lineHeight,
        opening !== undefined && flowOf(opening, appearance.writingMode) !== 'horizontal-tb');
    const analyses = useMemo(() => {
        const keys = new Map<string, { lines: string; colors: string }>();
        for (const item of batch?.blocks ?? []) {
            const key = blockKey(item.resource, item.blockId), entry = keys.get(key) ?? { lines: '', colors: '' };
            entry.lines += `${item.start}:${byteLength(item.text)}:${item.tokens.map(token => token.presentation?.readings.length ?? 0).join('')} `;
            keys.set(key, entry);
        }
        for (const item of batch?.annotations ?? []) {
            const entry = keys.get(blockKey(item.resource, item.blockId));
            if (entry) entry.colors += `${item.tokenStart}:${item.status} `;
        }
        return keys;
    }, [batch]);
    const textKey = useCallback((block: DocumentBlock) => `${block.readings.length} ${analyses.get(blockKey(block.resource, block.id))?.lines ?? ''}${
        block.image && pictures.has(block.image.resourceId) ? 'drawn' : ''}`, [analyses, pictures]);
    const book = usePages({ blocks, parserRevision, before: pages.before, after: pages.after, visit: pages.visit, sheet, double,
        alone: pages.firstPageSingle, textKey, layout: JSON.stringify([sheet, appearance, display.textScale, display.writing,
            display.inlineLevelScale === null, display.starCollapse]), onReport: onPages, onNeed });
    const turn = (direction: 'previous' | 'next') => {
        const node = root.current;
        // The word that has the focus goes with its page.
        if (node && node !== node.ownerDocument.activeElement && node.contains(node.ownerDocument.activeElement)) node.focus({ preventScroll: true });
        book.turn(direction);
    };
    useImperativeHandle(ref, () => turn);
    const rtl = pages.direction === 'rtl';
    usePageTurns(root, rtl, turn);
    const { frames } = layoutSpread(Array.from({ length: book.count }, () => sheet), size, 'height', 0);
    const palette = JSON.stringify([display, selection]);
    let open = 0;
    return <div ref={root} role="document" aria-label={useTexts()(text('reader.documentText'))} aria-busy={!book.ready || undefined} tabIndex={0}
        style={{ ...ground(display), overflow: 'hidden', touchAction: 'pinch-zoom' }}>
        {size.width > 0 ? book.sheets.map(item => {
            const place = item.role === 'open' ? open++ : 0;
            const frame = frames[rtl ? book.count - 1 - place : place];
            const first = item.pieces[0];
            return <TextPage key={`${item.role === 'before' ? 'before' : 'page'} ${blockKey(first.block.resource, first.block.id)} ${
                item.role === 'before' ? item.stamp : first.start}`} sheet={item}
                size={sheet} line={letter * appearance.lineHeight} left={frame?.x ?? 0} shown={item.role === 'open' && book.ready}
                flows={item.pieces.map(piece => flowOf(piece.block, appearance.writingMode))} draw={draw}
                onPicture={resourceId => setPictures(value => value.has(resourceId) ? value : new Set([...value, resourceId]))}
                look={palette + item.pieces.map(piece => `${analyses.get(blockKey(piece.block.resource, piece.block.id))?.colors ?? ''}${
                    piece.block.image ? JSON.stringify(images.find(image => image.resourceId === piece.block.image?.resourceId)) : ''}`).join('|')} />;
        }) : null}
    </div>;
}
