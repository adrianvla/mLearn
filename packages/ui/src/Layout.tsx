import { Children, useState, type PropsWithChildren, type ReactNode } from 'react';
import { Platform, Pressable, ScrollView, View, useWindowDimensions, type GestureResponderEvent } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { Text } from './Text';
import { useWindowMaterial } from './Provider';
import { useFormFactor } from './formFactor';
import { useCapsuleClearance } from './ControlCapsule';

/** Bounded application frame with independently scrolling compact controls and content. */
export function AppShell({ header, navigation, capsule, contentInset = 'standard', children }: PropsWithChildren<{
  readonly header: ReactNode;
  readonly navigation?: ReactNode;
  /** Touch layouts: the screen's floating control capsule. The content ends above it. */
  readonly capsule?: ReactNode;
  readonly contentInset?: 'standard' | 'none';
}>) {
  const insets = useSafeAreaInsets();
  const { width } = useWindowDimensions();
  const compact = width < 700;
  const windowMaterial = useWindowMaterial();
  // Keep the scroll viewport itself below desktop overlay traffic lights;
  // padding inside scrolling navigation would disappear as the user scrolls.
  // A touch screen has no window titlebar over the content: only its own safe area applies.
  const touch = useFormFactor() !== 'desktop';
  const clearance = useCapsuleClearance();
  const top = Platform.OS === 'web' && compact && !touch ? Math.max(insets.top, 28) : insets.top;
  return <View testID="app-shell" style={styles.shell(top, insets.bottom, compact, windowMaterial)}>
    {Platform.OS === 'web' ? <View pointerEvents="none" style={styles.material(windowMaterial)} /> : null}
    {navigation ? <ScrollView
      style={styles.navigationViewport(compact)}
      contentContainerStyle={styles.navigation(compact)} keyboardShouldPersistTaps="handled">
      {navigation}
    </ScrollView> : null}
    <View style={styles.main(!!navigation, windowMaterial)}>
      <ScrollView testID="app-shell-header" scrollEnabled={compact}
        style={styles.headerViewport(compact)} contentContainerStyle={styles.shellHeader(!!navigation && !compact, touch)}
        keyboardShouldPersistTaps="handled">{header}</ScrollView>
      <View style={styles.shellScroll}>
        <ScrollView testID="app-shell-content" style={styles.shellScroll} contentContainerStyle={[styles.shellBody(!!navigation && !compact, contentInset), capsule ? { paddingBottom: clearance } : null]}
          keyboardShouldPersistTaps="handled">
          <View style={styles.shellContent(contentInset)}>{children}</View>
        </ScrollView>
        {/* Content scrolling under the header fades out instead of meeting a hard edge. */}
        {Platform.OS === 'web' ? <View pointerEvents="none" style={styles.headerFade(!!navigation, windowMaterial)} /> : null}
      </View>
    </View>
    {capsule}
  </View>;
}
const interactive = 'button, a, input, select, textarea, [role="button"], [role="combobox"], [role="link"]';
/** On web a press that lands on a control inside the panel belongs to that control. */
function pressedInside(event: GestureResponderEvent) {
  const target: unknown = (event.nativeEvent as unknown as { target?: unknown }).target;
  const owner: unknown = event.currentTarget;
  if (Platform.OS !== 'web' || !(target instanceof Element) || !(owner instanceof Element)) return false;
  const control = target.closest(interactive);
  return control !== null && control !== owner && owner.contains(control);
}

