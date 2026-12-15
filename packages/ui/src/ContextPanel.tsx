import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type PropsWithChildren, type ReactElement, type ReactNode } from 'react';
import { PanResponder, Platform, Pressable, View, ScrollView, useWindowDimensions, type Text as NativeText } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import * as Primitive from '@rn-primitives/dialog';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { Text } from './Text';
import { Button } from './Button';
import { DialogPortalContext } from './Dialog';
import { revealScrollFocus } from './scrollFocus';
import type { TextAnchor } from './InlineWord';
import type { TextBounds } from './InlineWord.types';
import { useFormFactor } from './formFactor';
export function ContextPanel({ title, anchor, onClose, children, headerAction, footer, popover, onPopoverClose, sourceContext, alwaysShowContext = false, opaque = false, detail = false }: PropsWithChildren<{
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
    /** The content now needs room (details, evidence, relationships): a touch sheet rises to its full detent. */
    detail?: boolean;
}>) {
    const window = useWindowDimensions();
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
    // Touch devices get a bottom sheet with two detents: a peek that leaves the source visible, and full.
    const formFactor = useFormFactor();
    const sheet = formFactor !== 'desktop';
    const insets = useSafeAreaInsets();
    const [detent, setDetent] = useState<'peek' | 'full'>('peek');
    const needsRoom = detail || !!popover;
    useEffect(() => { if (needsRoom) setDetent('full'); }, [needsRoom]);
    const sheetState = useRef({ detent, onClose });
    sheetState.current = { detent, onClose };
    const drag = useMemo(() => PanResponder.create({
        onMoveShouldSetPanResponder: (_event, gesture) => Math.abs(gesture.dy) > 8 && Math.abs(gesture.dy) > Math.abs(gesture.dx),
        onPanResponderRelease: (_event, gesture) => {
            if (gesture.dy < -24) setDetent('full');
            else if (gesture.dy > 24 && sheetState.current.detent === 'full') setDetent('peek');
            else if (gesture.dy > 24) sheetState.current.onClose();
        },
    }), []);
    const desktop = !sheet && Platform.OS === 'web' && width >= 720;
    // A region applies only to the anchored desktop panel; compact layouts use the full width.
    const region = desktop ? anchor.region : undefined;
    const regionX = region?.x ?? 0;
    const regionWidth = Math.min(region?.width ?? width, width - regionX);
    const panelWidth = sheet ? formFactor === 'phone' ? width : Math.min(640, width - 48) : Math.min(600, regionWidth - 24);
    const above = Math.max(0, bounds.y - 24);
    const below = Math.max(0, height - bounds.y - bounds.height - 24);
    // Keep at least one readable body/action region when enlarged text leaves
    // too little space beside the cue. Compact inspection retains its context.
    const readableHeight = headerHeight + footerHeight + 128;
    const anchored = desktop && Math.max(above, below) >= readableHeight;
    const preferredHeight = 350 * theme.textScale;
    const placeAbove = above >= Math.min(preferredHeight, height * 0.72) || above >= below;
    const maxHeight = anchored
        ? Math.min(preferredHeight, placeAbove ? above : below)
        : sheet ? Math.min(height - insets.top - 24, Math.max(height * (detent === 'full' ? 0.88 : 0.44), readableHeight))
        : Math.min(height - 40, Math.max(height * 0.75, readableHeight));
    return (
        <DialogPortalContext.Provider value={portal}><Primitive.Root open onOpenChange={open => { if (!open) onClose(); }}>
            <Primitive.Portal>
                <Primitive.Overlay asChild>
                    <View style={styles.overlay} onLayout={event => {
                        const { width, height } = event.nativeEvent.layout;
                        setViewport(current => current?.width === width && current.height === height ? current : { width, height });
                    }}>
                        <Primitive.Content asChild onOpenAutoFocus={event => {
                            event.preventDefault(); titleTarget.current?.focus();
                        }} onEscapeKeyDown={event => {
                            if (popover && onPopoverClose) {
                                event.preventDefault();
                                onPopoverClose();
                            }
                        }} onCloseAutoFocus={event => {
                            event.preventDefault();
                            anchor.restoreFocus();
                        }}>
                            <View ref={contentRef} testID="inspector-panel" style={[
                                styles.panel,
                                {
                                    backgroundColor: Platform.OS === 'web' ? 'transparent' : anchored ? theme.media.panel : theme.media.chrome,
                                    borderColor: theme.media.border,
                                    borderRadius: theme.radius + 4,
                                    width: panelWidth,
                                    maxHeight,
                                    minHeight: popover ? Math.min(maxHeight,
                                        headerHeight + footerHeight + (desktop ? 240 : 340) * theme.textScale) : undefined,
                                },
                                anchored ? {
                                    position: 'absolute',
                                    left: Math.max(regionX + 12, Math.min(regionX + regionWidth - panelWidth - 12, bounds.x + bounds.width / 2 - panelWidth / 2)),
                                    ...(placeAbove
                                        ? { bottom: height - bounds.y + 12 }
                                        : { top: bounds.y + bounds.height + 12 }),
                                } : sheet ? {
                                    alignSelf: 'center', marginHorizontal: 'auto', height: detent === 'full' ? maxHeight : undefined,
                                    borderRadius: 0, borderTopLeftRadius: theme.radius + 12, borderTopRightRadius: theme.radius + 12,
                                    borderBottomWidth: 0, ...(formFactor === 'phone' ? { borderLeftWidth: 0, borderRightWidth: 0 } : {}),
                                } : { alignSelf: 'center', marginHorizontal: 'auto', marginBottom: 20 },
                            ]}>
                                {Platform.OS === 'web' ? <View pointerEvents="none"
                                    style={[styles.material, { backgroundColor: anchored ? material : sheet ? solid ? theme.media.panel : theme.media.denseTranslucentPanel : theme.media.chrome }]} /> : null}
                                {sheet ? <View style={styles.grabber} {...drag.panHandlers}>
                                    <Pressable accessibilityRole="button" aria-expanded={detent === 'full'}
                                        accessibilityLabel={detent === 'full' ? 'Collapse Inspector' : 'Expand Inspector'}
                                        onPress={() => setDetent(current => current === 'full' ? 'peek' : 'full')} style={styles.grabberTarget}>
                                        <View style={styles.grabberPill} />
                                    </Pressable>
                                </View> : null}
                                <View style={[styles.header, sheet && styles.sheetHeader]} onLayout={event => setHeaderHeight(event.nativeEvent.layout.height)}>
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
                                <ScrollView testID="inspector-body" onFocus={revealScrollFocus} style={styles.scroll} keyboardShouldPersistTaps="handled"
                                    contentContainerStyle={[styles.body, sheet && styles.sheetBody, sheet && !footer && { paddingBottom: theme.spacing.medium + insets.bottom }]}>
                                    {(!anchored || alwaysShowContext) && sourceContext && sourceContext !== title ? <Text tone="media" variant="caption" selectable>{sourceContext}</Text> : null}
                                    {children}
                                </ScrollView>
                                {footer ? <ScrollView testID="inspector-footer"
                                    onFocus={revealScrollFocus}
                                    onLayout={event => setFooterHeight(event.nativeEvent.layout.height)}
                                    style={[styles.footer, { maxHeight: Math.max(64, Math.min(maxHeight / 2, maxHeight - headerHeight - 64)) }]}
                                    contentContainerStyle={[styles.footerContent, styles.footerWrap,
                                        sheet && { paddingBottom: theme.spacing.small + insets.bottom }]} keyboardShouldPersistTaps="handled">
                                    {footer}
                                </ScrollView> : null}
                                {popover ? <ScrollView onFocus={revealScrollFocus} style={[styles.popover(solid), { top: headerHeight, bottom: footerHeight,
                                    maxHeight: Math.max(80, maxHeight - headerHeight - footerHeight) }]}
                                    contentContainerStyle={styles.popoverContent} keyboardShouldPersistTaps="handled">
                                    {popover}
                                </ScrollView> : null}
                            </View>
                        </Primitive.Content>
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
    }, panel: {
        overflow: 'hidden', borderWidth: 1, _web: {
            boxShadow: '0 18px 50px -10px #00000055'
        }
    }, material: {
        // Keep blur off the content ancestor so an attached popover can blur
        // the dictionary text beneath it, not inherit a nested backdrop root.
        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
        _web: { backdropFilter: theme.media.backdrop }
    }, header: {
        flexDirection: 'row', flexWrap: 'wrap', alignItems: 'flex-start', gap: theme.spacing.small, flexShrink: 0,
        paddingHorizontal: theme.spacing.medium, paddingTop: theme.spacing.medium, paddingBottom: theme.spacing.small
    }, sheetHeader: {
        paddingTop: theme.spacing.large, paddingHorizontal: theme.spacing.large
    }, sheetBody: {
        // Sense markers hang in this inset, which a full-width sheet has no border to hold.
        paddingHorizontal: theme.spacing.large
    }, grabber: {
        // Centred over the header's empty middle; the title and corner actions keep their own targets.
        position: 'absolute', top: 0, left: '50%', marginLeft: -48, width: 96, zIndex: 1
    }, grabberTarget: {
        height: 44, alignItems: 'center', paddingTop: theme.spacing.small, _web: { cursor: 'grab', touchAction: 'none' }
    }, grabberPill: {
        width: 36, height: 5, borderRadius: 3, backgroundColor: theme.media.metadata
    }, heading: {
        flexGrow: 1, flexShrink: 1, minWidth: 0, maxWidth: '100%'
    }, headerActions: {
        // Header actions sit in the panel's corner: their own control padding replaces the header inset.
        flexDirection: 'row', alignItems: 'center', flexShrink: 0, gap: theme.spacing.small, marginLeft: 'auto',
        marginTop: -theme.spacing.small, marginRight: -theme.spacing.small
    }, scroll: {
        flexShrink: 1, minHeight: 0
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
