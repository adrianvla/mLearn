import { Children, useMemo, useRef, useState, type PropsWithChildren, type ReactNode } from 'react';
import { Platform, Pressable, ScrollView, View, useWindowDimensions, type GestureResponderEvent } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useTexts } from '@mlearn/texts/react';
import { isPhrase, type Phrase, type Said } from '@mlearn/texts';
import { Text, type Learned } from './primitives/Text';
import { useWindowBackdrop } from './Provider';
import { useInteractionState } from './primitives/InteractionState';
import { BackdropLayer } from './primitives/BackdropLayer';
import { divider, fadeFrom, fadeInto, surface } from './primitives/Surface';
import { useFormFactor } from './primitives/FormFactor';
import { OnSurface, useGround } from './primitives/Ground';
import { RowHeight } from './primitives/RowHeight';
import { PageScroll } from './primitives/broughtIntoView';
import { CapsulePresence, useCapsuleClearance } from './ControlCapsule';
import { PageHeader, type PageHeaderProps } from './PageHeader';

export type { PageHeaderProps };

/** Bounded application frame with independently scrolling compact controls and content. */
export function AppShell({ header, headerActions, navigation, capsule, contentInset = 'standard', children }: PropsWithChildren<{
  readonly header: PageHeaderProps;
  /** What acts on the content while it is there, such as on the selected items. The rows of the header give way to it. */
  readonly headerActions?: ReactNode;
  readonly navigation?: ReactNode;
  /** Touch layouts: the screen's floating control capsule. The content ends above it. */
  readonly capsule?: ReactNode;
  readonly contentInset?: 'standard' | 'none';
}>) {
  const insets = useSafeAreaInsets();
  const { width } = useWindowDimensions();
  const compact = width < 700;
  const windowBackdrop = useWindowBackdrop();
  // Keep the scroll viewport itself below desktop overlay traffic lights;
  // padding inside scrolling navigation would disappear as the user scrolls.
  // A touch screen has no window titlebar over the content: only its own safe area applies.
  const touch = useFormFactor() !== 'desktop';
  const clearance = useCapsuleClearance();
  // The content keeps clear of a capsule only while one is mounted: a screen may hand over an element that renders nothing.
  const [docked, setDocked] = useState(false);
  const top = Platform.OS === 'web' && compact && !touch ? Math.max(insets.top, 28) : insets.top;
  const scroll = useRef<ScrollView>(null), frame = useRef<View>(null), content = useRef<View>(null);
  const page = useMemo(() => ({ scroll, frame, content }), []);
  return <View testID="app-shell" style={styles.shell(top, insets.bottom, compact, windowBackdrop)}>
    <BackdropLayer style={styles.backdrop(windowBackdrop)} />
    {navigation ? <ScrollView
      style={styles.navigationViewport(compact)}
      contentContainerStyle={styles.navigation(compact)} keyboardShouldPersistTaps="handled">
      {navigation}
    </ScrollView> : null}
    <View style={styles.main(!!navigation, windowBackdrop)}>
      <View style={styles.headerViewport(compact)}>
        <ScrollView testID="app-shell-header" scrollEnabled={compact}
          style={styles.headerRows(compact)} contentContainerStyle={styles.shellHeader(!!navigation && !compact, touch, !!headerActions)}
          keyboardShouldPersistTaps="handled"><PageHeader {...header} /></ScrollView>
        {headerActions ? <ScrollView scrollEnabled={compact} style={styles.headerActions(compact)}
          contentContainerStyle={styles.shellHeaderActions(!!navigation && !compact, touch)} keyboardShouldPersistTaps="handled">{headerActions}</ScrollView> : null}
      </View>
      <View ref={frame} style={styles.shellScroll}>
        <ScrollView ref={scroll} testID="app-shell-content" style={styles.shellScroll} contentContainerStyle={[styles.shellBody(!!navigation && !compact, contentInset), docked ? { paddingBottom: clearance } : null]}
          keyboardShouldPersistTaps="handled">
          <PageScroll.Provider value={page}><View ref={content} style={styles.shellContent(contentInset)}>{children}</View></PageScroll.Provider>
        </ScrollView>
        {/* Content scrolling under the header fades out instead of meeting a hard edge. */}
        <BackdropLayer style={styles.headerFade(!!navigation, windowBackdrop)} />
      </View>
    </View>
    <CapsulePresence.Provider value={setDocked}>{capsule}</CapsulePresence.Provider>
  </View>;
}
/** On web a press that lands on a control inside the panel belongs to that control. */
function pressedInside(event: GestureResponderEvent) {
  const target: unknown = (event.nativeEvent as unknown as { target?: unknown }).target;
  const owner: unknown = event.currentTarget;
  if (Platform.OS !== 'web' || !(target instanceof Element) || !(owner instanceof Element)) return false;
  const control = target.closest('button, a, input, select, textarea, [role="button"], [role="combobox"], [role="link"]');
  return control !== null && control !== owner && owner.contains(control);
}

