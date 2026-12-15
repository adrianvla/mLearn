import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type PropsWithChildren } from 'react';
import { Platform, Pressable, ScrollView, View, useWindowDimensions } from 'react-native';
import { SafeAreaInsetsContext, useSafeAreaInsets, type EdgeInsets } from 'react-native-safe-area-context';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { Icon, type IconName } from './Icon';
import { Menu } from './Menu';
import { Text } from './Text';
import { dialogSidebarWidth } from './Dialog';
import { useFormFactor } from './formFactor';

export interface Destination {
  readonly id: string;
  readonly label: string;
  readonly icon: IconName;
  readonly selected: boolean;
  readonly onPress: () => void;
}
type Tone = 'content' | 'media';
interface Region { readonly x: number; readonly y: number; readonly width: number; readonly height: number }
/** A screen's own pane, or 'trailing' when the screen keeps the whole trailing edge clear itself. */
type Reservation = Region | 'trailing';

interface ContextPane {
  /** How context (the Inspector, a screen's side panel) is presented: beside the source, over its trailing edge, or as on desktop. */
  readonly presentation: 'docked' | 'slideOver' | null;
  readonly width: number;
  /** The focused screen's own pane in window coordinates; a docked Inspector takes exactly this region. */
  readonly region: Region | null;
  /** The window's own insets, for a panel that reaches the window edges the frame draws under. */
  readonly windowInsets: EdgeInsets;
  readonly reserve: (owner: object, value: Reservation | null) => void;
  readonly occupy: () => () => void;
}
const desktopPane: ContextPane = { presentation: null, width: 0, region: null,
  windowInsets: { top: 0, right: 0, bottom: 0, left: 0 }, reserve: () => {}, occupy: () => () => {} };
const PaneContext = createContext<ContextPane>(desktopPane);
export function useContextPane() { return useContext(PaneContext); }

const railWidth = 76;
const same = (a: Reservation | undefined, b: Reservation) => a === b || typeof a === 'object' && typeof b === 'object'
  && a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;

/** Touch frame around every screen: a compact rail beside the source on tablets, a segmented switcher above it on
 * phones, and one trailing context pane. With a pointer it adds nothing and screens keep their desktop layout.
 */
export function Workspace({ primary, secondary, utility, tone = 'content', children }: PropsWithChildren<{
  readonly primary: readonly Destination[];
  readonly secondary: readonly Destination[];
  readonly utility: readonly Destination[];
  readonly tone?: Tone;
}>) {
  const formFactor = useFormFactor();
  const insets = useSafeAreaInsets();
  const { width } = useWindowDimensions();
  const [reservations, setReservations] = useState<ReadonlyMap<object, Reservation>>(new Map());
  const [occupants, setOccupants] = useState(0);
  const reserve = useCallback((owner: object, value: Reservation | null) => setReservations(previous => {
    const current = previous.get(owner);
    if (value === null ? current === undefined : same(current, value)) return previous;
    const next = new Map(previous);
    if (value === null) next.delete(owner); else next.set(owner, value);
    return next;
  }), []);
  const occupy = useCallback(() => {
    setOccupants(count => count + 1);
    return () => setOccupants(count => count - 1);
  }, []);
  const presentation = formFactor === 'tablet' ? 'docked' : formFactor === 'phone' ? 'slideOver' : null;
  // A phone pane leaves a strip of the source in view so it reads as lying over the source, not replacing it.
  const paneWidth = presentation === 'docked' ? dialogSidebarWidth : Math.min(360, width - 56);
  const latest = [...reservations.values()].pop();
  const region = latest && latest !== 'trailing' ? latest : null;
  const pane = useMemo<ContextPane>(() => presentation
    ? { presentation, width: paneWidth, region, windowInsets: insets, reserve, occupy } : desktopPane,
  [presentation, paneWidth, region, insets, reserve, occupy]);
  // The frame draws under the edges it covers, so screens inside start from zero there.
  const inner = useMemo(() => ({ ...insets, top: formFactor === 'phone' ? 0 : insets.top, left: formFactor === 'tablet' ? 0 : insets.left }),
    [insets, formFactor]);
  // A docked Inspector needs room of its own only when the screen has not already set a pane aside.
  const makeRoom = presentation === 'docked' && occupants > 0 && reservations.size === 0;
  const more = [...secondary, ...utility];
  return <PaneContext.Provider value={pane}>
    <View style={styles.frame(formFactor === 'tablet')}>
      {formFactor === 'tablet' ? <View testID="workspace-rail" role="navigation" aria-label="Destinations"
        style={styles.rail(tone, insets.top, insets.bottom, insets.left)}>
        <ScrollView style={styles.railScroll} contentContainerStyle={styles.railItems} showsVerticalScrollIndicator={false}>
          {primary.map(item => <RailItem key={item.id} item={item} tone={tone} />)}
          <View style={styles.divider(tone)} />
          {secondary.map(item => <RailItem key={item.id} item={item} tone={tone} />)}
        </ScrollView>
        <View style={styles.railItems}>{utility.map(item => <RailItem key={item.id} item={item} tone={tone} />)}</View>
      </View> : null}
      {formFactor === 'phone' ? <View testID="workspace-switcher" role="navigation" aria-label="Destinations"
        style={styles.bar(tone, insets.top, insets.left, insets.right)}>
        <View style={styles.segments(tone)}>
          {primary.map(item => <Segment key={item.id} item={item} tone={tone} />)}
        </View>
        {/* When the open screen is one of these, the control that holds it carries the selection. */}
        <View style={[styles.more, more.some(item => item.selected) && styles.selected(tone)]}>
          <Menu label="More destinations" icon="more" variant={tone === 'media' ? 'media' : 'quiet'}
            actions={more.map(item => ({ id: item.id, label: item.label, current: item.selected, onPress: item.onPress }))} />
        </View>
      </View> : null}
      <View style={[styles.content, makeRoom && { paddingRight: paneWidth }]}>
        <SafeAreaInsetsContext.Provider value={inner}>{children}</SafeAreaInsetsContext.Provider>
      </View>
    </View>
  </PaneContext.Provider>;
}

