import { useMemo, useRef, useState } from 'react';
import { ActivityIndicator, View, useWindowDimensions } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { DocumentRecord, ImageReaderSettings, OcrRect, SourceAnchor } from '@mlearn/contracts';
import type { InspectionMode, TextAnchor } from '@mlearn/ui/inline-word';
import type { SourceThumbnail } from '@mlearn/ui/source-preview';
import { Text } from '@mlearn/ui/text';
import { Button } from '@mlearn/ui/button';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import ImageCanvas, { type ImageCanvasRef } from './ImageCanvas';
import { layoutSpread } from './imageFlow';
import type { ImageReaderPage } from './useImageReader';
import { useSourceAnchor } from './useSourceAnchor';
import { shape, surface, wordMaterial } from '@mlearn/ui/surface';

/** The same native/DOM anchor owner serves ordinary documents and original
 * image regions. Only bounded IDs/rectangles return from the content surface.
 */
export type PageNotice = { readonly message: string; readonly action: string | null; readonly onAction: () => void };

export function ImageViewport({ source, pages, settings, returned, cropMode, magnifier, inspectionMode, recognizing, waiting, notice, debug, inset,
    onCancelRecognition, onInspect, onCrop, onDismissInspection, onThumbnail, onNavigate, onRetry }: {
    readonly source: DocumentRecord;
    /** Developer mode draws the recognized regions on the page. */
    readonly debug: boolean;
    readonly pages: readonly ImageReaderPage[];
    readonly settings: ImageReaderSettings;
    readonly returned: SourceAnchor | null;
    readonly cropMode: boolean;
    readonly magnifier: boolean;
    readonly inspectionMode: InspectionMode;
    /** The page being recognized, and those of this spread that wait for it. */
    readonly recognizing: string | null;
    readonly waiting: readonly string[];
    /** Free space around the pages. */
    readonly inset: number;
    readonly notice: PageNotice | null;
    readonly onCancelRecognition: () => void;
    readonly onInspect: (resourceId: string, regionId: string, tokenStart: number, anchor: TextAnchor) => void;
    readonly onCrop: (resourceId: string, crop: OcrRect) => void;
    readonly onDismissInspection: () => void;
    readonly onThumbnail: (resourceId: string, thumbnail: SourceThumbnail) => void;
    readonly onNavigate: (direction: 'previous' | 'next') => void;
    readonly onRetry: () => void;
}) {
    const { theme } = useUnistyles();
    const touched = useFormFactor() !== 'desktop' || useWindowDimensions().width < 720;
    const container = useRef<View>(null);
    const canvas = useRef<ImageCanvasRef>(null);
    const handlers = useRef({ pages, onInspect, onCrop, onDismissInspection, onThumbnail, onNavigate });
    handlers.current = { pages, onInspect, onCrop, onDismissInspection, onThumbnail, onNavigate };
    const [rendered, setRendered] = useState('');
    const [renderedSpread, setRenderedSpread] = useState('');
    const [failure, setFailure] = useState('');
    const [size, setSize] = useState({ width: 0, height: 0 });
    const [aspects, setAspects] = useState<Record<string, number>>({});
    const pixelIdentity = JSON.stringify([source.id, source.contentRevision]);
    const pixels = useRef(pixelIdentity); pixels.current = pixelIdentity;
    const identity = JSON.stringify([pixelIdentity, source.packageId, source.packageVersion,
        pages.map(item => [item.descriptor.resourceId, item.page?.ocrRevision, item.batch?.packageRevision])]);
    // Only new page pixels count as opening; a recognition or lookup revision
    // of the page already on screen is not a page load.
    const spread = JSON.stringify([pixelIdentity, pages.map(item => item.descriptor.resourceId)]);
    const spreads = useRef(new Map<string, string>()); spreads.current.set(identity, spread);
    const loading = pages.length > 0 && renderedSpread !== spread && failure !== identity;
    const anchors = useSourceAnchor(identity, container, canvas);
    const selected = returned?.locator.kind === 'image' ? {
        resourceId: returned.locator.resourceId, ocrRevision: returned.locator.ocrRevision, regionId: returned.locator.regionId,
        start: returned.locator.contextStart + returned.locator.selectionStart,
        end: returned.locator.contextStart + returned.locator.selectionEnd,
    } : null;
    const content = useMemo(() => <ImageCanvas ref={canvas} identity={identity} sourceIdentity={pixelIdentity}
        pages={pages.map(item => ({ resourceId: item.descriptor.resourceId, index: item.descriptor.pageIndex,
            page: item.page, batch: item.batch ? { regions: item.batch.regions, annotations: item.batch.annotations } : null }))}
        settings={settings} cropMode={cropMode} magnifier={magnifier} selection={selected}
        display={{ background: theme.surfaceRoles.stage.background, color: theme.colors.text, knownColor: theme.feedback.success, inspectionMode,
            word: wordMaterial(theme, 'image'), selectionColor: theme.source.selection, fontFamily: theme.typography.body._web.fontFamily, pageRadius: theme.radius, inset,
            lens: { color: theme.media.text, background: theme.surfaceRoles.popover.background, border: theme.surfaceRoles.popover.border,
                caption: theme.typography.detail },
            debug: debug ? { outlines: (['negative', 'info', 'warning', 'positive'] as const).map(tone => theme.media.pills[tone].text),
                label: theme.media.background } : null }}
        dom={{ useExpoDOMWebView: true, unstable_useExpoModulesBridge: false, scrollEnabled: false,
            style: { flex: 1 }, contentInsetAdjustmentBehavior: 'never' }}
        onImage={async (key, resourceId) => {
            const page = handlers.current.pages.find(item => item.descriptor.resourceId === resourceId);
            if (key !== pixels.current || !page) throw new Error('This source image is no longer visible.');
            return page.uri;
        }}
        onReady={async key => {
            if (key !== anchors.active.current) return;
            setRendered(key); setRenderedSpread(spreads.current.get(key) ?? ''); setFailure('');
            spreads.current = new Map([[key, spreads.current.get(key) ?? '']]);
        }}
        onInspect={async (key, occurrence, resourceId, regionId, start, bounds) => {
            if (key === anchors.active.current)
                anchors.activate(occurrence, bounds, anchor => handlers.current.onInspect(resourceId, regionId, start, anchor));
        }}
        onMeasured={async (key, occurrence, request, bounds) => {
            if (key === anchors.active.current) anchors.measured(occurrence, request, bounds);
        }}
        onCrop={async (key, resourceId, crop) => {
            if (key === anchors.active.current) handlers.current.onCrop(resourceId, crop);
        }}
        onMagnifierActive={async (key, active) => {
            if (key === anchors.active.current && active) handlers.current.onDismissInspection();
        }}
        onThumbnail={async (key, resourceId, thumbnail) => {
            if (key !== anchors.active.current) return;
            handlers.current.onThumbnail(resourceId, thumbnail);
            const aspect = thumbnail.width / thumbnail.height;
            setAspects(previous => previous[resourceId] === aspect ? previous : { ...previous, [resourceId]: aspect });
        }}
        onImageError={async key => { if (key === anchors.active.current) setFailure(key); }}
        onNavigate={async (key, direction) => {
            if (key === anchors.active.current) handlers.current.onNavigate(direction);
        }} />, [identity, pixelIdentity, pages, settings, cropMode, magnifier, returned, inspectionMode, debug, inset, theme.radius, theme.colors.accent, theme.media.background, theme.colors.text,
        theme.media.text, theme.media.chrome, theme.media.border, theme.typography.detail,
        theme.feedback.success, theme.source.selection, theme.typography.body._web.fontFamily]);
    // A page's state stands in its outer lower corner, or below that corner where the canvas has room for all of it.
    const seen = settings.direction === 'rtl' ? [...pages].reverse() : pages;
    const measured = size.width > 0 && pages.every(item => aspects[item.descriptor.resourceId] !== undefined);
    const frames = measured ? layoutSpread(seen.map(item => ({ width: aspects[item.descriptor.resourceId], height: 1 })), size, settings.fit, inset).frames : [];
    const corner = (resourceId?: string) => {
        const index = resourceId ? seen.findIndex(item => item.descriptor.resourceId === resourceId) : seen.length - 1;
        const frame = frames[index];
        const height = 40 + theme.spacing.small + (touched ? theme.controls.height.touch : theme.controls.height.compact);
        const below = frame ? Math.max(0, size.height - frame.y - frame.height) : 0;
        const bottom = (below >= height + 2 * theme.spacing.medium ? inset : below) + theme.spacing.medium;
        return seen.length > 1 && index === 0
            ? { bottom, left: Math.max(0, frame?.x ?? 0) + theme.spacing.medium, alignItems: 'flex-start' as const }
            : { bottom, right: Math.max(0, frame ? size.width - frame.x - frame.width : 0) + theme.spacing.medium, alignItems: 'flex-end' as const };
    };
    return <View ref={container} collapsable={false} style={styles.viewport}
        onLayout={event => { anchors.notify(); setSize({ width: event.nativeEvent.layout.width, height: event.nativeEvent.layout.height }); }}
        testID={pages.length === 0 ? 'reader-image-empty' : rendered === identity ? 'reader-image-ready' : 'reader-image-loading'}
        accessibilityState={{ busy: loading }}>
        {content}
        {loading ? <View pointerEvents="none" style={styles.opening} testID="reader-page-opening">
            <ActivityIndicator size="small" color={theme.media.muted} />
            <Text tone="media" variant="caption" muted accessibilityLiveRegion="polite">Opening page…</Text>
        </View> : null}
        {failure === identity ? <View style={styles.failure}>
            <FailureNotice tone="media" message="This page couldn’t be shown." testID="reader-page-failure">
                <Button label="Retry" accessibilityLabel="Retry showing this page" variant="secondary" size="compact" onPress={onRetry} />
            </FailureNotice>
        </View> : null}
        {recognizing ? <View style={[styles.status, corner(recognizing)]} testID="reader-recognizing">
            <View style={styles.spinner}><ActivityIndicator size="small" color={theme.media.text} /></View>
            <Button label="Recognizing…" accessibilityHint="Stops text recognition" variant="media" size="compact"
                onPress={onCancelRecognition} />
        </View> : notice ? <View style={[styles.status, corner()]} testID="reader-recognition-notice">
            <View style={styles.notice}>
                <Text variant="caption" accessibilityRole="alert">{notice.message}</Text>
                {notice.action ? <Button label={notice.action} variant="secondary" size="compact" onPress={notice.onAction} /> : null}
            </View>
        </View> : null}
        {waiting.map(resourceId => <View key={resourceId} style={[styles.status, corner(resourceId)]} testID="reader-recognition-pending">
            <View style={styles.spinner}><ActivityIndicator size="small" color={theme.media.text} /></View>
            <View style={styles.pending(touched)}><Text tone="media" variant="caption">Pending…</Text></View>
        </View>)}
    </View>;
}
const styles = StyleSheet.create(theme => ({
    viewport: { flex: 1, minWidth: 0, minHeight: 0, overflow: 'hidden', ...surface(theme, 'stage') },
    // Translucent over the page that stays visible underneath.
    opening: { position: 'absolute', top: theme.spacing.medium, alignSelf: 'center', flexDirection: 'row', alignItems: 'center',
        gap: theme.spacing.small, paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.small,
        ...surface(theme, 'popover', { capsule: true, web: { userSelect: 'none' } }) },
    failure: { position: 'absolute', top: theme.spacing.medium, alignSelf: 'center', maxWidth: 360,
        padding: theme.spacing.medium, ...surface(theme, 'popover') },
    status: { position: 'absolute', gap: theme.spacing.small },
    spinner: { width: 40, height: 40, alignItems: 'center', justifyContent: 'center', ...surface(theme, 'popover'), ...shape(theme, 'control') },
    // As tall as the button beside it, which is taller where it is touched.
    pending: (touched: boolean) => ({ minHeight: touched ? theme.controls.height.touch : theme.controls.height.compact, justifyContent: 'center', paddingHorizontal: theme.spacing.compact,
        ...surface(theme, 'popover', { fill: 'dense' }), ...shape(theme, 'control') }),
    notice: { maxWidth: 320, padding: theme.spacing.small, gap: theme.spacing.small, alignItems: 'flex-start',
        ...surface(theme, 'raised') },
}));
