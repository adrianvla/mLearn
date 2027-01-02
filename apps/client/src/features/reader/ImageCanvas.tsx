'use dom';

import { useEffect, useLayoutEffect, useRef, useState, type Ref } from 'react';
import { useDOMImperativeHandle, type DOMImperativeFactory, type DOMProps } from 'expo/dom';
import type { ImageReaderSettings, OcrAnalysisBatch, OcrPage, OcrRect, OcrRegion } from '@mlearn/contracts';
import { DocumentImageLens, DocumentReadingCover, DocumentWord, DocumentWordContent, type InlineDocumentFlow, type TextAnchor, type TextBounds } from '@mlearn/ui/document';
import { imageCrop, layoutSpread } from './imageFlow';
import type { SourceThumbnail } from '@mlearn/ui/source-preview';
import { text, worded, type Language } from '@mlearn/texts';
import { TextsProvider } from '@mlearn/texts/react';
import type { DocumentWriting } from '@mlearn/ui/writing';

export type ImageCanvasRef = { measure: DOMImperativeFactory[string]; restoreFocus: () => void };
export type ImageCanvasPage = { readonly resourceId: string; readonly index: number;
    readonly page: OcrPage | null; readonly batch: Pick<OcrAnalysisBatch, 'regions' | 'annotations'> | null };
export type ImageSelection = { readonly resourceId: string; readonly ocrRevision: number; readonly regionId: string;
    readonly start: number; readonly end: number };
type Display = InlineDocumentFlow & { readonly background: string; readonly writing: DocumentWriting; readonly pageRadius: number;
    /** The language of the interface: a web view has a tree of its own. */
    readonly language: Language;
    /** Free space between the pages and the edge of the canvas. */
    readonly inset: number;
    readonly lens: Parameters<typeof DocumentImageLens>[0]['display'];
    /** Developer mode: recognized regions are outlined and numbered on the page. */
    readonly debug: { readonly outlines: readonly string[]; readonly label: string } | null };
type Natural = { readonly width: number; readonly height: number };
/** The spread on screen: it stays until every page of its successor is decoded. */
type Shown = { readonly key: string; readonly pages: readonly ImageCanvasPage[];
    readonly uris: Readonly<Record<string, string>>; readonly natural: Readonly<Record<string, Natural>> };
type Drag = { readonly resourceId: string; readonly pointer: number; readonly x: number; readonly y: number };

/** Original pixels and source-local geometry live in this narrow rendering
 * boundary. Native OCR, package interpretation and Knowledge never run here.
 */
