import { useCallback, useContext, useEffect, useLayoutEffect, useRef, useState, type PropsWithChildren, type ReactElement, type ReactNode } from 'react';
import { Keyboard, Platform, View, ScrollView, useWindowDimensions, type Text as NativeText } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import * as Primitive from '@rn-primitives/dialog';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { text, type Said } from '@mlearn/texts';
import { Text } from './primitives/Text';
import { Button } from './Button';
import { DialogPortalContext } from './Dialog';
import { revealScrollFocus } from './scrollFocus';
import { BackdropLayer } from './primitives/BackdropLayer';
import { OnSurface } from './primitives/Ground';
import { divider, fadeInto, surface } from './primitives/Surface';
import { SheetGrabber } from './primitives/SheetGrabber';
import { HintLayer, type Kept } from './primitives/Tooltip';
import { useFormFactor } from './primitives/FormFactor';
import { WritingScope } from './primitives/Writing';
import { useSourceLift } from './Provider';
import type { TextAnchor, TextBounds } from './InlineWord.types';
import { floatingFrame, narrowFrame } from './floatingFrame';

/** Closes the panel on screen: a second one takes its place, they never stack. */
let closeShown: (() => void) | null = null;

const names = { inspector: text('inspector.name'), explanation: text('explanation.name') };
const lineOf = ({ line, x, y, width, height }: TextBounds) => {
    if (!line) return { x, y, width, height };
    const left = Math.min(x, line.x), top = Math.min(y, line.y);
    return { x: left, y: top, width: Math.max(x + width, line.x + line.width) - left,
        height: Math.max(y + height, line.y + line.height) - top };
};

