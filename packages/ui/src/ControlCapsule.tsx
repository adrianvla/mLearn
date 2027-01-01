import { createContext, useContext, useLayoutEffect, type PropsWithChildren, type ReactNode } from 'react';
import { View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import { Text } from './primitives/Text';
import { BackdropLayer } from './primitives/BackdropLayer';
import { OnSurface } from './primitives/Ground';
import { divider, surface } from './primitives/Surface';
import { useSoftKeyboard } from './primitives/FormFactor';

const edge = 12;
const height = 56;

/** The screen's shell listens here: a floating capsule that is mounted tells it to keep the content clear of it. */
export const CapsulePresence = createContext<(present: boolean) => void>(() => {});

/** Bottom space a touch screen keeps clear so its last content does not end under the capsule. */
export function useCapsuleClearance() {
  return Math.max(useSafeAreaInsets().bottom, edge) + height + edge;
}

/**
 * The one floating control group of a touch screen: the way back at its leading end, then the few
 * actions of the current activity, within reach of the thumb. Pointer layouts keep their toolbars.
 * It leaves while the software keyboard is up.
 */
export function ControlCapsule({ label, children, notice, onNoticeHeight, fill = false, testID = 'control-capsule' }: PropsWithChildren<{
  readonly label: Said;
  /** State or recovery for the capsule's own actions, shown directly above it. */
  readonly notice?: ReactNode;
  /** For a screen that keeps its content clear of the notice as well. */
  readonly onNoticeHeight?: (height: number) => void;
  /** Use the available width instead of the width of the controls. */
  readonly fill?: boolean;
  readonly testID?: string;
}>) {
  const read = useTexts();
  const insets = useSafeAreaInsets();
  const keyboard = useSoftKeyboard();
  const announce = useContext(CapsulePresence);
  useLayoutEffect(() => {
    announce(true);
    return () => announce(false);
  }, [announce]);
  if (keyboard) return null;
  return <View pointerEvents="box-none" style={[styles.dock, { bottom: Math.max(insets.bottom, edge),
    paddingLeft: Math.max(insets.left, edge), paddingRight: Math.max(insets.right, edge) }]}><OnSurface role="overlay">
    {notice ? <View style={styles.notice} onLayout={event => onNoticeHeight?.(event.nativeEvent.layout.height)}><BackdropLayer style={styles.noticeBackdrop} />{notice}</View> : null}
    <View accessibilityRole="toolbar" accessibilityLabel={read(label)} testID={testID} style={styles.pill(fill)}>
      <BackdropLayer style={styles.backdrop} />
      {children}
    </View>
  </OnSurface></View>;
}

/** Separates the way back from the activity's own actions. */
export function CapsuleDivider() { return <View style={styles.divider} />; }

/** A value the capsule reports between its actions, such as the reading position. */
export function CapsuleLabel({ children, testID }: { readonly children: Said; readonly testID?: string }) {
  return <View style={styles.label}><Text tone="media" variant="compactAction" numberOfLines={1} testID={testID}>{children}</Text></View>;
}

const styles = StyleSheet.create(theme => ({
  dock: { position: 'absolute', left: 0, right: 0, zIndex: 5, alignItems: 'center', gap: theme.spacing.small,
    _web: { userSelect: 'none' } },
  pill: (fill: boolean) => ({ flexDirection: 'row', alignItems: 'center', gap: 2, minHeight: height, maxWidth: '100%',
    width: fill ? '100%' : undefined, padding: (height - theme.controls.height.touch) / 2 - 1, overflow: 'hidden',
    ...surface(theme, 'overlay', { layer: 'container', capsule: true }), _web: { overflow: 'visible' } }),
  backdrop: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0, ...surface(theme, 'overlay', { layer: 'backdrop', capsule: true }) },
  notice: { maxWidth: 560, paddingVertical: theme.spacing.small, paddingHorizontal: theme.spacing.compact, overflow: 'hidden',
    ...surface(theme, 'overlay', { layer: 'container', fill: 'dense' }) },
  // Dense: its sentence stands over a page of any colour.
  noticeBackdrop: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0, ...surface(theme, 'overlay', { layer: 'backdrop', fill: 'dense' }) },
  divider: { height: 24, marginHorizontal: theme.spacing.tiny, ...divider(theme, 'left', 'media') },
  label: { minWidth: 44, paddingHorizontal: theme.spacing.tiny, alignItems: 'center', flexShrink: 1 },
}));
