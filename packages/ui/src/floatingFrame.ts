type Box = { readonly x: number; readonly y: number; readonly width: number; readonly height: number };

const edge = 12;
/** What a source's own bars take above and below the panel. */
const bars = { top: 64, bottom: 44 };

/** Where a floating panel stands: at the upper left over the source, a third of the window wide. It never covers the
 * line it is about: it ends above it, stands at the right, or starts below it, in that order. Only a text that leaves
 * no room anywhere is covered, at its right end. A second area may ask to stay free as well; it always does, and the
 * panel is shorter for it. The frame depends on the window and these two areas only, so what the panel holds never
 * moves or resizes it. */
export function floatingFrame({ window, right, line, keep, textScale }: {
    readonly window: { readonly width: number; readonly height: number };
    /** Where the source ends, beside a docked sidebar. */
    readonly right: number;
    readonly line: Box;
    /** What the learner uses beside the line, such as the field they write in. */
    readonly keep?: Box | null;
    readonly textScale: number;
}) {
    const width = Math.round(Math.min(480, Math.max(360, window.width / 3)));
    const full = { left: edge, top: bars.top, width, height: window.height - bars.top - bars.bottom };
    const beside = (area: Box, left: number) => area.x >= left + width + edge || area.x + area.width <= left - edge;
    /** The whole height at `left`, or the larger part of it that the second area leaves. */
    const column = (left: number) => {
        if (!keep || beside(keep, left)) return { ...full, left };
        const bottom = full.top + full.height;
        const over = Math.min(bottom, keep.y - edge), under = Math.max(full.top, keep.y + keep.height + edge);
        return over - full.top >= bottom - under ? { ...full, left, height: over - full.top } : { ...full, left, top: under, height: bottom - under };
    };
    const clear = (frame: typeof full) => beside(line, frame.left)
        || line.y >= frame.top + frame.height + edge || line.y + line.height <= frame.top - edge;
    const first = column(full.left);
    if (clear(first)) return first;
    const readable = Math.min(320 * textScale, full.height);
    const above = { ...first, height: line.y - edge - first.top };
    if (above.height >= readable) return above;
    const opposite = column(Math.max(full.left, right - width - edge));
    if (clear(opposite)) return opposite;
    const top = line.y + line.height + edge;
    const below = { ...first, top, height: first.top + first.height - top };
    const taller = below.height >= above.height ? below : above;
    return taller.height >= readable / 2 ? taller : opposite;
}

/** The height of the one line a panel gives way to. */
const foldedHeight = 62;

/** Where a floating panel stands on a window too narrow for it to stand beside anything: next to the line, on the side
 * with more room, below the source's header and above the area that stays free. Without a readable part on either side it
 * folds into one line while the learner writes; otherwise it takes the whole column, since it says the line itself. */
export function narrowFrame({ window, top: inset, headerEnd = 0, line, keep, writing, textScale }: {
    readonly window: { readonly width: number; readonly height: number };
    /** What the system takes at the top of the window. */
    readonly top: number;
    /** Where the source's own header ends. */
    readonly headerEnd?: number;
    readonly line: Box;
    readonly keep: Box | null;
    readonly writing: boolean;
    readonly textScale: number;
}) {
    const width = Math.min(600, window.width - 2 * edge);
    const left = (window.width - width) / 2;
    const under = Math.max(inset, headerEnd), over = keep?.y ?? window.height;
    const first = under + edge, last = over - edge;
    const isInView = line.y < last && line.y + line.height > first;
    const start = isInView ? line.y + line.height + edge : last;
    const end = isInView ? line.y - edge : last;
    const isAbove = end - first >= last - start;
    const room = isAbove ? end - first : last - start;
    const readable = 200 * textScale;
    if (room >= readable) {
        const height = Math.min(room, Math.max(readable, window.height * 0.46));
        return { left, width, height, top: isAbove ? end - height : start, isFolded: false };
    }
    if (!writing) return { left, width, top: inset + edge, height: last - inset - edge, isFolded: false };
    // One line fits where its margins do not: they give way before the text, the header or the field is covered.
    const margin = Math.max(0, Math.min(edge, (room + 2 * edge - foldedHeight) / 2));
    return { left, width, height: foldedHeight, isFolded: true,
        top: isAbove ? Math.max(inset, end + edge - margin - foldedHeight) : start - edge + margin };
}