export function Panel({ children, inset = 'standard', look = 'glass', onPress, accessibilityLabel, testID }: PropsWithChildren<{
  readonly inset?: 'standard' | 'compact' | 'spacious';
  readonly look?: 'glass' | 'solid' | 'tile';
  /** The panel's own action; controls inside it keep theirs. */
  readonly onPress?: () => void;
  readonly accessibilityLabel?: Said;
  readonly testID?: string;
}>) {
  const read = useTexts();
  const interaction = useInteractionState();
  const content = <OnSurface role="tile">{children}</OnSurface>;
  if (!onPress) return <View testID={testID} style={styles.panel(inset, look)}>{content}</View>;
  return <Pressable testID={testID} accessibilityLabel={read(accessibilityLabel)}
    {...interaction.handlers}
    onPress={event => { if (!pressedInside(event)) onPress(); }}
    style={[styles.panel(inset, look), (interaction.state.hovered || interaction.state.pressed) && styles.panelHover,
      interaction.state.pressed && styles.panelPressed]}>{content}</Pressable>;
}
export function Stack({ children }: PropsWithChildren) { return <View style={styles.stack}>{children}</View>; }
export function Section({ title, children }: PropsWithChildren<{ readonly title: Said }>) {
  return <View style={styles.section}>
    <View style={styles.sectionHeading}><View style={styles.sectionMarker} /><Text variant="groupTitle" accessibilityRole="header">{title}</Text></View>
    <View>{children}</View>
  </View>;
}
export function Row({ children, wrap = true, tight = false }: PropsWithChildren<{ readonly wrap?: boolean; readonly tight?: boolean }>) {
  return <View style={styles.row(wrap, tight)}>{children}</View>;
}
/** Keep related setting information and actions together as the row wraps. A result or failure is the
 * `notice`: it takes its own line below, so the control it belongs to stays where it was. */
export function SettingRow({ label, description, notice, size = 'regular', children }: PropsWithChildren<{
  readonly label: Said;
  readonly description?: ReactNode;
  readonly notice?: ReactNode;
  /** How tall its controls are. A narrow panel has compact rows. */
  readonly size?: 'regular' | 'compact';
}>) {
  return <View style={styles.setting}>
    <View style={styles.settingLabel}><Text variant="caption">{label}</Text>{description}</View>
    <RowHeight.Provider value={size}>{children}</RowHeight.Provider>
    {notice ? <View style={styles.settingNotice}>{notice}</View> : null}
  </View>;
}
/** The actions that belong to the setting rows above them, clear of the last row's line. */
export function SettingActions({ children }: PropsWithChildren) {
  return Children.toArray(children).length ? <View style={styles.settingActions}><Row>{children}</Row></View> : null;
}
/** Equal tiles in as many columns as fit, so a set of items scans row by row. */
export function Grid({ children, testID }: PropsWithChildren<{ readonly testID?: string }>) {
  return <View style={styles.grid} testID={testID}>
    {Children.toArray(children).map((child, index) => <View key={index} style={styles.tile}>{child}</View>)}
  </View>;
}
export interface Fact extends Learned { readonly label: Said; readonly value: ReactNode | Phrase; readonly testID?: string }
/** Facts as a bordered label/value table, so a set of conditions scans instead of reading as prose. In a panel on
 * media, which is a surface of its own, they are bare rows. */
