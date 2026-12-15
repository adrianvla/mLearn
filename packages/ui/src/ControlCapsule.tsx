import type { PropsWithChildren, ReactNode } from 'react';
import { View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { Text } from './Text';
import { useSoftKeyboard } from './formFactor';

const edge = 12;
const height = 56;

/** Bottom space a touch screen keeps clear so its last content does not end under the capsule. */
export function useCapsuleClearance() {
  return Math.max(useSafeAreaInsets().bottom, edge) + height + edge;
}

/**
 * The one floating control group of a touch screen: the way back at its leading end, then the few
 * actions of the current activity, within reach of the thumb. Pointer layouts keep their toolbars.
 * It leaves while the software keyboard is up; an inline capsule stays with the field it sits beside.
 */
export function ControlCapsule({ label, children, notice, placement = 'floating', fill = false, testID = 'control-capsule' }: PropsWithChildren<{
  readonly label: string;
  /** State or recovery for the capsule's own actions, shown directly above it. */
  readonly notice?: ReactNode;
  readonly placement?: 'floating' | 'inline';
  /** Use the available width instead of the width of the controls. */
  readonly fill?: boolean;
  readonly testID?: string;
}>) {
  const insets = useSafeAreaInsets();
  const keyboard = useSoftKeyboard();
  if (placement === 'floating' && keyboard) return null;
  const pill = <View accessibilityRole="toolbar" accessibilityLabel={label} testID={testID} style={styles.pill(fill)}>
    <View pointerEvents="none" style={styles.material} />
    {children}
  </View>;
  if (placement === 'inline') return pill;
  return <View pointerEvents="box-none" style={[styles.dock, { bottom: Math.max(insets.bottom, edge),
    paddingLeft: Math.max(insets.left, edge), paddingRight: Math.max(insets.right, edge) }]}>
    {notice ? <View style={styles.notice}><View pointerEvents="none" style={styles.noticeMaterial} />{notice}</View> : null}
    {pill}
  </View>;
}

/** Separates the way back from the activity's own actions. */
export function CapsuleDivider() { return <View style={styles.divider} />; }

/** A value the capsule reports between its actions, such as the reading position. */
export function CapsuleLabel({ children, testID }: { readonly children: string; readonly testID?: string }) {
  return <View style={styles.label}><Text tone="media" variant="compactAction" numberOfLines={1} testID={testID}>{children}</Text></View>;
}

const styles = StyleSheet.create(theme => ({
  dock: { position: 'absolute', left: 0, right: 0, zIndex: 5, alignItems: 'center', gap: theme.spacing.small,
    _web: { userSelect: 'none' } },
  pill: (fill: boolean) => ({ flexDirection: 'row', alignItems: 'center', gap: 2, minHeight: height, maxWidth: '100%',
    width: fill ? '100%' : undefined, padding: (height - theme.controls.height.touch) / 2 - 1,
    borderRadius: height / 2, borderWidth: 1, borderColor: theme.media.border, overflow: 'hidden',
    _web: { boxShadow: '0 10px 28px -10px #00000073', overflow: 'visible' } }),
  material: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0, borderRadius: height / 2,
    backgroundColor: theme.media.panel, _web: { backdropFilter: theme.media.backdrop } },
  notice: { maxWidth: 560, borderRadius: theme.radius + 4, borderWidth: 1, borderColor: theme.media.border,
    paddingVertical: theme.spacing.small, paddingHorizontal: theme.spacing.compact, overflow: 'hidden' },
  noticeMaterial: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    backgroundColor: theme.media.panel, _web: { backdropFilter: theme.media.backdrop } },
  divider: { width: 1, height: 24, marginHorizontal: theme.spacing.tiny, backgroundColor: theme.media.border },
  label: { minWidth: 44, paddingHorizontal: theme.spacing.tiny, alignItems: 'center', flexShrink: 1 },
}));
