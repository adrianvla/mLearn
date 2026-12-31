import { startTransition, useLayoutEffect, useEffect, useMemo, useRef, useState } from 'react';
import type { DocumentBlock, DocumentPosition } from '@mlearn/contracts';
import type { VisiblePassage } from './documentFlow';
import { piecesBetween, placeOf, samePosition, stretchFrom, stretchTo, type Cut, type Piece, type Sheet } from './pageFlow';

/** Where the reader goes in the book. A new `turn` is a new visit, also to the same place. */
export type Visit = { readonly turn: number; readonly point: DocumentPosition;
    /** A word to be seen, with the text around it, instead of a page that begins there. */
    readonly inside: boolean };
export type PageSheet = { readonly role: 'open' | 'near' | 'before'; readonly stamp: string; readonly pieces: readonly Piece[];
    /** Measures what was drawn. Absent once the page has its end. */
    readonly settle?: (cut: Cut | null) => void };
export type PagesReport = { readonly point: DocumentPosition; readonly passages: VisiblePassage[]; readonly ahead: VisiblePassage[];
    /** The pictures on the open pages. */
    readonly pictures: string[]; readonly first: boolean; readonly last: boolean };

/** A word is shown with the text before it, so its page begins with its passage. */
const opened = (visit: Visit) => ({ turn: visit.turn, open: visit.inside ? { ...visit.point, offset: 0 } : visit.point,
    trail: [] as readonly DocumentPosition[], inside: visit.inside ? visit.point : null });
type Known = { readonly end: DocumentPosition | null };
const kept = 160;

/**
 * The open pages of a text and the ones beside them. A page begins at a place in the text and is drawn once with a little
 * more than fits; what fits decides where it ends and the next one begins. Nothing else of the book is laid out.
 */