function useForeground(tone: Tone, selected: boolean) {
  const { theme } = useUnistyles();
  return tone === 'media' ? selected ? theme.media.text : theme.media.muted : selected ? theme.colors.text : theme.colors.muted;
}
// A destination is the current page, not a pressed toggle: web says so with aria-current, native with selected.
const current = (selected: boolean) => Platform.OS === 'web' ? { 'aria-current': selected ? 'page' as const : undefined }
  : { accessibilityState: { selected } };

function RailItem({ item, tone }: { readonly item: Destination; readonly tone: Tone }) {
  const color = useForeground(tone, item.selected);
  return <Pressable accessibilityRole="button" accessibilityLabel={item.label} {...current(item.selected)} onPress={item.onPress}
    style={({ pressed }) => [styles.railItem, item.selected && styles.selected(tone), pressed && styles.pressed]}>
    <Icon name={item.icon} size={22} color={color} />
    <Text variant="detail" tone={tone} muted={!item.selected} numberOfLines={1}>{item.label}</Text>
  </Pressable>;
}

function Segment({ item, tone }: { readonly item: Destination; readonly tone: Tone }) {
  const color = useForeground(tone, item.selected);
  return <Pressable accessibilityRole="button" accessibilityLabel={item.label} {...current(item.selected)} onPress={item.onPress}
    style={({ pressed }) => [styles.segment(item.selected), item.selected && styles.selected(tone), pressed && styles.pressed]}>
    <Icon name={item.icon} size={20} color={color} />
    {item.selected ? <Text variant="compactAction" tone={tone} numberOfLines={1}>{item.label}</Text> : null}
  </Pressable>;
}

/** A screen's own context beside its source (vocabulary, a transcript, a list): a column at the trailing edge on
 * tablets, a panel over that edge on phones. The Inspector docks into this same region, so the source never moves.
 */
export function ContextPaneSlot({ open = true, testID, children }: PropsWithChildren<{ readonly open?: boolean; readonly testID?: string }>) {
  const { presentation, width, reserve } = useContextPane();
  const window = useWindowDimensions();
  const owner = useRef({}).current;
  const node = useRef<View>(null);
  const active = presentation === 'docked' && open;
  const measure = useCallback(() => {
    node.current?.measureInWindow((x, y, measuredWidth, height) =>
      reserve(owner, measuredWidth > 0 && height > 0 ? { x, y, width: measuredWidth, height } : null));
  }, [reserve, owner]);
  useEffect(() => { if (active) measure(); else reserve(owner, null); }, [active, measure, reserve, owner, window.width, window.height]);
  useEffect(() => () => reserve(owner, null), [reserve, owner]);
  return <View ref={node} testID={testID} onLayout={active ? measure : undefined}
    style={[presentation === 'docked' ? styles.dockedSlot(width) : styles.overSlot(width), !open && styles.hidden]}>{children}</View>;
}

