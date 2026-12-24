import type { AnalyzedToken, DocumentRecord, OcrPage, OcrProvider, OcrRegion, SourceAnchor } from '@mlearn/contracts';

/** A package that selects its own recognition pipeline uses it; other packages use a generic provider. */
export function recognitionProvider(providers: readonly OcrProvider[] | null, packageId: string | undefined): OcrProvider | null {
    const ready = providers?.filter(value => value.availability === 'ready') ?? [];
    return ready.find(value => value.packageId === packageId) ?? ready.find(value => !value.packageId) ?? null;
}

export type ImageFit = 'contain' | 'width' | 'height';
export type PixelPoint = { readonly x: number; readonly y: number };
export type ImageFrame = PixelPoint & { readonly width: number; readonly height: number };

/** Pair the selected source page with its neighbour, never move past it when
 * changing pairing. Collation and visual direction do not change membership.
 */
export function pageSpread(page: number, total: number, paired: boolean, firstSingle: boolean): number[] {
    if (!paired || firstSingle && page === 0) return [page];
    const offset = firstSingle ? 1 : 0;
    const first = offset + 2 * Math.floor((page - offset) / 2);
    return first + 1 < total ? [first, first + 1] : [first];
}

type PageSize = { readonly width: number; readonly height: number };

/** Where the open pages lie, in the order they are seen. Two upright pages share one height and touch, so they read as
 * one spread; a page that is itself a wide picture keeps a small gap. Fit Height shows whole pages, so a narrow window
 * makes them smaller instead of cutting them off; only Fit Width scrolls, down the page.
 */
export function layoutSpread(pages: readonly PageSize[], viewport: PageSize, fit: ImageFit, inset: number) {
    const joined = pages.length > 1 && pages.every(page => page.width <= page.height);
    const gaps = joined ? 0 : 8 * Math.max(0, pages.length - 1);
    const across = pages.reduce((total, page) => total + page.width / page.height, 0) || 1;
    const room = { width: Math.max(1, viewport.width - 2 * inset), height: Math.max(1, viewport.height - 2 * inset) };
    const widest = Math.max(1, room.width - gaps) / across;
    const height = Math.round(fit === 'width' ? widest : Math.min(room.height, widest));
    const total = height * across + gaps;
    const y = inset + Math.max(0, Math.round((room.height - height) / 2));
    let edge = inset + Math.max(0, (room.width - total) / 2);
    const frames = pages.map((page): ImageFrame => {
        // Whole pixels: a fractional seam would show the canvas between two joined pages.
        const x = Math.round(edge), end = Math.round(edge + height * page.width / page.height);
        edge += height * page.width / page.height + (joined ? 0 : 8);
        return { x, y, width: end - x, height };
    });
    return { joined, frames, width: Math.max(viewport.width, total + 2 * inset), height: Math.max(viewport.height, height + 2 * inset) };
}

/** Pointer coordinates enter at the rendered image boundary. Letterboxing,
 * scroll and spread placement are removed before a normalized crop is admitted.
 */
export function imageCrop(start: PixelPoint, end: PixelPoint, frame: ImageFrame) {
    const left = Math.max(frame.x, Math.min(start.x, end.x));
    const top = Math.max(frame.y, Math.min(start.y, end.y));
    const right = Math.min(frame.x + frame.width, Math.max(start.x, end.x));
    const bottom = Math.min(frame.y + frame.height, Math.max(start.y, end.y));
    if (right <= left || bottom <= top) return null;
    return { x: (left - frame.x) / frame.width, y: (top - frame.y) / frame.height,
        width: (right - left) / frame.width, height: (bottom - top) / frame.height };
}

/** The current linguistic projection is bounded independently of page evidence. */
export function imageAnalysisWindow(page: {
    readonly regions: readonly Pick<OcrRegion, 'id' | 'text' | 'readingOf'>[];
}, offset: number) {
    const regions = page.regions.filter(region => !region.readingOf && region.text.length);
    const ids: string[] = [];
    let bytes = 0;
    for (const region of regions.slice(offset)) {
        const size = new TextEncoder().encode(region.text).length;
        if (ids.length === 16 || bytes + size > 4096) break;
        ids.push(region.id); bytes += size;
    }
    return { ids, total: regions.length,
        next: ids.length && offset + ids.length < regions.length ? offset + ids.length : null };
}

export function imageAnchor(source: DocumentRecord, page: OcrPage, pageIndex: number,
    region: OcrRegion, token: AnalyzedToken): SourceAnchor {
    return { sourceId: source.id, contentRevision: source.contentRevision,
        packageId: source.packageId, packageVersion: source.packageVersion, text: region.text,
        locator: { kind: 'image', resourceId: page.resourceId, pageIndex, ocrRevision: page.ocrRevision,
            regionId: region.id, contextStart: 0, selectionStart: token.start, selectionEnd: token.end } };
}

export function imageContext(page: OcrPage, region: OcrRegion) {
    return region.contextRegionIds?.length ? region.contextRegionIds.map(id =>
        page.regions.find(value => value.id === id)?.text ?? '').join('\n') : region.text;
}
