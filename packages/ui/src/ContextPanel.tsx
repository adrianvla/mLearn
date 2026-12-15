import { useCallback, useLayoutEffect, useRef, useState, type PropsWithChildren, type ReactElement, type ReactNode } from 'react';
import { Platform, Pressable, View, ScrollView, useWindowDimensions, type Text as NativeText } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import * as Primitive from '@rn-primitives/dialog';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { Text } from './Text';
import { Button } from './Button';
import { DialogPortalContext } from './Dialog';
import { revealScrollFocus } from './scrollFocus';
import { useFormFactor } from './formFactor';
import { useSourceLift } from './Provider';
import type { TextAnchor } from './InlineWord';
import type { TextBounds } from './InlineWord.types';
export function ContextPanel({ title, anchor, onClose, children, headerAction, footer, popover, onPopoverClose, sourceContext, alwaysShowContext = false, opaque = false, expanded = false }: PropsWithChildren<{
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
    /** Touch drawer: the content asks for the tall detent, as the learner can with the grabber. */
    expanded?: boolean;
}>) {
    const window = useWindowDimensions();
    const [viewport, setViewport] = useState<{ width: number; height: number } | null>(null);
    const { width, height } = viewport ?? window;
    const { theme } = useUnistyles();
    // Bright content needs a denser backing, including message sources; it stays translucent.
    const solid = opaque || theme.shell.light;
    const material = solid ? theme.media.denseTranslucentPanel : theme.media.translucentPanel;
    const insets = useSafeAreaInsets();
    // A touch device gets one bottom drawer at any width; a pointer window keeps the anchored panel.
    const drawer = useFormFactor() !== 'desktop';
    const { lift, setLift } = useSourceLift();
    const applied = useRef(lift); applied.current = lift;
    const [raised, setRaised] = useState(false);
    const [panelHeight, setPanelHeight] = useState(0);
    // Where the word sits with the screens at rest: a measurement includes the lift applied at that moment.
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
            anchor.measure(measured => {
                const value = { ...measured, y: measured.y + applied.current };
                if (active && current === revision)
                    setBounds(previous => previous.x === value.x && previous.y === value.y &&
                        previous.width === value.width && previous.height === value.height ? previous : value);
            });
        };
        const stop = anchor.subscribe?.(measure);
        measure();
        return () => { active = false; stop?.(); };
    }, [anchor, width, height, theme.textScale, theme.spacing.medium, lift]);
    const desktop = !drawer && Platform.OS === 'web' && width >= 720;
    // A region applies only to the anchored desktop panel; compact layouts use the full width.
    const region = desktop ? anchor.region : undefined;
    const regionX = region?.x ?? 0;
    const regionWidth = Math.min(region?.width ?? width, width - regionX);
    const panelWidth = Math.min(600, regionWidth - 24);
    const above = Math.max(0, bounds.y - 24);
    const below = Math.max(0, height - bounds.y - bounds.height - 24);
    // Keep at least one readable body/action region when enlarged text leaves
    // too little space beside the cue. Compact inspection retains its context.
    const readableHeight = headerHeight + footerHeight + 128;
    const anchored = desktop && Math.max(above, below) >= readableHeight;
    const preferredHeight = 350 * theme.textScale;
    const placeAbove = above >= Math.min(preferredHeight, height * 0.72) || above >= below;
    const tall = drawer && (raised || expanded || !!popover);
    // The tallest drawer still leaves the inspected word, with the spacing the lift keeps around it, in view.
    const drawerLimit = height - insets.top - Math.max(44,
        Math.min(height * 0.25, bounds.height + theme.spacing.small + theme.spacing.compact));
    const maxHeight = anchored
        ? Math.min(preferredHeight, placeAbove ? above : below)
        : drawer ? tall ? drawerLimit : Math.min(drawerLimit, Math.max(height * 0.46, Math.min(readableHeight + insets.bottom, height * 0.7)))
        : Math.min(height - 40, Math.max(height * 0.75, readableHeight));
    // Raise the screens just far enough that the inspected word sits above the drawer, never past the top edge.
    const wanted = drawer && panelHeight ? Math.round(Math.max(0, Math.min(
        bounds.y + bounds.height + theme.spacing.compact - (height - panelHeight),
        bounds.y - insets.top - theme.spacing.small))) : 0;
    useLayoutEffect(() => { setLift(wanted); }, [wanted, setLift]);
    useLayoutEffect(() => () => setLift(0), [setLift]);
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
                            <View ref={contentRef} testID="inspector-panel"
                                onLayout={drawer ? event => setPanelHeight(event.nativeEvent.layout.height) : undefined} style={[
                                styles.panel,
                                {
                                    backgroundColor: Platform.OS === 'web' ? 'transparent' : anchored ? theme.media.panel : theme.media.chrome,
                                    borderColor: theme.media.border,
                                    borderRadius: theme.radius + 4,
                                    width: panelWidth,
                                    maxHeight,
                                    // The tall detent is a height, not a limit: short content still fills the drawer.
                                    height: drawer && (raised || expanded) ? maxHeight : undefined,
                                    minHeight: popover ? Math.min(maxHeight,
                                        headerHeight + footerHeight + (desktop ? 240 : 340) * theme.textScale) : undefined,
                                },
                                anchored ? {
                                    position: 'absolute',
                                    left: Math.max(regionX + 12, Math.min(regionX + regionWidth - panelWidth - 12, bounds.x + bounds.width / 2 - panelWidth / 2)),
                                    ...(placeAbove
                                        ? { bottom: height - bounds.y + 12 }
                                        : { top: bounds.y + bounds.height + 12 }),
                                } : { alignSelf: 'center', marginHorizontal: 'auto', marginBottom: 20 },
                                drawer ? [styles.drawer, { paddingBottom: insets.bottom,
                                    paddingHorizontal: Math.max(0, (width - 640) / 2),
                                    borderTopLeftRadius: theme.radius + 12, borderTopRightRadius: theme.radius + 12 }] : null,
                            ]}>
                                {/* The raised screens leave the window's base behind the drawer: it is backed, not see-through. */}
                                {drawer ? <View pointerEvents="none" style={[styles.material, { backgroundColor: theme.media.background }]} /> : null}
                                {Platform.OS === 'web' ? <View pointerEvents="none"
                                    style={[styles.material, { backgroundColor: anchored ? material : drawer ? theme.media.panel : theme.media.chrome }]} /> : null}
                                {drawer ? <Pressable accessibilityRole="button" accessibilityLabel={tall ? 'Collapse Inspector' : 'Expand Inspector'}
                                    accessibilityState={{ expanded: tall }} disabled={expanded || !!popover}
                                    onPress={() => setRaised(value => !value)} style={styles.grabber}>
                                    <View style={styles.grabberBar} />
                                </Pressable> : null}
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
                                <ScrollView testID="inspector-body" onFocus={revealScrollFocus} style={[styles.scroll, tall && styles.tallScroll]} keyboardShouldPersistTaps="handled" contentContainerStyle={styles.body}>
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
    }, drawer: {
        width: '100%', alignSelf: 'stretch', marginHorizontal: 0, marginBottom: 0,
        borderBottomLeftRadius: 0, borderBottomRightRadius: 0,
        borderLeftWidth: 0, borderRightWidth: 0, borderBottomWidth: 0,
        _web: { boxShadow: '0 -12px 32px -12px #00000059' }
    }, grabber: {
        // A full touch target whose lower part lies over the header's own top inset.
        alignSelf: 'center', width: 96, height: 44, marginBottom: -24, paddingTop: theme.spacing.small,
        alignItems: 'center', zIndex: 1, _web: { outlineOffset: -4 }
    }, grabberBar: {
        width: 36, height: 4, borderRadius: 2, backgroundColor: theme.media.metadata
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
    }, tallScroll: {
        // Keeps the footer at the bottom of a drawer taller than its content.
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
