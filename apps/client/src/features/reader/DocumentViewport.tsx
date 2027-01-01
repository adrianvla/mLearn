import { useLanguageLook } from '../linguistic';
import { useDocumentWriting } from '@mlearn/ui/writing';
import { Surface } from '@mlearn/ui/ground';
import { wordLook } from '@mlearn/ui/surface';
import { useEffect, useImperativeHandle, useMemo, useRef, useState, type Ref } from 'react';
import { View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { DocumentAnalysisBatch, DocumentPosition, DocumentWindow, SourceAnchor } from '@mlearn/contracts';
import { text } from '@mlearn/texts';
import type { InspectionMode, TextAnchor } from '@mlearn/ui/inline-word';
import type { SourceThumbnail } from '@mlearn/ui/source-preview';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useInlineLevelScale, useStarCollapse } from '../../bootstrap/ViewPreferences';
import DocumentCanvas, { type DocumentCanvasRef, type DocumentImageView, type TextPages } from './DocumentCanvas';
import type { VisiblePassage } from './documentFlow';
import type { PagesReport } from './usePages';
import { useSourceAnchor } from './useSourceAnchor';
import { useInterfaceLanguage } from '@mlearn/texts/react';

/** Only this adapter turns WebView-local CSS pixels into native viewport
 * coordinates. Functions stay here; the DOM bridge carries rectangles/IDs.
 */
