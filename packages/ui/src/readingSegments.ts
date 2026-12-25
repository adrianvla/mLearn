import type { PronunciationContour, ReadingSpan } from '@mlearn/contracts';

export type ReadingSegment = {
    readonly text: string;
    readonly reading?: ReadingSpan;
    /** The whole reading this piece belongs to, when the reading was narrowed to part of its source. */
    readonly readingOf?: string;
    /** Where this piece starts within `readingOf`, in UTF-16 units. */
    readonly readingOffset?: number;
};

/**
 * Package offsets are UTF-8 bytes into this exact source string, not UTF-16
 * positions or cue-global offsets. Keep uncovered source, including newlines.
 */
export function readingSegments(text: string, readings: readonly ReadingSpan[]): readonly ReadingSegment[] {
    const positions = new Map<number, number>([[0, 0]]);
    let bytes = 0;
    let units = 0;
    for (const character of text) {
        const point = character.codePointAt(0);
        if (point === undefined) continue;
        bytes += point <= 0x7f ? 1 : point <= 0x7ff ? 2 : point <= 0xffff ? 3 : 4;
        units += character.length;
        positions.set(bytes, units);
    }
    const segments: ReadingSegment[] = [];
    let cursor = 0;
    for (const reading of readings) {
        const start = positions.get(reading.start);
        const end = positions.get(reading.end);
        // Upstream owns admission. A caller passing a substring instead of the
        // original token must still never cause source loss or broken surrogates.
        if (start === undefined || end === undefined || start < cursor || end <= start) continue;
        if (cursor < start) segments.push({ text: text.slice(cursor, start) });
        segments.push(...narrowed(text.slice(start, end), reading));
        cursor = end;
    }
    if (cursor < text.length) segments.push({ text: text.slice(cursor) });
    return segments;
}

/** A reading belongs over the characters it differs from: characters the source
 * and its reading share at either end are written plainly beside the ruby. This
 * compares characters only, so it holds for any script. Authored ruby with its
 * own base keeps the publisher's placement. */
function narrowed(source: string, reading: ReadingSpan): ReadingSegment[] {
    if (reading.base !== undefined) return [{ text: source, reading }];
    const written = Array.from(source);
    const spoken = Array.from(reading.text);
    let head = 0;
    while (head < written.length && head < spoken.length && written[head] === spoken[head]) head++;
    let tail = 0;
    while (tail < written.length - head && tail < spoken.length - head
        && written[written.length - 1 - tail] === spoken[spoken.length - 1 - tail]) tail++;
    if (!head && !tail) return [{ text: source, reading }];
    const readingOf = reading.text;
    const before = written.slice(0, head).join('');
    const core = written.slice(head, written.length - tail).join('');
    const coreReading = spoken.slice(head, spoken.length - tail).join('');
    const after = written.slice(written.length - tail).join('');
    const pieces: ReadingSegment[] = [];
    if (before) pieces.push({ text: before, readingOf, readingOffset: 0 });
    if (core && coreReading) pieces.push({ text: core, reading: { ...reading, text: coreReading }, readingOf, readingOffset: before.length });
    else if (core) pieces.push({ text: core, readingOf, readingOffset: before.length });
    if (after) pieces.push({ text: after, readingOf, readingOffset: readingOf.length - after.length });
    return pieces;
}

/** The single pronunciation contour drawn over a segment, cut to the piece of the
 * reading that segment shows. Ambiguous or misaligned contours draw nothing. */
export function segmentContour(segment: ReadingSegment, contours: readonly PronunciationContour[]): PronunciationContour | undefined {
    const shown = segment.reading?.text ?? segment.text;
    const whole = segment.readingOf ?? shown;
    const matching = contours.filter(contour => contour.reading === whole);
    const contour = matching.length === 1 ? matching[0] : undefined;
    if (!contour || segment.readingOf === undefined || shown === whole) return contour;
    const from = segment.readingOffset ?? 0;
    const to = from + shown.length;
    let position = 0;
    const units = contour.units.filter(unit => {
        const inside = position >= from && position + unit.text.length <= to;
        position += unit.text.length;
        return inside;
    });
    if (units.map(unit => unit.text).join('') !== shown) return undefined;
    return { ...contour, reading: shown, units, followingHeight: to === whole.length ? contour.followingHeight : null };
}

/** The text role of a reading over a word drawn in `variant`. */
export function rubyRole(variant: string) {
    return variant === 'subtitle' ? 'subtitleRuby' as const : variant === 'inspectionTitle' ? 'inspectionRuby' as const
        : variant === 'inspectionBody' ? 'inspectionBodyRuby' as const : 'bodyRuby' as const;
}
