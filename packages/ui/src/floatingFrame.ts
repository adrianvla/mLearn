type Box = { readonly x: number; readonly y: number; readonly width: number; readonly height: number };

const edge = 12;
/** What a source's own bars take above and below the panel. */
const bars = { top: 64, bottom: 44 };

/** Where a floating panel stands: at the upper left over the source, a third of the window wide. It never covers the
 * line it is about: it ends above it, stands at the right, or starts below it, in that order. Only a text that leaves
 * no room anywhere is covered, at its right end. The frame depends on the
 * window and the line only, so what the panel holds never moves or resizes it. */
export function floatingFrame({ window, right, line, textScale }: {
    readonly window: { readonly width: number; readonly height: number };
    /** Where the source ends, beside a docked sidebar. */
    readonly right: number;
    readonly line: Box;
    readonly textScale: number;
}) {
    const width = Math.round(Math.min(480, Math.max(360, window.width / 3)));
    const full = { left: edge, top: bars.top, width, height: window.height - bars.top - bars.bottom };
    const clear = (left: number) => line.x >= left + width + edge || line.x + line.width <= left - edge
        || line.y >= full.top + full.height + edge || line.y + line.height <= full.top - edge;
    if (clear(full.left)) return full;
    const readable = Math.min(320 * textScale, full.height);
    const above = { ...full, height: line.y - edge - full.top };
    if (above.height >= readable) return above;
    const opposite = right - width - edge;
    if (opposite > full.left && clear(opposite)) return { ...full, left: opposite };
    const top = line.y + line.height + edge;
    const below = { ...full, top, height: full.top + full.height - top };
    const beside = below.height >= above.height ? below : above;
    return beside.height >= readable / 2 ? beside : { ...full, left: Math.max(full.left, opposite) };
}