export function usePages({ blocks, parserRevision, before, after, visit, sheet, double, alone, layout, textKey, onReport, onNeed }: {
    readonly blocks: readonly DocumentBlock[];
    readonly parserRevision: string;
    /** Whether the book goes on outside the loaded blocks. */
    readonly before: boolean;
    readonly after: boolean;
    readonly visit: Visit;
    readonly sheet: Sheet;
    readonly double: boolean;
    /** The first page of the book has no page beside it. */
    readonly alone: boolean;
    /** Everything but the text that decides where lines break. */
    readonly layout: string;
    /** What is drawn with a passage and moves its lines: readings, level marks, a loaded picture. */
    readonly textKey: (block: DocumentBlock) => string;
    readonly onReport: (report: PagesReport, turned: boolean) => void;
    readonly onNeed: (direction: 'previous' | 'next') => void;
}) {
    const [state, setState] = useState(() => opened(visit));
    const [near, setNear] = useState('');
    const [back, setBack] = useState(false);
    const [, drawn] = useState(0);
    const known = useRef(new Map<string, Known>());
    const more = useRef(new Set<string>());
    let current = state;
    if (state.turn !== visit.turn) {
        current = opened(visit);
        setState(current);
    }
    const lines = useRef(layout);
    if (lines.current !== layout) {
        lines.current = layout; known.current.clear(); more.current.clear();
        if (current.trail.length) { current = { ...current, trail: [] }; setState(current); }
    }
    const { open } = current;
    const openKey = JSON.stringify([open, layout]);
    const at = (block: DocumentBlock, offset: number): DocumentPosition =>
        ({ parserRevision, resource: block.resource, blockId: block.id, offset });
    const texts = useMemo(() => new Map(blocks.map(block => [block, textKey(block)])), [blocks, textKey]);
    function remember(stamp: string, end: DocumentPosition | null) {
        if (known.current.size >= kept) known.current.delete(known.current.keys().next().value ?? '');
        known.current.set(stamp, { end });
        drawn(value => value + 1);
    }
    function following({ block }: Piece): DocumentPosition | null {
        const next = blocks[blocks.indexOf(block) + 1];
        return next ? at(next, 0) : null;
    }

    type Page = { readonly sheet: PageSheet; readonly end?: DocumentPosition | null; readonly starved: boolean };
    function pageAt(start: DocumentPosition, role: PageSheet['role']): Page | null {
        const place = placeOf(blocks, start);
        if (!place) return null;
        const base = JSON.stringify([start, layout]);
        const stretch = stretchFrom(blocks, place, sheet.letters, sheet.lines * (more.current.has(base) ? 4 : 1.5), after);
        const stamp = JSON.stringify([start, stretch.edge, stretch.pieces.map(piece => [piece.block.id, piece.end, texts.get(piece.block)])]);
        const found = known.current.get(stamp);
        if (found) return { sheet: { role, stamp, pieces: piecesBetween(stretch.pieces, found.end) }, end: found.end, starved: false };
        const settle = (cut: Cut | null) => {
            if (cut) { remember(stamp, at(stretch.pieces[cut.piece].block, cut.offset)); return; }
            if (stretch.edge === 'loaded') return;
            if (stretch.edge === 'enough' && !more.current.has(base)) { more.current.add(base); drawn(value => value + 1); return; }
            const last = stretch.pieces[stretch.pieces.length - 1];
            remember(stamp, stretch.edge === 'enough' ? at(last.block, last.end) : following(last));
        };
        return { sheet: { role, stamp, pieces: stretch.pieces, settle }, starved: stretch.edge === 'loaded' };
    }

    const start = blocks[0];
    const bookStart = !before && !!start && open.resource === start.resource && open.blockId === start.id && open.offset === 0;
    const count = double && !(alone && bookStart) ? 2 : 1;
    function chain(from: DocumentPosition, role: PageSheet['role'], length: number, until: DocumentPosition | null = null) {
        const pages: Page[] = [];
        for (let next: DocumentPosition | null | undefined = from; next && pages.length < length && !samePosition(next, until);
            next = pages[pages.length - 1]?.end) {
            const page = pageAt(next, role);
            if (!page) break;
            pages.push(page);
        }
        return pages;
    }
    const pages = chain(open, 'open', count);
    const lastPage = pages[pages.length - 1];
    const ready = pages.length > 0 && lastPage.end !== undefined && (pages.length === count || lastPage.end === null);
    const next = ready ? lastPage.end : undefined;
    const ahead = ready && next && near === openKey ? chain(next, 'near', double ? 2 : 1) : [];

    // The spread before this one ends where this one begins.
    const place = placeOf(blocks, open);
    const trailed = current.trail[current.trail.length - 1];
    const cameFrom = trailed && placeOf(blocks, trailed) ? trailed : null;
    function startBefore(end: DocumentPosition): { readonly sheet?: PageSheet; readonly start?: DocumentPosition | null; readonly starved: boolean } {
        const to = placeOf(blocks, end);
        if (!to || to.index === 0 && to.offset === 0) return { start: before ? undefined : null, starved: before };
        const stretch = stretchTo(blocks, to, sheet.letters, sheet.lines * 2, before);
        const stamp = JSON.stringify(['before', end, stretch.edge, stretch.pieces.map(piece => [piece.block.id, piece.start, piece.end, texts.get(piece.block)])]);
        const found = known.current.get(stamp);
        if (found) return { start: found.end, starved: false };
        if (stretch.edge === 'loaded') return { starved: true };
        return { starved: false, sheet: { role: 'before', stamp, pieces: stretch.pieces, settle: cut => {
            const from = cut ?? { piece: 0, offset: stretch.pieces[0].start };
            remember(stamp, at(stretch.pieces[from.piece].block, from.offset));
        } } };
    }
    let earlier: ReturnType<typeof startBefore> = { starved: false };
    if (ready && place && !cameFrom && (near === openKey || back)) {
        earlier = startBefore(open);
        if (double && earlier.start) {
            const second = startBefore(earlier.start);
            earlier = second.start === null ? earlier : second;
        }
    }
    const previous = cameFrom ?? earlier.start;
    const behind = ready && previous && near === openKey ? chain(previous, 'near', double ? 2 : 1, open) : [];

    const wants = !ready && lastPage?.starved || ahead.some(page => page.starved) ? 'next' as const : null;
    const wantsBack = earlier.starved;
    const callbacks = useRef({ onReport, onNeed }); callbacks.current = { onReport, onNeed };
    useEffect(() => { if (wants) callbacks.current.onNeed('next'); }, [wants, blocks]);
    useEffect(() => { if (wantsBack) callbacks.current.onNeed('previous'); }, [wantsBack, blocks]);

    function passagesOf(shown: readonly Page[]): VisiblePassage[] {
        return shown.filter(page => page.end !== undefined).flatMap(page => page.sheet.pieces.filter(piece => piece.end > piece.start)
            .map(piece => ({ ...at(piece.block, piece.start), end: piece.end })));
    }
    const inside = current.inside;
    /** The word lies behind the open pages: go on until it is there. */
    const beyond = ready && inside && next && !samePosition(open, inside) && place && (() => {
        const target = placeOf(blocks, inside), end = placeOf(blocks, next);
        return !!target && !!end && (target.index > end.index || target.index === end.index && target.offset >= end.offset);
    })();
    const report = ready && !beyond ? JSON.stringify([open, next, passagesOf(pages), passagesOf(ahead)]) : '';
    const reported = useRef('');
    useLayoutEffect(() => {
        if (beyond && next) { setState(value => ({ ...value, open: next })); return; }
        if (!report) return;
        const turned = reported.current !== openKey;
        reported.current = openKey;
        callbacks.current.onReport({ point: open, passages: passagesOf(pages), ahead: passagesOf(ahead),
            pictures: pages.flatMap(page => page.sheet.pieces.flatMap(({ block }) => block.image ? [block.image.resourceId] : [])), first: bookStart, last: next === null }, turned);
        // The pages beside the open ones wait until those are on the screen.
        if (near !== openKey) startTransition(() => setNear(openKey));
    }, [report, beyond]);
    useLayoutEffect(() => {
        if (!back || previous === undefined) return;
        setBack(false);
        if (previous) setState(value => ({ ...value, open: previous, trail: value.trail.slice(0, -1), inside: null }));
    }, [back, previous]);

    function go(direction: 'previous' | 'next') {
        if (direction === 'next') {
            if (next) setState(value => ({ ...value, open: next, trail: [...value.trail, open].slice(-200), inside: null }));
        } else if (!bookStart) setBack(true);
    }
    const shown = ready && !beyond;
    /** A turn asked for while the text of these pages was still being read. */
    const owed = useRef<{ readonly turn: number; readonly direction: 'previous' | 'next' } | null>(null);
    useLayoutEffect(() => {
        const wanted = owed.current;
        if (!shown || !wanted) return;
        owed.current = null;
        if (wanted.turn === visit.turn) go(wanted.direction);
    }, [shown]);

    return { ready: shown, count: pages.length,
        sheets: [...pages, ...ahead, ...behind].map(page => page.sheet).concat(earlier.sheet ? [earlier.sheet] : []),
        turn(direction: 'previous' | 'next') {
            if (shown) go(direction);
            else owed.current = { turn: visit.turn, direction };
        } };
}
