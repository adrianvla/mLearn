import { useTextColoring } from '../linguistic';
import { useEffect, useMemo, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { DocumentAnalysisBatch, DocumentPosition, DocumentWindow, SourceAnchor } from '@mlearn/contracts';
import type { InspectionMode, TextAnchor } from '@mlearn/ui/inline-word';
import type { SourceThumbnail } from '@mlearn/ui/source-preview';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useInlineLevelScale, useStarCollapse } from '../../bootstrap/ViewPreferences';
import DocumentCanvas, { type DocumentCanvasRef, type DocumentImageView } from './DocumentCanvas';
import type { VisiblePassage } from './documentFlow';
import { useSourceAnchor } from './useSourceAnchor';

/** Only this adapter turns WebView-local CSS pixels into native viewport
 * coordinates. Functions stay here; the DOM bridge carries rectangles/IDs.
 */
export function DocumentViewport({ window: projection, batch: analysis, annotations, inspectionMode, target, returned, inspecting, chromeInsets, onPosition, onInspect, onThumbnail, onNavigate, onChrome }: {
    readonly window: DocumentWindow;
    readonly batch: DocumentAnalysisBatch | null;
    readonly annotations: boolean;
    readonly inspectionMode: InspectionMode;
    readonly target: DocumentPosition | null;
    readonly returned: SourceAnchor | null;
    readonly inspecting: boolean;
    readonly chromeInsets: { readonly top: number; readonly bottom: number };
    readonly onChrome: (shown: boolean) => void;
    readonly onPosition: (position: DocumentPosition, checkpoint: boolean, passages: VisiblePassage[]) => void;
    readonly onInspect: (resource: string, blockId: string, start: number, anchor: TextAnchor) => void;
    readonly onThumbnail: (resourceId: string, thumbnail: SourceThumbnail) => void;
    readonly onNavigate: (direction: 'previous' | 'next') => void;
}) {
    const host = useRuntime();
    // Hidden reading annotations are presentation only; source readings stay stored.
    const window = useMemo(() => annotations ? projection
        : { ...projection, blocks: projection.blocks.map(block => ({ ...block, readings: [] })) }, [projection, annotations]);
    const batch = useMemo(() => annotations || !analysis ? analysis : { ...analysis, blocks: analysis.blocks.map(block => ({ ...block,
        tokens: block.tokens.map(token => token.presentation ? { ...token, presentation: { ...token.presentation, readings: [] } } : token) })) },
        [analysis, annotations]);
    const inlineLevelScale = useInlineLevelScale();
    const coloring = useTextColoring(window.source.packageId);
    const starCollapse = useStarCollapse();
    const { theme } = useUnistyles();
    const container = useRef<View>(null);
    const canvas = useRef<DocumentCanvasRef>(null);
    const handlers = useRef({ onPosition, onInspect, onThumbnail, onNavigate, onChrome });
    handlers.current = { onPosition, onInspect, onThumbnail, onNavigate, onChrome };
    const [imageState, setImageState] = useState<{ identity: string; items: DocumentImageView[] }>({ identity: '', items: [] });
    const [imageReload, setImageReload] = useState(0);
    const [renderedIdentity, setRenderedIdentity] = useState('');
    const source = window.source;
    const identity = JSON.stringify([source.id, source.contentRevision, source.parserRevision,
        source.packageId, source.packageVersion, window.blocks.map(block => [block.resource, block.id])]);
    const anchors = useSourceAnchor(identity, container, canvas);
    const active = anchors.active;
    const imageIds = [...new Set(window.blocks.flatMap(block => block.image ? [block.image.resourceId] : []))];
    const imageKey = JSON.stringify(imageIds);
    const images = imageState.identity === identity ? imageState.items : [];
    function updateImages(update: (previous: DocumentImageView[]) => DocumentImageView[]) {
        setImageState(previous => previous.identity === identity ? { identity, items: update(previous.items) } : previous);
    }
    useEffect(() => {
        let live = true;
        setImageState({ identity, items: imageIds.map(resourceId => ({ resourceId, uri: null, error: '' })) });
        if (!host.available) return;
        void (async () => {
            for (const resourceId of imageIds) {
                if (!live) break;
                try {
                    const location = await host.client.documentResource(source.id, resourceId);
                    if (!live) break;
                    const uri = await host.documents.uri(location);
                    if (live && active.current === identity)
                        updateImages(previous => previous.map(item => item.resourceId === resourceId ? { ...item, uri, error: '' } : item));
                } catch (cause) {
                    if (live && active.current === identity)
                        updateImages(previous => previous.map(item => item.resourceId === resourceId
                            ? { ...item, uri: null, error: 'This image couldn’t be shown.' } : item));
                }
            }
        })();
        return () => { live = false; };
    }, [host, identity, imageKey, imageReload]);
    const selection = returned?.locator.kind === 'document' ? {
        resource: returned.locator.resource, blockId: returned.locator.blockId,
        start: returned.locator.contextStart + returned.locator.selectionStart,
        end: returned.locator.contextStart + returned.locator.selectionEnd,
    } : null;
    // Visible-position display updates must not marshal 64 KiB of unchanged
    // source through the native bridge on every scroll frame. A new projection,
    // appearance, image or accepted theme is a real content-layout update.
    const content = useMemo(() => <DocumentCanvas ref={canvas} identity={identity} parserRevision={source.parserRevision}
            blocks={window.blocks} batch={batch} appearance={source.appearance} target={target} inspecting={inspecting}
            selection={selection} images={images} chromeInsets={chromeInsets}
            onChrome={async (key, shown) => { if (key === active.current) handlers.current.onChrome(shown); }}
            display={{ background: theme.shell.canvas, color: theme.colors.text, knownColor: theme.feedback.success, coloring,
                inlineLevelScale, starCollapse, inspectionMode,
                selectionColor: theme.source.selection,
                muted: theme.colors.muted, selection: theme.controls.selected,
                fontFamily: theme.typography.body._web.fontFamily, textScale: theme.textScale, caption: theme.typography.detail }}
            dom={{ useExpoDOMWebView: true, unstable_useExpoModulesBridge: false, scrollEnabled: false,
                style: { flex: 1 }, contentInsetAdjustmentBehavior: 'never' }}
            onPosition={async (key, point, checkpoint, passages) => {
                if (key !== active.current) return;
                // The native window/footer arrives before the isolated DOM has
                // laid out any source. Only its visible-block report is ready.
                setRenderedIdentity(key);
                handlers.current.onPosition(point, checkpoint, passages);
            }}
            onInspect={async (key, selectedOccurrence, resource, blockId, start, bounds) => {
                if (key !== active.current) return;
                anchors.activate(selectedOccurrence, bounds, anchor => handlers.current.onInspect(resource, blockId, start, anchor));
            }}
            onMeasured={async (key, selectedOccurrence, request, bounds) => {
                if (key === active.current) anchors.measured(selectedOccurrence, request, bounds);
            }}
            onImageError={async (key, resourceId) => {
                if (key === active.current) updateImages(previous => previous.map(item => item.resourceId === resourceId
                    ? { ...item, uri: null, error: 'This image couldn’t be shown.' } : item));
            }}
            onThumbnail={async (key, resourceId, thumbnail) => {
                if (key === active.current) handlers.current.onThumbnail(resourceId, thumbnail);
            }}
            onNavigate={async (key, direction) => { if (key === active.current) handlers.current.onNavigate(direction); }} />,
        [identity, window, batch, imageState, inspecting, chromeInsets.top, chromeInsets.bottom, inlineLevelScale, starCollapse, inspectionMode, theme.shell.canvas, theme.colors.text, theme.feedback.success,
            theme.colors.muted, theme.controls.selected, theme.typography.body._web.fontFamily, theme.textScale]);
    return <View ref={container} style={styles.viewport}
        testID={renderedIdentity === identity ? 'reader-document-ready' : 'reader-document-loading'}
        accessibilityState={{ busy: renderedIdentity !== identity }}
        onLayout={anchors.notify}>
        {content}
        {renderedIdentity !== identity ? <View pointerEvents="none" style={[styles.loading, { top: theme.spacing.small + chromeInsets.top }]}>
            <Text variant="caption" accessibilityLiveRegion="polite">Loading document…</Text>
        </View> : null}
        {images.some(image => image.error) ? <View style={[styles.imageFeedback, { bottom: 8 + chromeInsets.bottom }]}>
            <Text accessibilityRole="alert" variant="caption">An image in this passage couldn’t be shown.</Text>
            <Button label="Retry" accessibilityLabel="Retry showing images" variant="secondary" size="compact" onPress={() => setImageReload(value => value + 1)} />
        </View> : null}
    </View>;
}
const styles = StyleSheet.create(theme => ({
    viewport: { flex: 1, minWidth: 0, minHeight: 0, overflow: 'hidden', backgroundColor: theme.shell.canvas },
    loading: { position: 'absolute', top: theme.spacing.small, left: theme.spacing.small },
    imageFeedback: { position: 'absolute', bottom: 8, left: 8, right: 8, padding: theme.spacing.small,
        gap: theme.spacing.small, borderRadius: theme.radius, backgroundColor: theme.colors.surface },
}));
