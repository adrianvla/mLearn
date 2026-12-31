import type { DocumentBlock, DocumentFlow, DocumentPosition } from '@mlearn/contracts';
import { byteLength, byteSlice } from './documentFlow';

/** What a page shows of one passage, in bytes of its text. */
export type Piece = { readonly block: DocumentBlock; readonly start: number; readonly end: number };
/** A page of text: its size, the space kept free around the text, and roughly how much fits. */
export type Sheet = { readonly width: number; readonly height: number; readonly margin: number;
    /** Letters of full width in a line, and lines on the page. */
    readonly letters: number; readonly lines: number };
/** Why a stretch of text ended: a new chapter, the end of what is loaded, the end of the book, or it is long enough. */
export type Edge = 'chapter' | 'loaded' | 'book' | 'enough';
export type Stretch = { readonly pieces: readonly Piece[]; readonly edge: Edge };
type Place = { readonly index: number; readonly offset: number };

export const samePosition = (a: DocumentPosition | null, b: DocumentPosition | null) =>
    a === b || !!a && !!b && a.resource === b.resource && a.blockId === b.blockId && a.offset === b.offset;

export function placeOf(blocks: readonly DocumentBlock[], point: DocumentPosition): Place | null {
    const index = blocks.findIndex(block => block.resource === point.resource && block.id === point.blockId);
    return index < 0 ? null : { index, offset: point.offset };
}

/** Between two passages, in pixels, and about how many lines that is. */
export const passageGap = 24;
const gap = 0.6;
const pictureLines = 4;
const lettersIn = (char: string) => (char.codePointAt(0) ?? 0) < 0x1100 ? 0.5 : 1;

/** Text from a place on, up to about `lines` lines and never past the end of its chapter. */
export function stretchFrom(blocks: readonly DocumentBlock[], from: Place, letters: number, lines: number, more: boolean): Stretch {
    const pieces: Piece[] = [];
    let used = 0;
    for (let index = from.index; index < blocks.length; index++) {
        const block = blocks[index];
        if (block.resource !== blocks[from.index].resource) return { pieces, edge: 'chapter' };
        const start = index === from.index ? from.offset : 0;
        if (block.image) { pieces.push({ block, start: 0, end: 0 }); used += pictureLines; }
        else {
            const text = byteSlice(block.text, start);
            let across = 0, units = 0;
            for (const char of text) {
                units += char.length;
                across += lettersIn(char);
                if (char === '\n' || across >= letters) { across = 0; used++; }
                if (used >= lines) break;
            }
            pieces.push({ block, start, end: start + byteLength(text.slice(0, units)) });
            if (units < text.length) return { pieces, edge: 'enough' };
            used += 1 + gap;
        }
        if (used >= lines && index + 1 < blocks.length) return { pieces, edge: 'enough' };
    }
    return { pieces, edge: more ? 'loaded' : 'book' };
}

/** Text up to a place: about `lines` lines of it, from no earlier than the start of its chapter. */
export function stretchTo(blocks: readonly DocumentBlock[], to: Place, letters: number, lines: number, more: boolean): Stretch {
    const pieces: Piece[] = [];
    const last = to.offset > 0 ? to.index : to.index - 1;
    let used = 0;
    for (let index = last; index >= 0; index--) {
        const block = blocks[index];
        if (block.resource !== blocks[last].resource) return { pieces, edge: 'chapter' };
        const end = index === to.index ? to.offset : byteLength(block.text);
        if (block.image) { pieces.unshift({ block, start: 0, end: 0 }); used += pictureLines; }
        else {
            const chars = Array.from(byteSlice(block.text, 0, end));
            let across = 0, taken = chars.length;
            while (taken > 0 && used < lines) {
                const char = chars[--taken];
                across += lettersIn(char);
                if (char === '\n' || across >= letters) { across = 0; used++; }
            }
            pieces.unshift({ block, start: byteLength(chars.slice(0, taken).join('')), end });
            if (taken > 0) return { pieces, edge: 'enough' };
            used += 1 + gap;
        }
        if (used >= lines && index > 0) return { pieces, edge: 'enough' };
    }
    return { pieces, edge: more ? 'loaded' : 'book' };
}

