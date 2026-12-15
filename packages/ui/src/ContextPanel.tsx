import { useCallback, useEffect, useLayoutEffect, useRef, useState, type PropsWithChildren, type ReactElement, type ReactNode } from 'react';
import { Animated, Easing, Platform, View, ScrollView, useWindowDimensions, type Text as NativeText } from 'react-native';
import * as Primitive from '@rn-primitives/dialog';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { Text } from './Text';
import { Button } from './Button';
import { DialogPortalContext } from './Dialog';
import { revealScrollFocus } from './scrollFocus';
import { BackdropLayer } from './primitives/BackdropLayer';
import { useContextPane } from './Workspace';
import type { TextAnchor } from './InlineWord';
import type { TextBounds } from './InlineWord.types';

const reducedMotion = () => Platform.OS === 'web' && typeof matchMedia === 'function'
    && matchMedia('(prefers-reduced-motion: reduce)').matches;

/** One inspection surface in three presentations: a popup anchored to the word with a pointer, a pane docked
 * beside the source on tablets (the source stays usable, so another word replaces the entry in place), and a
 * panel that slides over the trailing edge on phones.
 */
export function ContextPanel({ title, anchor, onClose, children, headerAction, footer, popover, onPopoverClose, sourceContext, alwaysShowContext = false, opaque = false }: PropsWithChildren<{
    title: string;
    anchor: TextAnchor;
    onClose: () => void;
    headerAction?: ReactElement;
    footer?: ReactNode;
    popover?: ReactNode;
    onPopoverClose?: () => void;
    sourceContext?: string;
    alwaysShowContext?: boolean;
    opaque?: boolean;
}>) {
    const window = useWindowDimensions();
    const pane = useContextPane();
    const docked = pane.presentation === 'docked';
    const slideOver = pane.presentation === 'slideOver';
    const [viewport, setViewport] = useState<{ width: number; height: number } | null>(null);
    const { width, height } = viewport ?? window;
    const { theme } = useUnistyles();
    // Bright content needs a denser backing, including message sources; it stays translucent.
    const solid = opaque || theme.shell.light;
    const material = solid ? theme.media.denseTranslucentPanel : theme.media.translucentPanel;
    const [bounds, setBounds] = useState<TextBounds>(anchor);
    const [headerHeight, setHeaderHeight] = useState(0);
    const [footerHeight, setFooterHeight] = useState(0);
    const [portal, setPortal] = useState<HTMLElement | null>(null);
    // Opening moves focus to the word title, not to Close, so Close is not drawn as the primary control.
    const titleTarget = useRef<NativeText>(null);
    const contentRef = useCallback((node: View | null) => {
        setPortal(Platform.OS === 'web' && typeof HTMLElement !== 'undefined' && node instanceof HTMLElement ? node : null);
    }, []);
    useLayoutEffect(() => {
        let active = true;
        let revision = 0;
        const measure = () => {
            const current = ++revision;
            anchor.measure(value => {
                if (active && current === revision)
                    setBounds(previous => previous.x === value.x && previous.y === value.y &&
                        previous.width === value.width && previous.height === value.height ? previous : value);
            });
        };
        const stop = anchor.subscribe?.(measure);
        measure();
        return () => { active = false; stop?.(); };
    }, [anchor, width, height, theme.textScale, theme.spacing.medium]);
    const { occupy } = pane;
    useEffect(() => docked ? occupy() : undefined, [docked, occupy]);
    const slide = useRef(new Animated.Value(slideOver && !reducedMotion() ? 1 : 0)).current;
    useEffect(() => {
        if (!slideOver) return;
        const entering = Animated.timing(slide, { toValue: 0, duration: 200, easing: Easing.out(Easing.cubic), useNativeDriver: Platform.OS !== 'web' });
        entering.start();
        return () => entering.stop();
    }, [slideOver, slide]);
    // Only a pointer layout anchors the panel to the word; touch layouts own a fixed region.
    const desktop = !pane.presentation && Platform.OS === 'web' && width >= 720;
    // A region applies only to the anchored desktop panel; compact layouts use the full width.
    const region = desktop ? anchor.region : undefined;
    const regionX = region?.x ?? 0;
    const regionWidth = Math.min(region?.width ?? width, width - regionX);
    const above = Math.max(0, bounds.y - 24);
    const below = Math.max(0, height - bounds.y - bounds.height - 24);
    // Keep at least one readable body/action region when enlarged text leaves
    // too little space beside the cue. Compact inspection retains its context.
    const readableHeight = headerHeight + footerHeight + 128;
    const anchored = desktop && Math.max(above, below) >= readableHeight;
    const preferredHeight = 350 * theme.textScale;
    const placeAbove = above >= Math.min(preferredHeight, height * 0.72) || above >= below;
    // Docked, the panel takes the screen's own pane when it has one, else the window's trailing edge.
    const dock = pane.region ?? { x: window.width - pane.width, y: 0, width: pane.width, height: window.height };
    const dockTop = dock.y <= 0 ? pane.windowInsets.top : 0;
    const dockBottom = dock.y + dock.height >= window.height - 1 ? pane.windowInsets.bottom : 0;
    const fills = docked || slideOver;
    const panelWidth = docked ? dock.width : slideOver ? pane.width : Math.min(600, regionWidth - 24);
    const maxHeight = docked ? dock.height - dockTop - dockBottom
        : slideOver ? height - pane.windowInsets.top - pane.windowInsets.bottom
        : anchored ? Math.min(preferredHeight, placeAbove ? above : below)
        : Math.min(height - 40, Math.max(height * 0.75, readableHeight));
    const content = <>
        <BackdropLayer style={[styles.material, { backgroundColor: anchored ? material : theme.media.chrome }]} />
        <View style={styles.header} onLayout={event => setHeaderHeight(event.nativeEvent.layout.height)}>
                <View style={styles.heading}>
                    <Primitive.Title asChild>
                        <Text ref={titleTarget} tabIndex={-1} selectable numberOfLines={2} variant="inspectionTitle" tone="media">{title}</Text>
                    </Primitive.Title>
                </View>
                <View style={styles.headerActions}>
                    {/* Native Description renders Text even with asChild, swallowing the button on iOS. */}
                    {Platform.OS !== 'web' && headerAction ? headerAction :
                        <Primitive.Description asChild>
                            {headerAction ?? <Text tone="media" muted variant="caption">Inspect</Text>}
                        </Primitive.Description>}
                    {/* Desktop dismisses by Escape or a click outside; touch sheets need a visible close. */}
                    {!desktop ? <Button label="Close Inspector" icon="close" iconOnly variant="media" size="compact" onPress={onClose} /> : null}
                </View>
        </View>
        <ScrollView testID="inspector-body" onFocus={revealScrollFocus} style={[styles.scroll, fills && styles.fill]} keyboardShouldPersistTaps="handled" contentContainerStyle={styles.body}>
            {(!anchored || alwaysShowContext) && sourceContext && sourceContext !== title ? <Text tone="media" variant="caption" selectable>{sourceContext}</Text> : null}
            {children}
        </ScrollView>
        {footer ? <ScrollView testID="inspector-footer"
            onFocus={revealScrollFocus}
            onLayout={event => setFooterHeight(event.nativeEvent.layout.height)}
            style={[styles.footer, { maxHeight: Math.max(64, Math.min(maxHeight / 2, maxHeight - headerHeight - 64)) }]}
            contentContainerStyle={[styles.footerContent, styles.footerWrap]} keyboardShouldPersistTaps="handled">
            {footer}
        </ScrollView> : null}
        {popover ? <ScrollView onFocus={revealScrollFocus} style={[styles.popover(solid), { top: headerHeight, bottom: footerHeight,
            maxHeight: Math.max(80, maxHeight - headerHeight - footerHeight) }]}
            contentContainerStyle={styles.popoverContent} keyboardShouldPersistTaps="handled">
            {popover}
        </ScrollView> : null}
    </>;
    const focus = {
        onOpenAutoFocus: (event: Event) => { event.preventDefault(); titleTarget.current?.focus(); },
        onEscapeKeyDown: (event: Event) => {
            if (popover && onPopoverClose) {
                event.preventDefault();
                onPopoverClose();
            }
        },
        onCloseAutoFocus: (event: Event) => { event.preventDefault(); anchor.restoreFocus(); },
    };
    const surface = Platform.OS === 'web' ? 'transparent' : anchored ? theme.media.panel : theme.media.chrome;
    if (docked) return (
        <DialogPortalContext.Provider value={portal}><Primitive.Root open modal={false} onOpenChange={open => { if (!open) onClose(); }}>
            <Primitive.Portal>
                {/* The source stays in use beside the pane: a press there inspects another word, it does not dismiss. */}
                <Primitive.Content asChild {...focus} onInteractOutside={event => event.preventDefault()}>
                    <View ref={contentRef} testID="inspector-panel" style={[styles.panel, styles.docked, {
                        left: dock.x, top: dock.y, width: dock.width, height: dock.height,
                        paddingTop: dockTop, paddingBottom: dockBottom, backgroundColor: surface, borderColor: theme.media.border,
                    }]}>{content}</View>
                </Primitive.Content>
            </Primitive.Portal>
        </Primitive.Root></DialogPortalContext.Provider>
    );
    const panel = (
                        <Primitive.Content asChild {...focus}>
                            <View ref={contentRef} testID="inspector-panel" style={[
                                styles.panel,
                                { backgroundColor: surface, borderColor: theme.media.border },
                                // The dialog primitive wraps the panel in its own element on web, so the height is stated, not flexed.
                                slideOver ? [styles.slidePanel, { height, borderTopLeftRadius: theme.radius + 4, borderBottomLeftRadius: theme.radius + 4,
                                    paddingTop: pane.windowInsets.top, paddingBottom: pane.windowInsets.bottom }] : {
                                    borderRadius: theme.radius + 4,
                                    width: panelWidth,
                                    maxHeight,
                                    minHeight: popover ? Math.min(maxHeight,
                                        headerHeight + footerHeight + (desktop ? 240 : 340) * theme.textScale) : undefined,
                                },
                                slideOver ? null : anchored ? {
                                    position: 'absolute',
                                    left: Math.max(regionX + 12, Math.min(regionX + regionWidth - panelWidth - 12, bounds.x + bounds.width / 2 - panelWidth / 2)),
                                    ...(placeAbove
                                        ? { bottom: height - bounds.y + 12 }
                                        : { top: bounds.y + bounds.height + 12 }),
                                } : { alignSelf: 'center', marginHorizontal: 'auto', marginBottom: 20 },
                            ]}>{content}</View>
                        </Primitive.Content>
    );
    return (
        <DialogPortalContext.Provider value={portal}><Primitive.Root open onOpenChange={open => { if (!open) onClose(); }}>
            <Primitive.Portal>
                <Primitive.Overlay asChild>
                    <View style={[styles.overlay, slideOver && styles.slideOverlay]} onLayout={event => {
                        const { width, height } = event.nativeEvent.layout;
                        setViewport(current => current?.width === width && current.height === height ? current : { width, height });
                    }}>
                        {slideOver ? <Animated.View style={[styles.slideFrame, { width: panelWidth,
                            transform: [{ translateX: slide.interpolate({ inputRange: [0, 1], outputRange: [0, panelWidth] }) }] }]}>{panel}</Animated.View> : panel}
                    </View>
                </Primitive.Overlay>
            </Primitive.Portal>
        </Primitive.Root></DialogPortalContext.Provider>
    );
}
const styles = StyleSheet.create(theme => ({
    overlay: {
        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0, justifyContent: 'flex-end', backgroundColor: 'transparent', _web: {
            position: 'fixed', zIndex: 1000
        }
    }, slideOverlay: {
        flexDirection: 'row', justifyContent: 'flex-end', alignItems: 'stretch', backgroundColor: theme.scrim
    }, slideFrame: {
        height: '100%'
    }, panel: {
        overflow: 'hidden', borderWidth: 1, _web: {
            boxShadow: '0 18px 50px -10px #00000055'
        }
    }, slidePanel: {
        borderRightWidth: 0, borderTopWidth: 0, borderBottomWidth: 0
    }, docked: {
        position: 'absolute', borderTopWidth: 0, borderRightWidth: 0, borderBottomWidth: 0, _web: {
            position: 'fixed', zIndex: 1000, boxShadow: 'none'
        }
    }, material: {
        // Keep blur off the content ancestor so an attached popover can blur
        // the dictionary text beneath it, not inherit a nested backdrop root.
        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
        _web: { backdropFilter: theme.media.backdrop }
    }, header: {
        flexDirection: 'row', flexWrap: 'wrap', alignItems: 'flex-start', gap: theme.spacing.small, flexShrink: 0,
        paddingHorizontal: theme.spacing.medium, paddingTop: theme.spacing.medium, paddingBottom: theme.spacing.small
    }, heading: {
        flexGrow: 1, flexShrink: 1, minWidth: 0, maxWidth: '100%'
    }, headerActions: {
        // Header actions sit in the panel's corner: their own control padding replaces the header inset.
        flexDirection: 'row', alignItems: 'center', flexShrink: 0, gap: theme.spacing.small, marginLeft: 'auto',
        marginTop: -theme.spacing.small, marginRight: -theme.spacing.small
    }, scroll: {
        flexShrink: 1, minHeight: 0
    }, fill: {
        // A full-height pane keeps its footer on the bottom edge however short the entry is.
        flexGrow: 1
    }, body: {
        gap: theme.spacing.compact, paddingHorizontal: theme.spacing.medium, paddingBottom: theme.spacing.medium
    }, footer: {
        flexGrow: 0, flexShrink: 0, borderTopWidth: 1, borderTopColor: theme.media.border,
        backgroundColor: theme.media.footer
    }, footerContent: {
        padding: theme.spacing.small, flexDirection: 'row', flexWrap: 'nowrap', alignItems: 'center', gap: theme.spacing.small
    }, footerWrap: {
        flexWrap: 'wrap'
    }, popover: (opaque: boolean) => ({
        position: 'absolute', left: theme.spacing.medium, right: theme.spacing.medium, maxWidth: 360,
        borderWidth: 1, borderColor: theme.media.border, borderRadius: theme.radius / 2,
        backgroundColor: theme.media.chrome, _web: { backgroundColor: opaque ? theme.media.panel : theme.media.translucentPanel,
            backdropFilter: theme.media.backdrop, boxShadow: '0 8px 24px #00000040' }
    }), popoverContent: {
        padding: theme.spacing.small, gap: theme.spacing.small
    }
}));
