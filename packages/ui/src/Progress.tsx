import { View, type StyleProp, type ViewStyle } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { indicator, surface } from './primitives/Surface';

/** Read-only native progress; an unknown total leaves the current value absent. */
export function Progress({ label, value, style }: {
  readonly label: string;
  readonly value: number | undefined;
  readonly style?: StyleProp<ViewStyle>;
}) {
  const percent = value === undefined ? undefined : Math.max(0, Math.min(100, value));
  return <View accessibilityRole="progressbar" accessibilityLabel={label}
    aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} style={[styles.track, style]}>
    {percent === undefined ? null : <View style={[styles.fill, { width: `${percent}%` }]} />}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  track: {
    height: 6, overflow: 'hidden', ...surface(theme, 'control', { capsule: true }),
  },
  fill: { height: '100%', ...indicator(theme) },
}));
