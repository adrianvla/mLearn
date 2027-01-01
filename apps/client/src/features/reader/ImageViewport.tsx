import { useEffect, useMemo, useRef, useState } from 'react';
import { ActivityIndicator, View, useWindowDimensions } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { DocumentRecord, ImageReaderSettings, OcrRect, SourceAnchor } from '@mlearn/contracts';
import { text } from '@mlearn/texts';
import type { InspectionMode, TextAnchor } from '@mlearn/ui/inline-word';
import { Surface } from '@mlearn/ui/ground';
import type { SourceThumbnail } from '@mlearn/ui/source-preview';
import { useDocumentWriting } from '@mlearn/ui/writing';
import { Text } from '@mlearn/ui/text';
import { Button } from '@mlearn/ui/button';
import { useFormFactor } from '@mlearn/ui/form-factor';
import ImageCanvas, { type ImageCanvasRef } from './ImageCanvas';
import { layoutSpread } from './imageFlow';
import type { ImageReaderPage } from './useImageReader';
import { useSourceAnchor } from './useSourceAnchor';
import { shape, surface, wordLook } from '@mlearn/ui/surface';
import { useInterfaceLanguage } from '@mlearn/texts/react';

/** The same native/DOM anchor owner serves ordinary documents and original
 * image regions. Only bounded IDs/rectangles return from the content surface.
 */