export default function ImageCanvas({ ref, identity, sourceIdentity, pictures, pages, settings, cropMode, magnifier, selection, display,
    onReady, onImage, onInspect, onMeasured, onCrop, onMagnifierActive, onImageError, onThumbnail, onNavigate }: {
    readonly ref?: Ref<ImageCanvasRef>;
    readonly dom?: DOMProps;
    readonly identity: string;
    readonly sourceIdentity: string;
    /** Goes up when the same pages were read again and must be decoded anew. */
    readonly pictures: number;
    readonly pages: readonly ImageCanvasPage[];
    readonly settings: ImageReaderSettings;
    readonly cropMode: boolean;
    readonly magnifier: boolean;
    readonly selection: ImageSelection | null;
    readonly display: Display;
    readonly onReady: (identity: string) => Promise<void>;
    readonly onImage: (sourceIdentity: string, resourceId: string) => Promise<string>;
    readonly onInspect: (identity: string, occurrence: number, resourceId: string, regionId: string,
        tokenStart: number, bounds: TextBounds) => Promise<void>;
    readonly onMeasured: (identity: string, occurrence: number, request: number, bounds: TextBounds) => Promise<void>;
    readonly onCrop: (identity: string, resourceId: string, crop: OcrRect) => Promise<void>;
    readonly onMagnifierActive: (identity: string, active: boolean) => Promise<void>;
    readonly onImageError: (identity: string, resourceId: string) => Promise<void>;
    readonly onThumbnail: (identity: string, resourceId: string, thumbnail: SourceThumbnail) => Promise<void>;
    readonly onNavigate: (identity: string, direction: 'previous' | 'next') => Promise<void>;
}) {
    const root = useRef<HTMLDivElement>(null);
    const images = useRef(new Map<string, HTMLImageElement>());
    const [shown, setShown] = useState<Shown>({ key: '', pages: [], uris: {}, natural: {} });
    const [loads, setLoads] = useState(0);
    const [size, setSize] = useState<Natural>({ width: 1, height: 1 });
    const anchor = useRef<TextAnchor | null>(null);
    const occurrence = useRef(0);
    const unsubscribe = useRef<(() => void) | null>(null);
    const drag = useRef<Drag | null>(null);
    const [crop, setCrop] = useState<{ resourceId: string; rect: OcrRect } | null>(null);
    const [lensActive, setLensActive] = useState(false);
    const measurement = useRef<HTMLCanvasElement | null>(null);
    const imageCallbacks = useRef({ onImage, onImageError, identity });
    imageCallbacks.current = { onImage, onImageError, identity };
    const pixelKey = JSON.stringify([sourceIdentity, pictures, pages.map(page => page.resourceId)]);
    useEffect(() => {
        let live = true;
        // Pixel data crosses the bridge once per visible source, never again
        // for an Inspector, Knowledge or OCR projection update. The next spread
        // decodes off-screen and replaces the current one in a single render, so
        // a page turn never blanks the canvas.
        void (async () => {
            const uris: Record<string, string> = {}, natural: Record<string, Natural> = {};
            for (const page of pages) {
                try {
                    const uri = await imageCallbacks.current.onImage(sourceIdentity, page.resourceId);
                    const image = new Image(); image.src = uri;
                    await image.decode();
                    uris[page.resourceId] = uri;
                    natural[page.resourceId] = { width: image.naturalWidth, height: image.naturalHeight };
                } catch {
                    if (live) void imageCallbacks.current.onImageError(imageCallbacks.current.identity, page.resourceId);
                }
                if (!live) return;
            }
            setShown({ key: pixelKey, pages, uris, natural });
        })();
        return () => { live = false; };
    }, [pixelKey]);
    // OCR/Knowledge updates of the current spread apply at once; a departing
    // spread keeps its last projection and takes no input while it is replaced.
    const current = shown.key === pixelKey;
    const visiblePages = current ? pages : shown.pages;
    useDOMImperativeHandle<ImageCanvasRef>(ref ?? null, () => ({
        measure(request) {
            if (typeof request !== 'number') return;
            const selected = occurrence.current;
            anchor.current?.measure(bounds => { void onMeasured(identity, selected, request, bounds); });
        },
        restoreFocus() { anchor.current?.restoreFocus(); },
    }), [identity, onMeasured]);
    useLayoutEffect(() => {
        const node = root.current;
        if (!node) return;
        const observer = new ResizeObserver(() => setSize({ width: node.clientWidth, height: node.clientHeight }));
        observer.observe(node);
        return () => observer.disconnect();
    }, []);
    useEffect(() => {
        anchor.current = null; unsubscribe.current?.(); unsubscribe.current = null;
        drag.current = null; setCrop(null);
        return () => { unsubscribe.current?.(); };
    }, [identity, cropMode]);
    useEffect(() => {
        if (pages.length && pages.every(page => images.current.get(page.resourceId)?.complete
            && (images.current.get(page.resourceId)?.naturalWidth ?? 0) > 0))
            void onReady(identity);
    }, [identity, shown, loads, size, pages.length]);

    function activate(resourceId: string, regionId: string, start: number, selected: TextAnchor) {
        unsubscribe.current?.();
        anchor.current = selected;
        const count = ++occurrence.current;
        unsubscribe.current = selected.subscribe?.(() => selected.measure(bounds => {
            void onMeasured(identity, count, 0, bounds);
        })) ?? null;
        void onInspect(identity, count, resourceId, regionId, start, selected);
    }
    function textStyle(region: OcrRegion, width: number, height: number) {
        const vertical = region.orientation === 'topToBottom' || region.orientation?.startsWith('vertical') === true;
        const count = Math.max(1, Array.from(region.text).length);
        let fontSize = vertical ? Math.min(width, height / count) : height;
        if (!vertical) {
            const context = measurement.current?.getContext('2d');
            if (context) {
                context.font = `${fontSize}px ${display.writing.theme}`;
                const measured = context.measureText(region.text).width;
                if (measured > width) fontSize *= width / measured;
            }
        }
        return { fontSize: Math.max(0.5, fontSize), writingMode: vertical
            ? region.orientation === 'vertical-lr' ? 'vertical-lr' as const : 'vertical-rl' as const
            : 'horizontal-tb' as const };
    }
    function regionFrame(region: OcrRegion, frameWidth: number, frameHeight: number) {
        const { topLeft: a, topRight: b, bottomRight: c, bottomLeft: d } = region.quad;
        const vx = { x: (b.x - a.x) * frameWidth, y: (b.y - a.y) * frameHeight };
        const vy = { x: (d.x - a.x) * frameWidth, y: (d.y - a.y) * frameHeight };
        const width = Math.hypot(vx.x, vx.y), height = Math.hypot(vy.x, vy.y);
        const determinant = vx.x * vy.y - vx.y * vy.x;
        if (width < 0.5 || height < 0.5 || Math.abs(determinant) < 0.25) return null;
        const cx = (c.x - a.x) * frameWidth, cy = (c.y - a.y) * frameHeight;
        const endX = (cx * vy.y - cy * vy.x) / determinant * width;
        const endY = (vx.x * cy - vx.y * cx) / determinant * height;
        return { width, height, style: { position: 'absolute' as const, left: a.x * frameWidth, top: a.y * frameHeight,
            width, height, transformOrigin: '0 0',
            transform: `matrix(${vx.x / width},${vx.y / width},${vy.x / height},${vy.y / height},0,0)`,
            clipPath: `polygon(0 0,${width}px 0,${endX}px ${endY}px,0 ${height}px)` } };
    }
    const ordered = settings.direction === 'rtl' ? [...visiblePages].reverse() : visiblePages;
    const natural = (page: ImageCanvasPage) => shown.natural[page.resourceId] ?? { width: 1, height: 1 };
    const spread = layoutSpread(ordered.map(natural), size, settings.fit, display.inset);
    /** Joined pages are round only at the outer edge they share. */
    const corners = (index: number) => {
        const start = !spread.joined || index === 0 ? display.pageRadius : 0;
        const end = !spread.joined || index === ordered.length - 1 ? display.pageRadius : 0;
        return `${start}px ${end}px ${end}px ${start}px`;
    };
    return <TextsProvider value={display.language}><div ref={root} lang={display.writing.lang} role="document" aria-label={worded(display.language, text('reader.imagePages')).text} tabIndex={0}
        onKeyDown={event => {
            if (event.target instanceof Element && event.target.closest('button,input,select,textarea')) return;
            const next = event.key === 'PageDown' || event.key === (settings.direction === 'rtl' ? 'ArrowLeft' : 'ArrowRight');
            const previous = event.key === 'PageUp' || event.key === (settings.direction === 'rtl' ? 'ArrowRight' : 'ArrowLeft');
            if (next || previous) { event.preventDefault(); void onNavigate(identity, next ? 'next' : 'previous'); }
        }}
        style={{ position: 'absolute', inset: 0, overflow: 'auto', background: display.background,
            color: display.color, fontFamily: display.writing.theme, overscrollBehavior: 'contain' }}>
        {/* A canvas measures in the letter shapes of a language only while it stands in the page. */}
        <canvas ref={measurement} aria-hidden="true" width={1} height={1}
            style={{ position: 'absolute', width: 1, height: 1, visibility: 'hidden', pointerEvents: 'none' }} />
        <div style={{ position: 'relative', width: spread.width, height: spread.height }}>
            {ordered.map((page, index) => {
                const frame = spread.frames[index];
                return <div key={page.resourceId} data-source-image={page.resourceId}
                    style={{ position: 'absolute', left: frame.x, top: frame.y, width: frame.width, height: frame.height,
                    overflow: 'hidden', borderRadius: corners(index), touchAction: cropMode ? 'none' : 'auto', cursor: cropMode ? 'crosshair' : 'auto',
                    pointerEvents: current ? 'auto' : 'none' }}
                    onPointerDown={event => {
                        if (!cropMode || event.button !== 0) return;
                        const bounds = event.currentTarget.getBoundingClientRect();
                        drag.current = { resourceId: page.resourceId, pointer: event.pointerId,
                            x: (event.clientX - bounds.x) / bounds.width, y: (event.clientY - bounds.y) / bounds.height };
                        event.currentTarget.setPointerCapture(event.pointerId); event.preventDefault();
                    }}
                    onPointerMove={event => {
                        const start = drag.current;
                        if (!start || start.resourceId !== page.resourceId || start.pointer !== event.pointerId) return;
                        const bounds = event.currentTarget.getBoundingClientRect();
                        const rect = imageCrop({ x: bounds.x + start.x * bounds.width, y: bounds.y + start.y * bounds.height },
                            { x: event.clientX, y: event.clientY }, bounds);
                        setCrop(rect ? { resourceId: page.resourceId, rect } : null);
                    }}
                    onPointerUp={event => {
                        const start = drag.current;
                        if (!start || start.pointer !== event.pointerId) return;
                        drag.current = null; event.currentTarget.releasePointerCapture(event.pointerId);
                        const bounds = event.currentTarget.getBoundingClientRect();
                        const rect = imageCrop({ x: bounds.x + start.x * bounds.width, y: bounds.y + start.y * bounds.height },
                            { x: event.clientX, y: event.clientY }, bounds);
                        if (rect && rect.width * bounds.width >= 3 && rect.height * bounds.height >= 3) {
                            setCrop({ resourceId: page.resourceId, rect }); void onCrop(identity, page.resourceId, rect);
                        }
                    }}
                    onPointerCancel={() => { drag.current = null; setCrop(null); }}>
                    <img ref={node => { if (node) images.current.set(page.resourceId, node); else images.current.delete(page.resourceId); }}
                        src={shown.uris[page.resourceId]}
                        alt={worded(display.language, text('source.page', { page: page.index + 1 })).text} draggable={false}
                        onLoad={event => {
                            const node = event.currentTarget;
                            setLoads(value => value + 1);
                            const preview = document.createElement('canvas');
                            const scale = Math.min(1, 128 / node.naturalWidth, 160 / node.naturalHeight);
                            preview.width = Math.max(1, Math.round(node.naturalWidth * scale));
                            preview.height = Math.max(1, Math.round(node.naturalHeight * scale));
                            const context = preview.getContext('2d');
                            if (context) {
                                context.drawImage(node, 0, 0, preview.width, preview.height);
                                void onThumbnail(identity, page.resourceId, {
                                    uri: preview.toDataURL('image/png'), width: preview.width, height: preview.height,
                                });
                            }
                        }} onError={() => { void onImageError(identity, page.resourceId); }}
                        style={{ display: 'block', width: '100%', height: '100%', userSelect: 'none',
                            visibility: shown.uris[page.resourceId] ? 'visible' : 'hidden' }} />
                    {settings.showOverlay && shown.natural[page.resourceId] && !cropMode ? page.page?.regions.filter(region => !region.readingOf).map(region => {
                        const geometry = regionFrame(region, frame.width, frame.height);
                        if (!geometry) return null;
                        const analyzed = page.batch?.regions.find(item => item.regionId === region.id);
                        return <div key={region.id} data-ocr-region={region.id}
                            style={{ ...geometry.style, whiteSpace: 'pre', lineHeight: 1,
                                // Out of the lens's way, but in place: an inspected word keeps its mark.
                                visibility: lensActive ? 'hidden' : undefined,
                                ...textStyle(region, geometry.width, geometry.height) }}>
                             {analyzed?.tokens.some(token => token.content.kind !== 'text') ? analyzed.tokens.map(token => {
                                const selected = selection?.resourceId === page.resourceId && selection.ocrRevision === page.page?.ocrRevision
                                    && selection.regionId === region.id && token.end > selection.start && token.start < selection.end;
                                return token.content.kind !== 'text' ? <DocumentWord key={token.start} text={token.text} presentation={null}
                                    hiddenText display={display} sourceStart={token.start} highlighted={selected}
                                    status={token.content.kind === 'no_entry' ? undefined : page.batch?.annotations.find(item => item.regionId === region.id && item.tokenStart === token.start)?.status ?? 'pending'}
                                    onActivate={value => activate(page.resourceId, region.id, token.start, value)} />
                                    : <span key={token.start} style={{ color: 'transparent' }}><DocumentWordContent
                                        segments={[{ text: token.text }]} documentFlow={display} sourceStart={token.start} highlighted={selected} /></span>;
                             }) : <span style={{ color: 'transparent' }}>{region.text}</span>}
                        </div>;
                    }) : null}
                    {settings.showOverlay && shown.natural[page.resourceId] && !cropMode
                        ? page.page?.regions.filter(region => region.readingOf).map(region => {
                            const geometry = regionFrame(region, frame.width, frame.height);
                            return geometry ? <div key={region.id} data-ocr-reading={region.id}
                                style={{ ...geometry.style, pointerEvents: 'none' }}>
                                {!settings.showAnnotations ? <DocumentReadingCover text={region.text} /> : null}
                            </div> : null;
                        }) : null}
                    {display.debug && shown.natural[page.resourceId] && !cropMode && page.page ? <RegionOutlines regions={page.page.regions}
                        width={frame.width} height={frame.height} colors={display.debug} fontFamily={display.writing.theme} /> : null}
                    {crop?.resourceId === page.resourceId ? <div aria-hidden="true" style={{
                        position: 'absolute', pointerEvents: 'none', left: `${crop.rect.x * 100}%`, top: `${crop.rect.y * 100}%`,
                        width: `${crop.rect.width * 100}%`, height: `${crop.rect.height * 100}%`,
                        boxSizing: 'border-box', border: `2px solid ${display.selectionColor}`, background: 'rgba(255,255,255,0.15)',
                    }} /> : null}
                </div>;
            })}
        </div>
        <DocumentImageLens viewport={root} images={images.current} identity={pixelKey} enabled={magnifier} disabled={cropMode}
            display={display.lens}
            onActiveChange={active => { setLensActive(active); void onMagnifierActive(identity, active); }} />
    </div></TextsProvider>;
}