/** The pieces between two places of one chapter. */
export function piecesBetween(stretch: readonly Piece[], end: DocumentPosition | null): readonly Piece[] {
    if (!end) return stretch;
    const at = stretch.findIndex(piece => piece.block.resource === end.resource && piece.block.id === end.blockId);
    if (at < 0) return stretch;
    const last = stretch[at];
    return end.offset > last.start && !last.block.image ? [...stretch.slice(0, at), { ...last, end: end.offset }] : stretch.slice(0, at);
}

type Letter = { readonly leaf: Text; readonly unit: number; readonly size: number; readonly offset: number };

/** Along the axis on which lines follow each other: how far from the start of the page. */
function along(rect: DOMRect, page: DOMRect, flow: DocumentFlow) {
    return flow === 'horizontal-tb' ? { from: rect.top - page.top, to: rect.bottom - page.top }
        : flow === 'vertical-rl' ? { from: page.right - rect.right, to: page.right - rect.left }
        : { from: rect.left - page.left, to: rect.right - page.left };
}

/** Where the letters of a drawn passage stand, asked for one at a time: the page is laid out once. */
class Lines {
    private readonly leaves: { readonly text: Text; readonly start: number; readonly letters: readonly number[] }[] = [];
    private readonly firsts: number[] = [];
    readonly count: number;
    readonly pitch: number;
    private readonly range = document.createRange();
    constructor(node: Element, private readonly page: DOMRect, private readonly flow: DocumentFlow) {
        let count = 0;
        for (const leaf of node.querySelectorAll<HTMLElement>('[data-source-start]')) {
            const text = leaf.firstChild;
            if (!(text instanceof Text)) continue;
            const letters: number[] = [];
            let unit = 0;
            for (const char of text.data) { letters.push(unit); unit += char.length; }
            if (!letters.length) continue;
            this.firsts.push(count);
            this.leaves.push({ text, start: Number(leaf.dataset.sourceStart), letters });
            count += letters.length;
        }
        this.count = count;
        this.pitch = parseFloat(getComputedStyle(node.querySelector('section') ?? node).lineHeight) || 0;
    }
    private letter(index: number): Letter & { readonly start: number } {
        let low = 0, high = this.firsts.length - 1;
        while (low < high) { const middle = Math.ceil((low + high) / 2); if (this.firsts[middle] <= index) low = middle; else high = middle - 1; }
        const { text, start, letters } = this.leaves[low];
        const at = index - this.firsts[low], unit = letters[at];
        return { leaf: text, unit, size: (letters[at + 1] ?? text.length) - unit, offset: unit, start };
    }
    /** Fonts of different height share a line, so a letter is placed by its middle. */
    middle(index: number): number {
        const { leaf, unit, size } = this.letter(index);
        this.range.setStart(leaf, unit); this.range.setEnd(leaf, unit + size);
        const { from, to } = along(this.range.getBoundingClientRect(), this.page, this.flow);
        return (from + to) / 2;
    }
    offset(index: number): number {
        const { leaf, unit, start } = this.letter(index);
        return start + byteLength(leaf.data.slice(0, unit));
    }
    /** The first letter from `low` on for which `holds` is true, as it is for every letter after it. */
    first(holds: (middle: number) => boolean, low = 0): number {
        let high = this.count;
        while (low < high) { const middle = (low + high) >> 1; if (holds(this.middle(middle))) high = middle; else low = middle + 1; }
        return low;
    }
    lineStart(index: number): number {
        const middle = this.middle(index);
        while (index > 0 && Math.abs(this.middle(index - 1) - middle) < this.pitch / 2) index--;
        return index;
    }
}

const isHeading = (piece: Piece) => /^h[1-6]$/.test(piece.block.kind);
/** The space a picture may take: the page, or what its heading leaves of it, so that the two stay together. */
export function pictureRoom(pieces: readonly Piece[], index: number, sheet: Sheet, line: number, horizontal: boolean) {
    const width = sheet.width - 2 * sheet.margin, height = sheet.height - 2 * sheet.margin;
    const along = horizontal ? height : width;
    if (!pieces.slice(0, index).every(isHeading)) return { width, height };
    const headings = pieces.slice(0, index).reduce((total, { block }) => total + passageGap
        // A column with readings and level marks is wider than a line of the same text is high.
        + line * (horizontal ? 1 : 1.5) * Math.ceil(Array.from(block.text).reduce((across, char) => across + lettersIn(char), 0) * 1.1 / sheet.letters), 0);
    const left = headings < along / 3 ? along - headings : along;
    return horizontal ? { width, height: left } : { width: left, height };
}
export type Cut = { readonly piece: number; readonly offset: number };