export function ImageViewport({ source, pages, settings, returned, cropMode, magnifier, inspectionMode, recognizing, waiting, pictures, debug, inset,
    onCancelRecognition, onInspect, onCrop, onDismissInspection, onThumbnail, onNavigate, onUnshown }: {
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
    /** How often the shown pages were read again. */
    readonly pictures: number;
    readonly onCancelRecognition: () => void;
    readonly onInspect: (resourceId: string, regionId: string, tokenStart: number, anchor: TextAnchor) => void;
    readonly onCrop: (resourceId: string, crop: OcrRect) => void;
    readonly onDismissInspection: () => void;
    readonly onThumbnail: (resourceId: string, thumbnail: SourceThumbnail) => void;
    readonly onNavigate: (direction: 'previous' | 'next') => void;
    /** Whether a picture of the open pages could not be drawn; the strip says so, where it covers no page. */
    readonly onUnshown: (unshown: boolean) => void;
}) {
    const { theme } = useUnistyles();
    const writing = useDocumentWriting(true, theme.typography.body._web.fontFamily);
    const touched = useFormFactor() !== 'desktop' || useWindowDimensions().width < 720;
    const container = useRef<View>(null);
    const language = useInterfaceLanguage();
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
    const spread = JSON.stringify([pixelIdentity, pictures, pages.map(item => item.descriptor.resourceId)]);
    const spreads = useRef(new Map<string, string>()); spreads.current.set(identity, spread);
    const loading = pages.length > 0 && renderedSpread !== spread && failure !== spread;
    const unshown = pages.length > 0 && failure === spread;
    useEffect(() => { onUnshown(unshown); return () => onUnshown(false); }, [unshown, onUnshown]);
    const anchors = useSourceAnchor(identity, container, canvas);
    const selected = returned?.locator.kind === 'image' ? {
        resourceId: returned.locator.resourceId, ocrRevision: returned.locator.ocrRevision, regionId: returned.locator.regionId,
        start: returned.locator.contextStart + returned.locator.selectionStart,
        end: returned.locator.contextStart + returned.locator.selectionEnd,
    } : null;
    const content = useMemo(() => <ImageCanvas ref={canvas} identity={identity} sourceIdentity={pixelIdentity} pictures={pictures}
        pages={pages.map(item => ({ resourceId: item.descriptor.resourceId, index: item.descriptor.pageIndex,
            page: item.page, batch: item.batch ? { regions: item.batch.regions, annotations: item.batch.annotations } : null }))}
        settings={settings} cropMode={cropMode} magnifier={magnifier} selection={selected}
        display={{ background: theme.surfaceRoles.stage.background, color: theme.colors.text, knownColor: theme.feedback.success, inspectionMode,
            word: wordLook(theme, 'image'), selectionColor: theme.source.selection, writing, language, pageRadius: theme.radius, inset,
            lens: { color: theme.media.text, background: theme.surfaceRoles.popover.background, border: theme.surfaceRoles.popover.border,
                caption: theme.typography.detail },
            debug: debug ? { outlines: (['negative', 'info', 'warning', 'positive'] as const).map(tone => theme.media.pills[tone].text),
                label: theme.media.background } : null }}
        dom={{ useExpoDOMWebView: true, unstable_useExpoModulesBridge: false, scrollEnabled: false,
            style: { flex: 1 }, contentInsetAdjustmentBehavior: 'never' }}
        onImage={async (key, resourceId) => {
            const page = handlers.current.pages.find(item => item.descriptor.resourceId === resourceId);
            if (key !== pixels.current || !page) throw new Error('This source image is no longer visible.');
            if (page.uri === null) throw new Error('This source image could not be delivered.');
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
        // The failure belongs to the pages: a recognition that ends later changes the identity, not the picture.
        onImageError={async key => { const failed = spreads.current.get(key); if (failed) setFailure(failed); }}
        onNavigate={async (key, direction) => {
            if (key === anchors.active.current) handlers.current.onNavigate(direction);
        }} />, [identity, pixelIdentity, pictures, pages, settings, cropMode, magnifier, returned, inspectionMode, debug, inset, theme.radius, theme.colors.accent, theme.media.background, theme.colors.text,
        theme.media.text, theme.media.chrome, theme.media.border, theme.typography.detail,
        theme.feedback.success, theme.source.selection, writing.lang, writing.theme, language]);
    // A page's state stands in its outer lower corner, or below that corner where the canvas has room for all of it.
    const seen = settings.direction === 'rtl' ? [...pages].reverse() : pages;
    const measured = size.width > 0 && pages.every(item => aspects[item.descriptor.resourceId] !== undefined);
    const frames = measured ? layoutSpread(seen.map(item => ({ width: aspects[item.descriptor.resourceId], height: 1 })), size, settings.fit, inset).frames : [];
    const corner = (resourceId: string) => {
        const index = seen.findIndex(item => item.descriptor.resourceId === resourceId);
        const frame = frames[index];
        const height = 40 + theme.spacing.small + (touched ? theme.controls.height.touch : theme.controls.height.compact);
        const below = frame ? Math.max(0, size.height - frame.y - frame.height) : 0;
        const bottom = (below >= height + 2 * theme.spacing.medium ? inset : below) + theme.spacing.medium;
        return seen.length > 1 && index === 0
            ? { bottom, left: Math.max(0, frame?.x ?? 0) + theme.spacing.medium, alignItems: 'flex-start' as const }
            : { bottom, right: Math.max(0, frame ? size.width - frame.x - frame.width : 0) + theme.spacing.medium, alignItems: 'flex-end' as const };
    };
    return <Surface role="stage" ref={container} collapsable={false} style={styles.viewport}
        onLayout={event => { anchors.notify(); setSize({ width: event.nativeEvent.layout.width, height: event.nativeEvent.layout.height }); }}
        testID={pages.length === 0 ? 'reader-image-empty' : rendered === identity ? 'reader-image-ready' : 'reader-image-loading'}
        accessibilityState={{ busy: loading }}>
        {content}
        {loading ? <Surface role="popover" look={{ capsule: true, web: { userSelect: 'none' } }} pointerEvents="none" style={styles.opening} testID="reader-page-opening">
            <ActivityIndicator size="small" color={theme.media.muted} />
            <Text variant="caption" muted accessibilityLiveRegion="polite">{text('reader.openingPage')}</Text>
        </Surface> : null}
        {recognizing ? <View style={[styles.status, corner(recognizing)]} testID="reader-recognizing">
            <Surface role="popover" style={styles.spinner}><ActivityIndicator size="small" color={theme.media.text} /></Surface>
            <Button label={text('reader.recognizing')} accessibilityHint={text('reader.stopsRecognition')} variant="secondary" size="compact"
                onPress={onCancelRecognition} />
        </View> : null}
        {waiting.map(resourceId => <View key={resourceId} style={[styles.status, corner(resourceId)]} testID="reader-recognition-pending">
            <Surface role="popover" style={styles.spinner}><ActivityIndicator size="small" color={theme.media.text} /></Surface>
            <Surface role="popover" look={{ fill: 'dense' }} style={styles.pending(touched)}><Text variant="caption">{text('state.pending')}</Text></Surface>
        </View>)}
    </Surface>;
}
const styles = StyleSheet.create(theme => ({
    viewport: { flex: 1, minWidth: 0, minHeight: 0, overflow: 'hidden' },
    // Translucent over the page that stays visible underneath.
    opening: { position: 'absolute', top: theme.spacing.medium, alignSelf: 'center', flexDirection: 'row', alignItems: 'center',
        gap: theme.spacing.small, paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.small },
    status: { position: 'absolute', gap: theme.spacing.small },
    spinner: { width: 40, height: 40, alignItems: 'center', justifyContent: 'center', ...shape(theme, 'control') },
    // As tall as the button beside it, which is taller where it is touched.
    pending: (touched: boolean) => ({ minHeight: touched ? theme.controls.height.touch : theme.controls.height.compact, justifyContent: 'center', paddingHorizontal: theme.spacing.compact, ...shape(theme, 'control') }),
}));