export function Panel({ children, inset = 'standard', material = 'glass', onPress, accessibilityLabel, testID }: PropsWithChildren<{
  readonly inset?: 'standard' | 'compact' | 'spacious';
  readonly material?: 'glass' | 'solid' | 'card';
  /** The panel's own action; controls inside it keep theirs. */
  readonly onPress?: () => void;
  readonly accessibilityLabel?: string;
  readonly testID?: string;
}>) {
  const [hovered, setHovered] = useState(false);
  const content = <>
    {material === 'card' ? <View pointerEvents="none" style={styles.cardTint} /> : null}
    {children}
  </>;
  if (!onPress) return <View testID={testID} style={styles.panel(inset, material)}>{content}</View>;
  return <Pressable testID={testID} accessibilityLabel={accessibilityLabel}
    onHoverIn={() => setHovered(true)} onHoverOut={() => setHovered(false)}
    onPress={event => { if (!pressedInside(event)) onPress(); }}
    style={[styles.panel(inset, material), hovered && styles.panelHover]}>{content}</Pressable>;
}
export function Stack({ children }: PropsWithChildren) { return <View style={styles.stack}>{children}</View>; }
export function Section({ title, children }: PropsWithChildren<{ readonly title: string }>) {
  return <View style={styles.section}>
    <View style={styles.sectionHeading}><View style={styles.sectionMarker} /><Text variant="groupTitle" accessibilityRole="header">{title}</Text></View>
    <View>{children}</View>
  </View>;
}
export function Row({ children, wrap = true }: PropsWithChildren<{ readonly wrap?: boolean }>) {
  return <View style={styles.row(wrap)}>{children}</View>;
}
/** Keep related setting information and actions together as the row wraps. */
export function SettingRow({ label, description, children }: PropsWithChildren<{
  readonly label: string;
  readonly description?: ReactNode;
}>) {
  return <View style={styles.setting}>
    <View style={styles.settingLabel}><Text variant="caption">{label}</Text>{description}</View>
    {children}
  </View>;
}
/** Equal tiles in as many columns as fit, so a set of items scans row by row. */
export function Grid({ children, testID }: PropsWithChildren<{ readonly testID?: string }>) {
  return <View style={styles.grid} testID={testID}>
    {Children.toArray(children).map((child, index) => <View key={index} style={styles.tile}>{child}</View>)}
  </View>;
}
export interface Fact { readonly label: string; readonly value: ReactNode; readonly testID?: string }
/** Facts as a bordered label/value table, so a set of conditions scans instead of reading as prose. */
export function Facts({ facts, testID }: { readonly facts: readonly Fact[]; readonly testID?: string }) {
  return <View style={styles.facts} testID={testID}>
    {facts.map((fact, index) => <View key={`${fact.label}-${index}`} style={[styles.fact, index ? styles.factDivided : null]}>
      <View style={styles.factLabel}><Text variant="caption" muted>{fact.label}</Text></View>
      <View style={styles.factValue}>{typeof fact.value === 'string'
        ? <Text variant="caption" selectable testID={fact.testID}>{fact.value}</Text> : fact.value}</View>
    </View>)}
  </View>;
}
const styles = StyleSheet.create((theme) => ({
  navigationViewport: (compact: boolean) => ({
    width: compact ? '100%' : 200, maxHeight: compact ? '35%' : undefined,
    flexGrow: 0, flexShrink: compact ? 1 : 0,
    borderRightWidth: compact ? 0 : 1, borderBottomWidth: compact ? 1 : 0,
    borderColor: theme.colors.border,
  }),
  shell: (top: number, bottom: number, compact: boolean, windowMaterial: boolean) => ({
    flex: 1, minHeight: 0, backgroundColor: windowMaterial && theme.shell.windowTint ? 'transparent' : theme.shell.navigation,
    paddingTop: top, paddingBottom: bottom, flexDirection: compact ? 'column' : 'row',
  }),
  material: (windowMaterial: boolean) => ({
    position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    backgroundColor: windowMaterial && theme.shell.windowTint ? theme.shell.windowTint : 'transparent',
    _web: windowMaterial ? { backdropFilter: theme.shell.windowFilter, WebkitBackdropFilter: theme.shell.windowFilter } : {},
  }),
  navigation: (compact: boolean) => ({
    width: compact ? '100%' : 200, paddingHorizontal: theme.spacing.compact,
    paddingTop: compact ? theme.spacing.small : theme.spacing.section + theme.spacing.small,
    paddingBottom: theme.spacing.small, gap: theme.spacing.tiny,
    // Only the compact strip wraps; a wrapping column sizes to its widest item and loses its right inset.
    flexDirection: compact ? 'row' : 'column', flexWrap: compact ? 'wrap' : 'nowrap',
  }),
  main: (sidebar: boolean, windowMaterial: boolean) => ({
    flex: 1, minWidth: 0, minHeight: 0,
    backgroundColor: sidebar ? theme.shell.content : windowMaterial && theme.shell.windowTint ? 'transparent' : theme.colors.background,
    _web: sidebar ? {} : { backgroundImage: `linear-gradient(180deg, transparent 0%, transparent 30%, ${theme.shell.canvas} 130%)` },
  }),
  shellHeader: (sidebar: boolean, touch: boolean) => ({
    flexShrink: 0, gap: sidebar ? theme.spacing.tiny : theme.spacing.small, paddingHorizontal: sidebar ? theme.spacing.section + theme.spacing.small : theme.spacing.large,
    paddingTop: sidebar || touch ? theme.spacing.medium : theme.spacing.section + theme.spacing.small,
    paddingBottom: sidebar || touch ? theme.spacing.small : theme.spacing.medium,
  }),
  headerFade: (sidebar: boolean, windowMaterial: boolean) => {
    const behind = sidebar ? theme.shell.content : windowMaterial && theme.shell.windowTint ? null : theme.colors.background;
    return { position: 'absolute', top: 0, left: 0, right: 0, height: theme.spacing.medium,
      _web: behind ? { backgroundImage: `linear-gradient(180deg, ${behind}, transparent)` } : {} };
  },
  headerViewport: (compact: boolean) => ({
    flexGrow: 0, flexShrink: compact ? 1 : 0, maxHeight: compact ? '35%' : undefined,
  }),
  // Retained viewports must keep their offset through responsive reflow and portal dialogs.
  shellScroll: { flex: 1, minHeight: 0, _web: { overflowAnchor: 'none' } },
  shellBody: (sidebar: boolean, inset: 'standard' | 'none') => ({ flexGrow: 1,
    paddingLeft: inset === 'none' ? 0 : sidebar ? theme.spacing.section + theme.spacing.small : theme.spacing.large,
    paddingRight: inset === 'none' ? 0 : sidebar ? theme.spacing.section : theme.spacing.large,
    paddingTop: inset === 'none' ? 0 : theme.spacing.medium,
    paddingBottom: theme.spacing.large, alignItems: 'center' }),
  shellContent: (inset: 'standard' | 'none') => ({ width: '100%', maxWidth: inset === 'none' ? undefined : 1184, gap: inset === 'none' ? 0 : theme.spacing.comfortable }),
  panel: (inset: 'standard' | 'compact' | 'spacious', material: 'glass' | 'solid' | 'card') => ({
    backgroundColor: material === 'solid' || material === 'card' ? theme.colors.surface : theme.surfaces.glass,
    borderRadius: theme.radius + 4, borderWidth: 1, borderColor: theme.colors.border,
    padding: inset === 'compact' ? material === 'card' ? theme.spacing.compact : theme.spacing.small + theme.spacing.tiny / 2
      : inset === 'spacious' ? theme.spacing.large : theme.spacing.medium, gap: theme.spacing.compact }),
  panelHover: { borderColor: theme.controls.outline },
  cardTint: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    borderRadius: theme.radius + 4, backgroundColor: theme.surfaces.card },
  stack: { gap: theme.spacing.compact },
  section: { gap: theme.spacing.small },
  sectionHeading: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  sectionMarker: { width: 2, height: theme.typography.groupTitle.fontSize, borderRadius: 1, backgroundColor: theme.colors.muted },
  // A row nested in another wrapping row stays within it, so its own children wrap instead of overflowing.
  row: (wrap: boolean) => ({ flexDirection: 'row', flexWrap: wrap ? 'wrap' : 'nowrap', alignItems: 'center', gap: theme.spacing.compact, maxWidth: '100%' }),
  setting: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: theme.spacing.medium, paddingVertical: theme.spacing.compact, borderBottomWidth: 1, borderColor: theme.colors.border },
  settingLabel: { flex: 1, minWidth: 0, flexBasis: 180, gap: theme.spacing.tiny / 2 },
  grid: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small },
  tile: { flexGrow: 1, flexBasis: 160, minWidth: 0, maxWidth: '100%', flexDirection: 'row', alignItems: 'center',
    justifyContent: 'space-between', gap: theme.spacing.small, paddingVertical: theme.spacing.small,
    paddingHorizontal: theme.spacing.compact, borderRadius: theme.radius, borderWidth: 1,
    borderColor: theme.colors.border, backgroundColor: theme.surfaces.card },
  facts: { borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius,
    backgroundColor: theme.surfaces.card, overflow: 'hidden' },
  fact: { flexDirection: 'row', flexWrap: 'wrap', columnGap: theme.spacing.medium, rowGap: theme.spacing.tiny,
    paddingVertical: theme.spacing.small, paddingHorizontal: theme.spacing.compact },
  factDivided: { borderTopWidth: 1, borderColor: theme.colors.border },
  factLabel: { flexBasis: 150, flexGrow: 0, flexShrink: 0 },
  factValue: { flexBasis: 200, flexGrow: 1, flexShrink: 1, minWidth: 0 },
}));
