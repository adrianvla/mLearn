import type { AnalyzedToken, DocumentAnalyzedBlock, DocumentBlock, DocumentPosition, DocumentRecord, DocumentWindow, SourceAnchor, SourceReading } from '@mlearn/contracts';

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });
export const byteLength = (text: string) => encoder.encode(text).length;
export const byteSlice = (text: string, start: number, end?: number) => decoder.decode(encoder.encode(text).subarray(start, end));
export const blockKey = (resource: string, blockId: string) => JSON.stringify([resource, blockId]);
export const positionKey = (position: DocumentPosition | null) => position ? JSON.stringify(position) : '';
export type VisiblePassage = DocumentPosition & { readonly end: number };

/** Analysis results a Knowledge refresh re-reads: any result touching a visible block. The rest are dropped. */
export function refreshedResults<T extends { readonly blocks: readonly { readonly resource: string; readonly blockId: string }[] }>(
    entries: ReadonlyMap<string, T>, visible: readonly VisiblePassage[]): { readonly keep: string[]; readonly drop: string[] } {
    const shown = new Set(visible.map(point => blockKey(point.resource, point.blockId)));
    const keep: string[] = [];
    const drop: string[] = [];
    for (const [key, result] of entries)
        (result.blocks.some(block => shown.has(blockKey(block.resource, block.blockId))) ? keep : drop).push(key);
    return { keep, drop };
}

export function nextPassageOffset(passage: VisiblePassage, slices: readonly DocumentAnalyzedBlock[]) {
    let offset = passage.offset;
    for (const slice of slices) {
        if (slice.resource !== passage.resource || slice.blockId !== passage.blockId) continue;
        if (slice.start > offset) break;
        offset = Math.max(offset, slice.start + byteLength(slice.text));
        if (offset >= passage.end) return null;
    }
    return offset;
}
export function blockPosition(source: DocumentRecord, block: DocumentBlock, offset = 0): DocumentPosition {
    return { parserRevision: source.parserRevision, resource: block.resource, blockId: block.id, offset };
}

export type DocumentPhrase = {
    readonly start: number;
    readonly end: number;
    readonly text: string;
    readonly token?: AnalyzedToken;
    /** The end of a page went through it. */
    readonly cut?: true;
};
export type DocumentSegment = {
    readonly text: string;
    readonly reading?: SourceReading;
    readonly phrases: readonly DocumentPhrase[];
};

/** Partition at authored reading boundaries without assigning a reading to a token.
 * A reading crossing tokens is one ruby with several source occurrences inside.
 * Unanalyzed text remains intact and cannot acquire an activation.
 */
export function documentSegments(block: DocumentBlock, analyses: readonly DocumentAnalyzedBlock[]): readonly DocumentSegment[] {
    const bytes = encoder.encode(block.text);
    const tokens = analyses.filter(item => item.resource === block.resource && item.blockId === block.id)
        .flatMap(item => item.tokens).sort((a, b) => a.start - b.start);
    const ranges: { start: number; end: number; reading?: SourceReading }[] = [];
    let cursor = 0;
    for (const reading of block.readings) {
        if (cursor < reading.start) ranges.push({ start: cursor, end: reading.start });
        ranges.push({ start: reading.start, end: reading.end, reading });
        cursor = reading.end;
    }
    if (cursor < bytes.length) ranges.push({ start: cursor, end: bytes.length });
    return ranges.map(range => {
        const phrases: DocumentPhrase[] = [];
        let at = range.start;
        for (const token of tokens) {
            if (token.end <= at || token.start >= range.end) continue;
            if (at < token.start) {
                phrases.push({ start: at, end: token.start, text: decoder.decode(bytes.subarray(at, token.start)) });
                at = token.start;
            }
            const end = Math.min(token.end, range.end);
            phrases.push({ start: at, end, text: decoder.decode(bytes.subarray(at, end)), token });
            at = end;
        }
        if (at < range.end) phrases.push({ start: at, end: range.end, text: decoder.decode(bytes.subarray(at, range.end)) });
        return { text: decoder.decode(bytes.subarray(range.start, range.end)), reading: range.reading, phrases };
    });
}

/** What of them lies between two places in the text of their passage. */
export function sliceSegments(segments: readonly DocumentSegment[], start: number, end: number): readonly DocumentSegment[] {
    return segments.flatMap(segment => {
        const phrases = segment.phrases.flatMap((phrase): DocumentPhrase[] => {
            if (phrase.end <= start || phrase.start >= end) return [];
            if (phrase.start >= start && phrase.end <= end) return [phrase];
            const from = Math.max(start, phrase.start), to = Math.min(end, phrase.end);
            return [{ ...phrase, start: from, end: to, text: byteSlice(phrase.text, from - phrase.start, to - phrase.start), cut: true }];
        });
        return phrases.length ? [{ ...segment, phrases, text: phrases.map(phrase => phrase.text).join('') }] : [];
    });
}

const keptBlocks = 128, keptBytes = 128 * 1024;
/** Adds the passages read before or after a window, and lets go of those far from the open page on both sides. */
export function joinWindow(window: DocumentWindow, part: DocumentWindow, before: boolean, open: DocumentPosition | null): DocumentWindow {
    const blocks = before ? [...part.blocks, ...window.blocks] : [...window.blocks, ...part.blocks];
    const firstOrdinal = before ? part.firstOrdinal : window.firstOrdinal;
    const at = Math.max(0, blocks.findIndex(block => block.resource === open?.resource && block.id === open.blockId));
    const reach = (step: 1 | -1) => {
        let index = at;
        for (let bytes = 0; blocks[index + step] && Math.abs(index + step - at) <= keptBlocks; index += step) {
            bytes += byteLength(blocks[index + step].text);
            if (bytes > keptBytes) break;
        }
        return index;
    };
    const first = reach(-1), last = reach(1);
    const next = before ? window.next : part.next, previous = before ? part.previous : window.previous;
    return { source: window.source, firstOrdinal: firstOrdinal + first, blocks: blocks.slice(first, last + 1),
        previous: first > 0 ? blockPosition(window.source, blocks[first - 1]) : previous,
        next: last + 1 < blocks.length ? blockPosition(window.source, blocks[last + 1]) : next };
}

/** Capture carries the bounded analyzed context, with offsets relative to it. */
export function documentAnchor(source: DocumentRecord, block: DocumentAnalyzedBlock, token: AnalyzedToken): SourceAnchor {
    return {
        sourceId: source.id, contentRevision: source.contentRevision, packageId: source.packageId,
        packageVersion: source.packageVersion, text: block.text,
        locator: { kind: 'document', parserRevision: source.parserRevision, resource: block.resource,
            blockId: block.blockId, contextStart: block.start,
            selectionStart: token.start - block.start, selectionEnd: token.end - block.start },
    };
}