/** For a screen that lays out its whole trailing edge itself (a full-height list or sidebar). */
export function useContextPaneReservation(reserved: boolean) {
  const { presentation, reserve } = useContextPane();
  const owner = useRef({}).current;
  useEffect(() => { reserve(owner, reserved && presentation === 'docked' ? 'trailing' : null); }, [reserved, presentation, reserve, owner]);
  useEffect(() => () => reserve(owner, null), [reserve, owner]);
}

const styles = StyleSheet.create(theme => {
  const surface = (tone: Tone) => tone === 'media' ? theme.media.background : theme.shell.navigation;
  const edge = (tone: Tone) => tone === 'media' ? theme.media.border : theme.colors.border;
  return {
    frame: (row: boolean) => ({ flex: 1, minWidth: 0, minHeight: 0, flexDirection: row ? 'row' : 'column' }),
    content: { flex: 1, minWidth: 0, minHeight: 0 },
    rail: (tone: Tone, top: number, bottom: number, left: number) => ({
      width: railWidth + left, paddingLeft: left, paddingTop: top + theme.spacing.small, paddingBottom: bottom + theme.spacing.small,
      alignItems: 'center', backgroundColor: surface(tone), borderRightWidth: 1, borderColor: edge(tone),
      _web: { userSelect: 'none' },
    }),
    railScroll: { flexGrow: 1, flexShrink: 1, minHeight: 0 },
    railItems: { alignItems: 'center', gap: theme.spacing.tiny },
    railItem: { width: railWidth - theme.spacing.compact, minHeight: 56, paddingVertical: theme.spacing.small,
      alignItems: 'center', justifyContent: 'center', gap: theme.spacing.tiny / 2, borderRadius: theme.radius },
    divider: (tone: Tone) => ({ width: 28, height: 1, marginVertical: theme.spacing.small, backgroundColor: edge(tone) }),
    bar: (tone: Tone, top: number, left: number, right: number) => ({
      flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small,
      paddingTop: top + theme.spacing.tiny, paddingBottom: theme.spacing.tiny,
      paddingLeft: left + theme.spacing.small, paddingRight: right + theme.spacing.small,
      backgroundColor: surface(tone), borderBottomWidth: 1, borderColor: edge(tone), _web: { userSelect: 'none' },
    }),
    segments: (tone: Tone) => ({ flex: 1, minWidth: 0, flexDirection: 'row', padding: theme.spacing.tiny / 2, gap: theme.spacing.tiny / 2,
      borderRadius: theme.radius, backgroundColor: tone === 'media' ? theme.media.badge : theme.surfaces.secondary }),
    // The current destination names itself; the others stay icons so five fit a phone's width.
    segment: (selected: boolean) => ({ flexGrow: selected ? 0 : 1, flexShrink: selected ? 0 : 1, flexBasis: selected ? 'auto' : 0,
      minWidth: 44, minHeight: 44, paddingHorizontal: selected ? theme.spacing.compact : 0,
      flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: theme.spacing.small, borderRadius: theme.radius - 2 }),
    more: { borderRadius: theme.radius },
    selected: (tone: Tone) => ({ backgroundColor: tone === 'media' ? theme.media.actionHover : theme.controls.selected }),
    pressed: { transform: [{ scale: 0.97 }] },
    dockedSlot: (width: number) => ({ width, flexGrow: 0, flexShrink: 0, minHeight: 0, borderLeftWidth: 1, borderColor: theme.colors.border,
      backgroundColor: theme.colors.background }),
    overSlot: (width: number) => ({ position: 'absolute', top: 0, right: 0, bottom: 0, width, zIndex: 1,
      borderLeftWidth: 1, borderColor: theme.colors.border, backgroundColor: theme.colors.background,
      _web: { boxShadow: '-12px 0 32px -12px #00000040' } }),
    hidden: { display: 'none' },
  };
});