/** Developer mode: each recognized region's quad, numbered in recognition order. */
function RegionOutlines({ regions, width, height, colors, fontFamily }: {
    readonly regions: readonly OcrRegion[];
    readonly width: number;
    readonly height: number;
    readonly colors: NonNullable<Display['debug']>;
    readonly fontFamily: string;
}) {
    const canvas = useRef<HTMLCanvasElement>(null);
    useEffect(() => {
        const node = canvas.current;
        const context = node?.getContext('2d');
        if (!node || !context) return;
        const scale = window.devicePixelRatio || 1;
        node.width = Math.round(width * scale); node.height = Math.round(height * scale);
        context.setTransform(scale, 0, 0, scale, 0, 0);
        context.font = `600 11px ${fontFamily}`;
        let blocks = 0;
        for (const region of regions) {
            const ink = colors.outlines[Math.max(0, region.readingOf ? blocks - 1 : blocks) % colors.outlines.length];
            const { topLeft, topRight, bottomRight, bottomLeft } = region.quad;
            const corners = [topLeft, topRight, bottomRight, bottomLeft].map(point => ({ x: point.x * width, y: point.y * height }));
            context.setLineDash(region.readingOf ? [2, 2] : [5, 3]);
            context.lineWidth = 1.5; context.strokeStyle = ink;
            context.beginPath();
            corners.forEach((point, corner) => corner ? context.lineTo(point.x, point.y) : context.moveTo(point.x, point.y));
            context.closePath(); context.stroke();
            if (region.readingOf) continue;
            const label = `Z${blocks++}`;
            const tag = { width: context.measureText(label).width + 8, height: 16 };
            const y = Math.max(0, corners[0].y - tag.height);
            context.fillStyle = ink; context.fillRect(corners[0].x, y, tag.width, tag.height);
            context.fillStyle = colors.label; context.fillText(label, corners[0].x + 4, y + 12);
        }
    }, [regions, width, height, colors, fontFamily]);
    return <canvas ref={canvas} aria-hidden="true" data-ocr-debug={regions.length}
        style={{ position: 'absolute', left: 0, top: 0, width, height, pointerEvents: 'none' }} />;
}