export function DocumentViewport({ window: projection, batch: analysis, annotations, inspectionMode, target, pages, openPictures, turner, returned, inspecting, onPosition, onPages, onNeed, onUnshown, onInspect, onThumbnail, onNavigate }: {
    readonly window: DocumentWindow;
    readonly batch: DocumentAnalysisBatch | null;
    readonly annotations: boolean;
    readonly inspectionMode: InspectionMode;
    readonly target: DocumentPosition | null;
    /** How the text is laid out in pages; without it the text scrolls. */
    readonly pages: TextPages | null;
    readonly openPictures: readonly string[];
    /** Turns a page from a control outside the text. */
    readonly turner: Ref<(direction: 'previous' | 'next') => void>;
    readonly returned: SourceAnchor | null;
    readonly inspecting: boolean;
    readonly onPosition: (position: DocumentPosition, checkpoint: boolean, passages: VisiblePassage[]) => void;
    readonly onPages: (report: PagesReport, turned: boolean) => void;
    /** The pages need more of the book than is loaded. */
    readonly onNeed: (direction: 'previous' | 'next') => void;
    /** A picture of the open pages could not be shown, and how to try again. The strip says it, where it covers no text. */
    readonly onUnshown: (failed: { readonly retry: () => void } | null) => void;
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
    const { coloring } = useLanguageLook(window.source.packageId);
    const starCollapse = useStarCollapse();
    const { theme } = useUnistyles();
    const writing = useDocumentWriting(true, theme.typography.body._web.fontFamily);
    const container = useRef<View>(null);
    const language = useInterfaceLanguage();
    const canvas = useRef<DocumentCanvasRef>(null);
    const handlers = useRef({ onPosition, onPages, onNeed, onInspect, onThumbnail, onNavigate });
    handlers.current = { onPosition, onPages, onNeed, onInspect, onThumbnail, onNavigate };
    useImperativeHandle(turner, () => direction => { canvas.current?.turn(direction); });
    const [imageState, setImageState] = useState<{ identity: string; items: DocumentImageView[] }>({ identity: '', items: [] });
    const [imageReload, setImageReload] = useState(0);
    const [renderedIdentity, setRenderedIdentity] = useState('');
    const source = window.source;
    const identity = JSON.stringify([source.id, source.contentRevision, source.parserRevision,
        source.packageId, source.packageVersion, pages ? 'pages' : window.blocks.map(block => [block.resource, block.id])]);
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
        // Asked again for the same passage, a picture stays until its new address is there.
        setImageState(previous => ({ identity, items: imageIds.map(resourceId => ({ resourceId, error: '',
            uri: previous.identity === identity ? previous.items.find(item => item.resourceId === resourceId)?.uri ?? null : null })) }));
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
                            ? { ...item, uri: null, error: text('reader.imageLost') } : item));
                }
            }
        })();
        return () => { live = false; };
        // The letters in a picture are in the writing of the language too, and its address says which.
    }, [host, identity, imageKey, imageReload, writing.lang]);
    const unshown = pages !== null && images.some(image => image.error && openPictures.includes(image.resourceId));
    useEffect(() => {
        onUnshown(unshown ? { retry: () => setImageReload(value => value + 1) } : null);
        return () => onUnshown(null);
    }, [unshown, onUnshown]);
    const selection = returned?.locator.kind === 'document' ? {
        resource: returned.locator.resource, blockId: returned.locator.blockId,
        start: returned.locator.contextStart + returned.locator.selectionStart,
        end: returned.locator.contextStart + returned.locator.selectionEnd,
    } : null;
    // Visible-position display updates must not marshal 64 KiB of unchanged
    // source through the native bridge on every scroll frame. A new projection,
    // appearance, image or accepted theme is a real content-layout update.
    const content = useMemo(() => <DocumentCanvas ref={canvas} identity={identity} parserRevision={source.parserRevision}
            blocks={window.blocks} batch={batch} appearance={source.appearance} target={target} pages={pages} inspecting={inspecting}
            selection={selection} images={images}
            display={{ background: theme.surfaceRoles.page.background, color: theme.colors.text, knownColor: theme.feedback.success, coloring,
                inlineLevelScale, starCollapse, inspectionMode,
                word: wordLook(theme, 'content'), selectionColor: theme.source.selection,
                muted: theme.colors.muted, selection: theme.controls.selected,
                writing, language, textScale: theme.textScale, caption: theme.typography.detail }}
            dom={{ useExpoDOMWebView: true, unstable_useExpoModulesBridge: false, scrollEnabled: false,
                style: { flex: 1 }, contentInsetAdjustmentBehavior: 'never' }}
            onPosition={async (key, point, checkpoint, passages) => {
                if (key !== active.current) return;
                // The native window/footer arrives before the isolated DOM has
                // laid out any source. Only its visible-block report is ready.
                setRenderedIdentity(key);
                handlers.current.onPosition(point, checkpoint, passages);
            }}
            onPages={async (key, report, turned) => {
                if (key !== active.current) return;
                setRenderedIdentity(key);
                handlers.current.onPages(report, turned);
            }}
            onNeed={async (key, direction) => { if (key === active.current) handlers.current.onNeed(direction); }}
            onInspect={async (key, selectedOccurrence, resource, blockId, start, bounds) => {
                if (key !== active.current) return;
                anchors.activate(selectedOccurrence, bounds, anchor => handlers.current.onInspect(resource, blockId, start, anchor));
            }}
            onMeasured={async (key, selectedOccurrence, request, bounds) => {
                if (key === active.current) anchors.measured(selectedOccurrence, request, bounds);
            }}
            onImageError={async (key, resourceId) => {
                if (key === active.current) updateImages(previous => previous.map(item => item.resourceId === resourceId
                    ? { ...item, uri: null, error: text('reader.imageLost') } : item));
            }}
            onThumbnail={async (key, resourceId, thumbnail) => {
                if (key === active.current) handlers.current.onThumbnail(resourceId, thumbnail);
            }}
            onNavigate={async (key, direction) => { if (key === active.current) handlers.current.onNavigate(direction); }} />,
        [identity, window, batch, pages, imageState, inspecting, inlineLevelScale, starCollapse, inspectionMode, theme.shell.canvas, theme.colors.text, theme.colors.accent, theme.radius, theme.feedback.success,
            theme.colors.muted, theme.controls.selected, writing.lang, writing.theme, language, theme.textScale]);
    return <Surface role="page" ref={container} style={styles.viewport}
        testID={renderedIdentity === identity ? 'reader-document-ready' : 'reader-document-loading'}
        accessibilityState={{ busy: renderedIdentity !== identity }}
        onLayout={anchors.notify}>
        {content}
        {renderedIdentity !== identity ? <View pointerEvents="none" style={styles.loading}>
            <Text variant="caption" accessibilityLiveRegion="polite">{text('reader.loadingDocument')}</Text>
        </View> : null}
        {!pages && images.some(image => image.error) ? <Surface role="raised" style={styles.imageFeedback}>
            <Text accessibilityRole="alert" variant="caption">{text('reader.imageInPassageLost')}</Text>
            <Button label={text('action.retry')} accessibilityLabel={text('reader.retryImages')} variant="secondary" size="compact" onPress={() => setImageReload(value => value + 1)} />
        </Surface> : null}
    </Surface>;
}
const styles = StyleSheet.create(theme => ({
    viewport: { flex: 1, minWidth: 0, minHeight: 0, overflow: 'hidden' },
    loading: { position: 'absolute', top: theme.spacing.small, left: theme.spacing.small },
    imageFeedback: { position: 'absolute', bottom: 8, left: 8, right: 8, padding: theme.spacing.small,
        gap: theme.spacing.small },
}));
