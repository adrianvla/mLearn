import { View, type StyleProp, type ViewStyle } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useTexts } from '@mlearn/texts/react';
import { text, type Said } from '@mlearn/texts';
import { indicator, shape, surface, type IndicatorTone } from './primitives/Surface';
import { Text } from './primitives/Text';

/** Read-only native progress; an unknown total leaves the current value absent. */
export function Progress({ label, value, style }: {
  readonly label: Said;
  readonly value: number | undefined;
  readonly style?: StyleProp<ViewStyle>;
}) {
  const read = useTexts();
  const percent = value === undefined ? undefined : Math.max(0, Math.min(100, value));
  return <View accessibilityRole="progressbar" accessibilityLabel={read(label)}
    aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} style={[styles.track, style]}>
    {percent === undefined ? null : <View style={[styles.fill, { width: `${percent}%` }]} />}
  </View>;
}

export interface Part { readonly label: Said; readonly count: number; readonly tone: IndicatorTone }
/** How a total divides, as one bar whose legend names every part it shows. A small part stays visible. */
export function Proportions({ parts, testID }: { readonly parts: readonly Part[]; readonly testID?: string }) {
  const shown = parts.filter(part => part.count > 0);
  return <View testID={testID} style={styles.proportions}>
    <View style={styles.bar} aria-hidden>{shown.map((part, index) =>
      <View key={index} testID="proportion" style={styles.part(part.count, part.tone)} />)}</View>
    <View style={styles.legend}>{shown.map((part, index) => <View key={index} style={styles.key}>
      <View style={styles.dot(part.tone)} /><Text variant="caption" selectable={false}>{text('progress.part', { name: part.label, count: part.count })}</Text>
    </View>)}</View>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  proportions: { gap: theme.spacing.small },
  bar: { flexDirection: 'row', height: 10, overflow: 'hidden', ...shape(theme, 'control', { capsule: true }) },
  part: (count: number, tone: IndicatorTone) => ({ flexGrow: count, flexBasis: 0, minWidth: 10, ...indicator(theme, tone) }),
  legend: { flexDirection: 'row', flexWrap: 'wrap', columnGap: theme.spacing.medium, rowGap: theme.spacing.tiny },
  key: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.tiny * 1.5 },
  dot: (tone: IndicatorTone) => ({ width: 8, height: 8, ...indicator(theme, tone, { round: true }) }),
  track: {
    height: 6, overflow: 'hidden', ...surface(theme, 'control', { capsule: true }),
  },
  fill: { height: '100%', ...indicator(theme) },
}));