export function Facts({ facts, testID }: { readonly facts: readonly Fact[]; readonly testID?: string }) {
  const bare = useGround() === 'media';
  return <View style={bare ? styles.bareFacts : styles.facts} testID={testID}>
    {facts.map((fact, index) => <View key={index} style={bare ? styles.bareFact : [styles.fact, index ? styles.factDivided : null]}>
      <View style={bare ? styles.bareFactLabel : styles.factLabel}><Text variant="caption" muted>{fact.label}</Text></View>
      <View style={bare ? styles.bareFactValue : styles.factValue}>{typeof fact.value === 'string' || isPhrase(fact.value)
        ? <Text writing={fact.writing} quotes={fact.quotes} variant="caption" selectable testID={fact.testID}>{fact.value}</Text> : fact.value}</View>
    </View>)}
  </View>;
}
const styles = StyleSheet.create((theme) => ({
  navigationViewport: (compact: boolean) => ({
    width: compact ? '100%' : 200, maxHeight: compact ? '35%' : undefined,
    flexGrow: 0, flexShrink: compact ? 1 : 0,
    ...divider(theme, compact ? 'bottom' : 'right'),
  }),
  shell: (top: number, bottom: number, compact: boolean, windowBackdrop: boolean) => ({
    flex: 1, minHeight: 0, ...(windowBackdrop && theme.shell.windowTint ? { backgroundColor: 'transparent' } : surface(theme, 'pane')),
    paddingTop: top, paddingBottom: bottom, flexDirection: compact ? 'column' : 'row',
  }),
  backdrop: (windowBackdrop: boolean) => ({
    position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    ...(windowBackdrop ? surface(theme, 'window') : {}),
  }),
  navigation: (compact: boolean) => ({
    width: compact ? '100%' : 200, paddingHorizontal: theme.spacing.compact,
    paddingTop: compact ? theme.spacing.small : theme.spacing.section + theme.spacing.small,
    paddingBottom: theme.spacing.small, gap: theme.spacing.tiny,
    // Only the compact strip wraps; a wrapping column sizes to its widest item and loses its right inset.
    flexDirection: compact ? 'row' : 'column', flexWrap: compact ? 'wrap' : 'nowrap',
  }),
  main: (sidebar: boolean, windowBackdrop: boolean) => ({
    flex: 1, minWidth: 0, minHeight: 0,
    ...(sidebar ? surface(theme, 'bar') : windowBackdrop && theme.shell.windowTint ? { backgroundColor: 'transparent' } : surface(theme, 'pane')),
    ...(sidebar ? {} : fadeInto(theme.shell.canvas)),
  }),
  shellHeader: (sidebar: boolean, touch: boolean, acting: boolean) => ({
    flexShrink: 0, gap: sidebar ? theme.spacing.tiny : theme.spacing.small, paddingHorizontal: sidebar ? theme.spacing.section + theme.spacing.small : theme.spacing.large,
    paddingTop: sidebar || touch ? theme.spacing.medium : theme.spacing.section + theme.spacing.small,
    // The gap to the actions is shared, so that neither side cuts off a focus ring.
    paddingBottom: acting ? (sidebar ? theme.spacing.tiny : theme.spacing.small) / 2 : sidebar || touch ? theme.spacing.small : theme.spacing.medium,
  }),
  shellHeaderActions: (sidebar: boolean, touch: boolean) => ({
    flexShrink: 0, paddingHorizontal: sidebar ? theme.spacing.section + theme.spacing.small : theme.spacing.large,
    paddingTop: (sidebar ? theme.spacing.tiny : theme.spacing.small) / 2, paddingBottom: sidebar || touch ? theme.spacing.small : theme.spacing.medium,
  }),
  headerFade: (sidebar: boolean, windowBackdrop: boolean) => {
    const behind = sidebar ? theme.surfaceRoles.bar.background : windowBackdrop && theme.shell.windowTint ? null : theme.surfaceRoles.pane.background;
    return { position: 'absolute', top: 0, left: 0, right: 0, height: theme.spacing.medium, ...(behind ? fadeFrom(behind) : {}) };
  },
  headerViewport: (compact: boolean) => ({
    flexGrow: 0, flexShrink: compact ? 1 : 0, maxHeight: compact ? '35%' : undefined,
  }),
  // The rows shrink down to nothing before the actions lose any height.
  headerRows: (compact: boolean) => ({ flexGrow: 0, flexShrink: compact ? 1000 : 0 }),
  headerActions: (compact: boolean) => ({ flexGrow: 0, flexShrink: compact ? 1 : 0 }),
  // Retained viewports must keep their offset through responsive reflow and portal dialogs.
  shellScroll: { flex: 1, minHeight: 0, _web: { overflowAnchor: 'none' } },
  shellBody: (sidebar: boolean, inset: 'standard' | 'none') => ({ flexGrow: 1,
    paddingLeft: inset === 'none' ? 0 : sidebar ? theme.spacing.section + theme.spacing.small : theme.spacing.large,
    paddingRight: inset === 'none' ? 0 : sidebar ? theme.spacing.section : theme.spacing.large,
    paddingTop: inset === 'none' ? 0 : theme.spacing.medium,
    paddingBottom: theme.spacing.large, alignItems: 'center' }),
  shellContent: (inset: 'standard' | 'none') => ({ width: '100%', maxWidth: inset === 'none' ? undefined : 1184, gap: inset === 'none' ? 0 : theme.spacing.comfortable }),
  panel: (inset: 'standard' | 'compact' | 'spacious', look: 'glass' | 'solid' | 'tile') => ({
    ...surface(theme, 'tile', look === 'glass' ? {} : { fill: 'opaque' }),
    padding: inset === 'compact' ? look === 'tile' ? theme.spacing.compact : theme.spacing.small + theme.spacing.tiny / 2
      : inset === 'spacious' ? theme.spacing.large : theme.spacing.medium, gap: theme.spacing.compact }),
  panelHover: surface(theme, 'tile', { state: 'hover' }),
  panelPressed: { transform: [{ scale: 0.99 }] },
  stack: { gap: theme.spacing.compact },
  section: { gap: theme.spacing.small },
  sectionHeading: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  sectionMarker: { height: theme.typography.groupTitle.fontSize, ...divider(theme, 'left', 'strong') },
  // A row nested in another wrapping row stays within it, so its own children wrap instead of overflowing.
  row: (wrap: boolean, tight: boolean) => ({ flexDirection: 'row', flexWrap: wrap ? 'wrap' : 'nowrap', alignItems: 'center', gap: tight ? theme.spacing.tiny * 1.5 : theme.spacing.compact, maxWidth: '100%' }),
  setting: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: theme.spacing.medium, paddingVertical: theme.spacing.medium, ...divider(theme, 'bottom') },
  settingLabel: { flex: 1, minWidth: 0, flexBasis: 180, gap: theme.spacing.tiny / 2 },
  settingNotice: { width: '100%' },
  settingActions: { paddingTop: theme.spacing.compact },
  grid: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small },
  tile: { flexGrow: 1, flexBasis: 160, minWidth: 0, maxWidth: '100%', flexDirection: 'row', alignItems: 'center',
    justifyContent: 'space-between', gap: theme.spacing.small, paddingVertical: theme.spacing.small,
    paddingHorizontal: theme.spacing.compact, ...surface(theme, 'inset') },
  facts: { ...surface(theme, 'inset'), overflow: 'hidden' },
  fact: { flexDirection: 'row', flexWrap: 'wrap', columnGap: theme.spacing.medium, rowGap: theme.spacing.tiny,
    paddingVertical: theme.spacing.small, paddingHorizontal: theme.spacing.compact },
  factDivided: divider(theme, 'top'),
  bareFacts: { gap: theme.spacing.tiny },
  bareFact: { flexDirection: 'row', gap: theme.spacing.small },
  bareFactLabel: { flexShrink: 0 },
  bareFactValue: { flexShrink: 1, minWidth: 0 },
  factLabel: { flexBasis: 150, flexGrow: 0, flexShrink: 0 },
  factValue: { flexBasis: 200, flexGrow: 1, flexShrink: 1, minWidth: 0 },
}));