/**
 * The first line that is not whole on the page any more, or `null` if everything is. A picture and a passage written across
 * the page's own direction stay in one piece, a heading stays with what follows it, and a page always takes something.
 */
export function cutAfterPage(content: Element, pieces: readonly Piece[], flows: readonly DocumentFlow[]): Cut | null {
    const page = content.getBoundingClientRect();
    const flow = flows[0];
    const room = flow === 'horizontal-tb' ? page.height : page.width;
    const before = (piece: number): Cut => {
        while (piece > 1 && isHeading(pieces[piece - 1])) piece--;
        return { piece, offset: pieces[piece].start };
    };
    for (let index = 0; index < pieces.length; index++) {
        const node = content.children[index];
        const whole = pieces[index].block.image !== null || flows[index] !== flow;
        if (!whole || index > 0) {
            if (along(node.getBoundingClientRect(), page, flow).to <= room + 1) continue;
            if (whole) return before(index);
        } else if (pieces[index].block.image) continue;
        const own = flows[index];
        const limit = own === 'horizontal-tb' ? page.height : page.width;
        const lines = new Lines(node, page, own);
        if (!lines.count) { if (index > 0) return before(index); continue; }
        const beyond = lines.first(middle => middle + lines.pitch / 2 > limit + 1);
        let start = beyond < lines.count ? lines.lineStart(beyond) : lines.count;
        if (start === 0 && index > 0) return before(index);
        if (start === 0) {
            const top = lines.middle(0);
            start = lines.first(middle => Math.abs(middle - top) >= lines.pitch / 2);
        }
        if (start < lines.count) return { piece: index, offset: lines.offset(start) };
    }
    return null;
}

/** The first line from which on everything drawn fits on one page. */
export function cutBeforePage(content: Element, pieces: readonly Piece[], flows: readonly DocumentFlow[], room: number): Cut {
    const page = content.getBoundingClientRect();
    const flow = flows[flows.length - 1];
    const end = along(content.children[pieces.length - 1].getBoundingClientRect(), page, flow).to;
    for (let index = 0; index < pieces.length; index++) {
        const box = along(content.children[index].getBoundingClientRect(), page, flow);
        if (box.from >= end - room - 1) return { piece: index, offset: pieces[index].start };
        if (box.to <= end - room || pieces[index].block.image || flows[index] !== flow) continue;
        const lines = new Lines(content.children[index], page, flow);
        const first = lines.first(middle => middle - lines.pitch / 2 >= end - room - 1);
        if (first < lines.count) return { piece: index, offset: lines.offset(lines.lineStart(first)) };
    }
    return { piece: pieces.length - 1, offset: pieces[pieces.length - 1].start };
}

/** Pages as tall as the window. Fit Height gives them the shape of a book page, Fit Width the whole width. Two pages stand
 * side by side only where each has room for a readable line. */
export function sheetFor(viewport: { readonly width: number; readonly height: number }, paired: boolean, fill: boolean,
    letter: number, line: number, vertical: boolean) {
    const double = paired && viewport.width / 2 >= Math.max(280, 12 * letter);
    const margin = Math.round(Math.max(24, 0.7 * letter));
    const height = Math.floor(viewport.height);
    const most = Math.floor(viewport.width / (double ? 2 : 1));
    const width = fill ? most : Math.min(most, Math.max(Math.round(height * 0.72), Math.min(most, Math.round(20 * letter))));
    const across = Math.max(1, width - 2 * margin), down = Math.max(1, height - 2 * margin);
    const sheet: Sheet = { width, height, margin,
        letters: Math.max(1, (vertical ? down : across) / letter), lines: Math.max(1, (vertical ? across : down) / line) };
    return { sheet, double };
}