export function ContextPanel({ title, anchor, onClose, children, headerAction, footer, popover, popoverAnchor, onPopoverClose, sourceContext, alwaysShowContext = false, opaque = false, expanded = false, fromTop = false, name = 'inspector', floating = false, handsOver }: PropsWithChildren<{
    title: Said;
    /** What the panel is called in its controls and test ids. */
    name?: keyof typeof names;
    /** Beside the source, which stays usable: a pointer window gets a fixed frame at its upper left, any other the sheet,
     * or a frame next to its line where the anchor names an area to keep free. Its size never follows its content. */
    floating?: boolean;
    /** Whether another panel takes this one's place as it closes; otherwise focus returns to the word. */
    handsOver?: () => boolean;
    anchor: TextAnchor;
    onClose: () => void;
    /** Null: there is nothing to do in the header, and nothing stands there. */
    headerAction?: ReactElement | null;
    footer?: ReactNode;
    popover?: ReactNode;
    /** The control that opened the popover: beside a word the popover stands over it, inside the panel. */
    popoverAnchor?: View | null;
    onPopoverClose?: () => void;
    sourceContext?: string;
    alwaysShowContext?: boolean;
    opaque?: boolean;
    /** Touch drawer: the content asks for the tall detent, as the learner can with the grabber. */
    expanded?: boolean;
    /** Scrolls the body back to its start when it turns on: the header opened something there. */
    fromTop?: boolean;
}>) {
    const window = useWindowDimensions();
    const [viewport, setViewport] = useState<{ width: number; height: number } | null>(null);
    const { width, height } = viewport ?? window;
    const id = name;
    const latestClose = useRef(onClose);
    latestClose.current = onClose;
    useEffect(() => {
        const close = () => latestClose.current();
        closeShown?.();
        closeShown = close;
        return () => { if (closeShown === close) closeShown = null; };
    }, []);
    const { theme } = useUnistyles();
    // Bright content needs a denser backing, including message sources; it stays translucent.
    const solid = opaque || theme.shell.light;
    const insets = useSafeAreaInsets();
    // A touch device gets one bottom drawer at any width; a pointer window keeps the anchored panel.
    // A sheet would lie over the area that stays free, so there the panel stands next to its line instead.
    const besideArea = floating && !!anchor.keepFree;
    const drawer = useFormFactor() !== 'desktop' && !besideArea;
    const { lift, setLift } = useSourceLift();
    const [raised, setRaised] = useState(false);
    const [panelHeight, setPanelHeight] = useState(0);
    // Where the word sits with the screens at rest.
    const [bounds, setBounds] = useState<TextBounds>(anchor);
    // A floating panel is placed once for its word and window, and keeps that place while the source scrolls.
    const [line, setLine] = useState(() => lineOf(anchor));
    useLayoutEffect(() => {
        if (!floating) return;
        let live = true;
        anchor.measure(measured => { if (live) setLine(lineOf(measured)); });
        return () => { live = false; };
    }, [floating, anchor, width, height]);
    // What stays free beside the line is followed while the panel is open: a field grows with what is written in it.
    // That pushes the source up, a moment later, so the line is read again with every such move. When the learner
    // scrolls instead, the panel keeps its place, also if a control appears beside the field.
    const [keep, setKeep] = useState<{ x: number; y: number; width: number; height: number } | null>(null);
    // Whether the learner writes in that area.
    const [writes, setWrites] = useState(false);
    // Whether the keyboard is open for a field of the panel instead.
    const asks = useRef(false);
    // Where the source's own header ends.
    const [headerEnd, setHeaderEnd] = useState(0);
    const placedFor = useRef<number | null>(null);
    useLayoutEffect(() => {
        const area = floating ? anchor.keepFree?.() : null;
        if (!area) { setKeep(null); return; }
        // A window that got lower, as with a keyboard, pushes the source up as well.
        let live = true, size = '', typed = false, pushed = placedFor.current !== null && placedFor.current !== height;
        placedFor.current = height;
        const followLine = () => { if (pushed) anchor.measure(measured => { if (live) setLine(lineOf(measured)); }); };
        const measure = () => {
            anchor.sourceHeader?.()?.measureInWindow((_x, y, _width, height) => { if (live) setHeaderEnd(y + height); });
            area.measureInWindow((x, y, width, height) => {
                if (!live) return;
                setKeep({ x, y, width, height });
                const next = `${width} ${height}`;
                pushed ||= typed && size !== next;
                size = next;
                followLine();
            });
        };
        measure();
        if (typeof HTMLElement === 'undefined' || !(area instanceof HTMLElement)) {
            const keyboard = (isShown: boolean) => () => { setWrites(isShown && !asks.current); pushed = true; measure(); };
            const listening = [Keyboard.addListener('keyboardDidShow', keyboard(true)), Keyboard.addListener('keyboardDidHide', keyboard(false))];
            return () => { live = false; for (const one of listening) one.remove(); };
        }
        const observer = new ResizeObserver(measure);
        observer.observe(area);
        const page = area.ownerDocument, own = ['wheel', 'touchmove', 'pointerdown'];
        let intoPanel = false;
        const isIn = (owner: HTMLElement | null, target: EventTarget | null) => target instanceof Node && !!owner?.contains(target);
        const rest = (event: Event) => {
            if (event.type === 'pointerdown') intoPanel = isIn(portalNode.current, event.target);
            if (!isIn(area, event.target)) typed = pushed = false;
        };
        setWrites(area.contains(page.activeElement));
        const enter = () => { intoPanel = false; setWrites(true); };
        // A press on the folded panel must reach it before it unfolds.
        const leave = (event: FocusEvent) => {
            if (!intoPanel && !isIn(area, event.relatedTarget) && !isIn(portalNode.current, event.relatedTarget)) setWrites(false);
        };
        area.addEventListener('focusin', enter);
        area.addEventListener('focusout', leave);
        const write = () => { typed = true; };
        area.addEventListener('input', write);
        page.addEventListener('scroll', followLine, true);
        for (const move of own) page.addEventListener(move, rest, { capture: true, passive: true });
        return () => {
            live = false;
            observer.disconnect();
            area.removeEventListener('input', write);
            area.removeEventListener('focusin', enter);
            area.removeEventListener('focusout', leave);
            page.removeEventListener('scroll', followLine, true);
            for (const move of own) page.removeEventListener(move, rest, { capture: true });
        };
    }, [floating, anchor, width, height]);
    const body = useRef<ScrollView>(null);
    useLayoutEffect(() => { if (fromTop) body.current?.scrollTo({ y: 0, animated: false }); }, [fromTop]);
    const [headerHeight, setHeaderHeight] = useState(0);
    const [footerHeight, setFooterHeight] = useState(0);
    // Body content past the visible edge: a fade above the footer says there is more to scroll to.
    const [bodyExtent, setBodyExtent] = useState({ viewport: 0, content: 0, offset: 0 });
    const moreBelow = bodyExtent.content - bodyExtent.viewport - bodyExtent.offset > 4;
    // The panel is drawn outside its screen, but is about the same language.
    const writing = useContext(WritingScope);
    const [portal, setPortal] = useState<HTMLElement | null>(null);
    // Opening moves focus to the word title, not to Close, so Close is not drawn as the primary control.
    const titleTarget = useRef<NativeText>(null);
    // The slot re-attaches this ref on every commit; setting state only on a change keeps a native panel from re-rendering itself forever.
    const portalNode = useRef<HTMLElement | null>(null);
    const panel = useRef<View>(null);
    const header = useRef<View>(null);
    const sourceLine = useRef<NativeText>(null);
    const [kept] = useState<readonly Kept[]>([{ target: sourceLine, free: 'always' }, { target: header, free: 'header' }]);
    const contentRef = useCallback((node: View | null) => {
        panel.current = node;
        const next = Platform.OS === 'web' && typeof HTMLElement !== 'undefined' && node instanceof HTMLElement ? node : null;
        if (portalNode.current === next) return;
        portalNode.current = next;
        setPortal(next);
    }, []);
    // The raise is a transform on the screens. A measurement taken while it is applied can lag the committed tree,
    // which would feed the raise back into its own input, so a new layout lowers the screens and is read at rest.
    useLayoutEffect(() => { setLift(0); }, [anchor, width, height, theme.textScale, theme.spacing.medium, setLift]);
    // Subscribing marks the word as the one that is looked up, so it lasts as long as the panel shows that word,
    // also while the screens are raised and nothing is measured.
    const moved = useRef<(() => void) | null>(null);
    useLayoutEffect(() => anchor.subscribe?.(() => moved.current?.()), [anchor]);
    useLayoutEffect(() => {
        if (lift !== 0) return;
        let active = true;
        let revision = 0;
        const measure = () => {
            const current = ++revision;
            anchor.measure(measured => {
                if (active && current === revision)
                    setBounds(previous => previous.x === measured.x && previous.y === measured.y &&
                        previous.width === measured.width && previous.height === measured.height ? previous : measured);
            });
        };
        moved.current = measure;
        measure();
        return () => { active = false; moved.current = null; };
    }, [anchor, width, height, theme.textScale, theme.spacing.medium, lift]);
    const desktop = !drawer && Platform.OS === 'web' && width >= 720;
    // A region applies only to the anchored desktop panel; compact layouts use the full width.
    const region = desktop ? anchor.region : undefined;
    const regionX = region?.x ?? 0;
    const regionWidth = Math.min(region?.width ?? width, width - regionX);
    const narrow = besideArea && !desktop
        ? narrowFrame({ window: { width, height }, top: insets.top, headerEnd, line, keep, writing: writes, textScale: theme.textScale }) : null;
    const isFolded = narrow?.isFolded ?? false;
    const frame = floating && desktop ? floatingFrame({ window: { width, height }, right: regionX + regionWidth, line, keep, textScale: theme.textScale }) : narrow;
    const broughtBack = useRef(false);
    const bringBack = () => { broughtBack.current = true; setWrites(false); Keyboard.dismiss(); };
    useLayoutEffect(() => {
        if (isFolded || !broughtBack.current) return;
        broughtBack.current = false;
        titleTarget.current?.focus();
    }, [isFolded]);
    const panelWidth = frame ? frame.width : Math.min(600, regionWidth - 24);
    const above = Math.max(0, bounds.y - 24);
    const below = Math.max(0, height - bounds.y - bounds.height - 24);
    // Keep at least one readable body/action region when enlarged text leaves
    // too little space beside the cue. Compact inspection retains its context.
    const readableHeight = headerHeight + footerHeight + 128;
    // An anchored panel never covers its cue: with less than a readable body it still stays beside the cue
    // down to a few lines of body, which then scroll, however tall the footer is.
    const scrollableHeight = headerHeight + footerHeight + 64;
    const anchored = desktop && Math.max(above, below) >= scrollableHeight;
    const preferredHeight = 350 * theme.textScale;
    const placeAbove = above >= Math.min(preferredHeight, height * 0.72) || above >= below;
    // A tray never covers the inspected cue: below it when it fits, above it when only that side fits, over it only when neither does.
    const trayGap = 32;
    const belowRoom = height - bounds.y - bounds.height - trayGap;
    const aboveRoom = bounds.y - trayGap;
    const trayBelow = !anchored && !drawer && belowRoom >= scrollableHeight;
    const trayAbove = !anchored && !drawer && !trayBelow && aboveRoom >= scrollableHeight;
    const trayHeight = Math.min(height - 40, Math.max(height * 0.75, readableHeight));
    const tall = drawer && (raised || expanded || !!popover);
    // The tallest drawer still leaves the inspected word, with the spacing the lift keeps around it, in view.
    const drawerLimit = height - insets.top - Math.max(44,
        Math.min(height * 0.25, bounds.height + theme.spacing.small + theme.spacing.compact));
    const maxHeight = frame ? frame.height : anchored
        ? Math.min(preferredHeight, placeAbove ? above : below)
        : drawer ? tall ? drawerLimit : Math.min(drawerLimit, Math.max(height * 0.46, Math.min(readableHeight + insets.bottom, height * 0.7)))
        : trayBelow ? Math.min(trayHeight, belowRoom) : trayAbove ? Math.min(trayHeight, aboveRoom) : trayHeight;
    // Raise the screens just far enough that the inspected word sits above the drawer, never past the top edge.
    const wanted = drawer && panelHeight ? Math.round(Math.max(0, Math.min(
        bounds.y + bounds.height + theme.spacing.compact - (height - panelHeight),
        bounds.y - insets.top - theme.spacing.small))) : 0;
    useLayoutEffect(() => { setLift(wanted); }, [wanted, lift, setLift]);
    // A drawer gives its popover the full width; a panel beside the word centres it over the control that opened it.
    const popoverWidth = Math.min(360, panelWidth - 2 * theme.spacing.medium);
    const [popoverLeft, setPopoverLeft] = useState<number | null>(null);
    const [popoverHeight, setPopoverHeight] = useState(0);
    const popoverShown = !!popover;
    useLayoutEffect(() => {
        const frame = panel.current;
        if (!popoverShown || drawer || !popoverAnchor || !frame) { setPopoverLeft(null); return; }
        let live = true;
        frame.measureInWindow(frameX => popoverAnchor.measureInWindow((x, _y, controlWidth) => {
            if (live) setPopoverLeft(Math.max(theme.spacing.medium, Math.min(panelWidth - popoverWidth - theme.spacing.medium,
                x + controlWidth / 2 - frameX - popoverWidth / 2)));
        }));
        return () => { live = false; };
    }, [popoverShown, drawer, popoverAnchor, panelWidth, popoverWidth, theme.spacing.medium]);
    useLayoutEffect(() => () => setLift(0), [setLift]);
    const stage = <View pointerEvents={floating ? 'box-none' : 'auto'} style={styles.overlay} onLayout={event => {
                        const { width, height } = event.nativeEvent.layout;
                        setViewport(current => current?.width === width && current.height === height ? current : { width, height });
                    }}>
                        <WritingScope.Provider value={writing}><OnSurface role="overlay"><HintLayer within={panel} footer={footer ? footerHeight : 0} kept={kept}><Primitive.Content asChild {...(floating ? { 'aria-describedby': undefined,
                            // The source beside the panel stays in use; only its own controls and Escape close it.
                            onInteractOutside: (event: { preventDefault: () => void }) => event.preventDefault() } : {})} onOpenAutoFocus={event => {
                            event.preventDefault(); titleTarget.current?.focus();
                        }} onEscapeKeyDown={event => {
                            if (popover && onPopoverClose) {
                                event.preventDefault();
                                onPopoverClose();
                            }
                        }} onCloseAutoFocus={event => {
                            event.preventDefault();
                            if (!handsOver?.()) anchor.restoreFocus();
                        }}>
                            <View ref={contentRef} testID={`${id}-panel`}
                                onLayout={drawer ? event => setPanelHeight(event.nativeEvent.layout.height) : undefined} style={[
                                styles.panel,
                                {
                                    width: panelWidth,
                                    maxHeight,
                                    // The tall detent is a height, not a limit: short content still fills the drawer.
                                    height: floating || drawer && (raised || expanded) ? maxHeight : undefined,
                                    // The popover lies over the entry; the panel grows only for one that would not fit there.
                                    minHeight: popover ? Math.min(maxHeight, headerHeight + footerHeight + popoverHeight) : undefined,
                                },
                                frame ? { position: 'absolute', left: frame.left, top: frame.top } : anchored ? {
                                    position: 'absolute',
                                    left: Math.max(regionX + 12, Math.min(regionX + regionWidth - panelWidth - 12, bounds.x + bounds.width / 2 - panelWidth / 2)),
                                    ...(placeAbove
                                        ? { bottom: height - bounds.y + 12 }
                                        : { top: bounds.y + bounds.height + 12 }),
                                } : trayAbove ? {
                                    position: 'absolute', left: (width - panelWidth) / 2, bottom: height - bounds.y + 12,
                                } : { alignSelf: 'center', marginHorizontal: 'auto', marginBottom: 20 },
                                drawer ? [styles.drawer, { paddingBottom: insets.bottom, paddingHorizontal: Math.max(0, (width - 640) / 2) }] : null,
                            ]}>
                                <BackdropLayer style={styles.backdrop(anchored || frame ? 'dense' : 'opaque', drawer)} />
                                {drawer ? <SheetGrabber name={names[name]} expanded={tall} disabled={expanded || !!popover} onPress={() => setRaised(value => !value)} /> : null}
                                <View ref={header} style={[styles.header, floating && styles.floatingHeader]} onLayout={event => setHeaderHeight(event.nativeEvent.layout.height)}>
                                        <View style={styles.heading}>
                                            {isFolded ? <Primitive.Title asChild><View>
                                                <Button label={title} variant="disclosure" size="compact" singleLine accessibilityState={{ expanded: false }} onPress={bringBack} />
                                            </View></Primitive.Title> : <Primitive.Title asChild>
                                                <Text ref={titleTarget} tabIndex={-1} selectable numberOfLines={floating ? 1 : 2} variant={floating ? 'listTitle' : 'inspectionTitle'}>{title}</Text>
                                            </Primitive.Title>}
                                        </View>
                                        <View style={[styles.headerActions, floating && styles.floatingActions]}>
                                            {/* Native Description renders Text even with asChild, swallowing the button on iOS. */}
                                            {isFolded || headerAction === null ? null : (floating || Platform.OS !== 'web') && headerAction ? headerAction :
                                                <Primitive.Description asChild>
                                                    {headerAction ?? <Text muted variant="caption">{text('inspector.open')}</Text>}
                                                </Primitive.Description>}
                                            {/* Desktop dismisses by Escape or a click outside; touch sheets need a visible close. */}
                                            {!desktop || floating ? <Button label={text('panel.close', { panel: names[name] })} icon="close" iconOnly variant="quiet" size="compact" onPress={onClose} /> : null}
                                        </View>
                                </View>
                                <ScrollView ref={body} testID={`${id}-body`} onFocus={event => { asks.current = true; revealScrollFocus(event); }} onBlur={() => { asks.current = false; }}
                                    style={[styles.scroll, (tall || floating) && styles.tallScroll, isFolded && styles.folded]} keyboardShouldPersistTaps="handled" contentContainerStyle={[styles.body, floating && styles.floatingBody]}
                                    scrollEventThrottle={32}
                                    onLayout={event => { const viewport = event.nativeEvent.layout.height; setBodyExtent(extent => extent.viewport === viewport ? extent : { ...extent, viewport }); }}
                                    onContentSizeChange={(_, content) => setBodyExtent(extent => extent.content === content ? extent : { ...extent, content })}
                                    onScroll={event => {
                                        const { contentOffset, contentSize, layoutMeasurement } = event.nativeEvent;
                                        setBodyExtent({ viewport: layoutMeasurement.height, content: contentSize.height, offset: contentOffset.y });
                                    }}>
                                    {/* Beside the word, or under the raised screens, the source is in view and is not said again. */}
                                    {(!(anchored || trayBelow || trayAbove || drawer) || alwaysShowContext) && sourceContext && sourceContext !== title ? <Text ref={sourceLine} variant="caption" selectable writing>{sourceContext}</Text> : null}
                                    {children}
                                </ScrollView>
                                {moreBelow && !isFolded ? <BackdropLayer testID={`${id}-more-below`} style={[styles.moreBelow, { bottom: footer ? footerHeight : 0 }]} /> : null}
                                {footer ? <ScrollView testID={`${id}-footer`}
                                    onFocus={revealScrollFocus}
                                    onLayout={event => setFooterHeight(event.nativeEvent.layout.height)}
                                    style={[styles.footer, isFolded && styles.folded, { maxHeight: Math.max(64, Math.min(maxHeight / 2, maxHeight - headerHeight - 64)) }]}
                                    contentContainerStyle={[styles.footerContent, styles.footerWrap, floating && styles.floatingFooter]} keyboardShouldPersistTaps="handled">
                                    {footer}
                                </ScrollView> : null}
                                {/* The popover rises from the footer, so the title and gloss it qualifies stay in view above it. */}
                                {popover ? <ScrollView onFocus={revealScrollFocus} style={[styles.popover(solid), { bottom: footerHeight,
                                    maxHeight: Math.max(80, maxHeight - headerHeight - footerHeight) },
                                    popoverLeft === null ? null : { left: popoverLeft, right: 'auto', width: popoverWidth }]}
                                    onContentSizeChange={(_, content) => setPopoverHeight(content)}
                                    contentContainerStyle={styles.popoverContent} keyboardShouldPersistTaps="handled">
                                    {popover}
                                </ScrollView> : null}
                            </View>
                        </Primitive.Content></HintLayer></OnSurface></WritingScope.Provider>
                    </View>;
    return (
        <DialogPortalContext.Provider value={portal}>
            <Primitive.Root open modal={!floating} onOpenChange={open => { if (!open) onClose(); }}>
                <Primitive.Portal>
                    {/* Radix draws no overlay beside a panel that is not modal, and it clones its direct portal child. */}
                    {floating ? <View pointerEvents="box-none">{stage}</View> : <Primitive.Overlay asChild>{stage}</Primitive.Overlay>}
                </Primitive.Portal>
            </Primitive.Root>
        </DialogPortalContext.Provider>
    );
}
const styles = StyleSheet.create(theme => ({
    overlay: {
        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0, justifyContent: 'flex-end', backgroundColor: 'transparent', _web: {
            position: 'fixed', zIndex: 1000
        }
    }, panel: {
        overflow: 'hidden', ...surface(theme, 'overlay', { layer: 'container' })
    }, drawer: {
        width: '100%', alignSelf: 'stretch', marginHorizontal: 0, marginBottom: 0,
        ...surface(theme, 'overlay', { layer: 'container', sheet: true })
    }, backdrop: (fill: 'dense' | 'opaque' | undefined, sheet: boolean) => ({
        // Keep blur off the content ancestor so an attached popover can blur
        // the dictionary text beneath it, not inherit a nested backdrop root.
        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
        ...surface(theme, 'overlay', { layer: 'backdrop', ...(fill ? { fill } : {}), ...(sheet ? { sheet: true as const } : {}) })
    }), header: {
        flexDirection: 'row', flexWrap: 'wrap', alignItems: 'flex-start', gap: theme.spacing.small, flexShrink: 0,
        paddingHorizontal: theme.spacing.medium, paddingTop: theme.spacing.medium, paddingBottom: theme.spacing.small
    }, floatingHeader: {
        flexWrap: 'nowrap', alignItems: 'center', paddingTop: theme.spacing.small, paddingBottom: theme.spacing.small, ...divider(theme, 'bottom', 'media')
    }, floatingActions: {
        marginTop: 0, gap: theme.spacing.tiny
    }, floatingBody: {
        paddingTop: theme.spacing.compact + theme.spacing.tiny, paddingHorizontal: theme.spacing.compact
    }, folded: {
        display: 'none'
    }, heading: {
        flexGrow: 1, flexShrink: 1, minWidth: 0, maxWidth: '100%'
    }, headerActions: {
        // Header actions sit in the panel's corner: their own control padding replaces the header inset.
        flexDirection: 'row', alignItems: 'center', flexShrink: 0, gap: theme.spacing.small, marginLeft: 'auto',
        marginTop: -theme.spacing.small, marginRight: -theme.spacing.small
    }, scroll: {
        // Reaches into the header's own padding, so the focus ring of the first control is not cut.
        flexShrink: 1, minHeight: 0, marginTop: -theme.spacing.tiny
    }, moreBelow: {
        position: 'absolute', left: 0, right: 0, height: theme.spacing.section, ...fadeInto(theme.media.panel)
    }, tallScroll: {
        // Keeps the footer at the bottom of a drawer taller than its content.
        flexGrow: 1
    }, body: {
        gap: theme.spacing.compact, paddingTop: theme.spacing.tiny, paddingHorizontal: theme.spacing.medium, paddingBottom: theme.spacing.medium
    }, footer: {
        flexGrow: 0, flexShrink: 0, ...surface(theme, 'overlayBar', { edges: ['top'] })
    }, footerContent: {
        padding: theme.spacing.small, flexDirection: 'row', flexWrap: 'nowrap', alignItems: 'center', gap: theme.spacing.small
    }, floatingFooter: {
        paddingVertical: 0
    }, footerWrap: {
        flexWrap: 'wrap'
    }, popover: (opaque: boolean) => ({
        position: 'absolute', left: theme.spacing.medium, right: theme.spacing.medium, maxWidth: 360,
        ...surface(theme, 'popover', opaque ? { fill: 'opaque' } : {})
    }), popoverContent: {
        padding: theme.spacing.small, gap: theme.spacing.small
    }
}));
