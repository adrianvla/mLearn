import { View } from 'react-native';
import Svg, { Path } from 'react-native-svg';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import { divider } from './primitives/Surface';
import { Text } from './primitives/Text';

export interface TrendPoint { readonly at: number; readonly value: number; readonly low: number; readonly high: number }

const WIDTH = 100;
const HEIGHT = 100;
/** Points further apart than this many milliseconds are not joined: nobody knows what was between them. */
const GAP = 45 * 86_400_000;

/** How a share changed over time, from none at the bottom to all at the top, inside the band where it can lie. The
 * sentence beside it says what it shows; `label` says it to a screen reader. */
export function Trend({ points, label, from, to, testID }: {
  readonly points: readonly TrendPoint[];
  readonly label: Said;
  /** What stands under the first and under the last point. */
  readonly from: Said;
  readonly to: Said;
  readonly testID?: string;
}) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const first = points[0]?.at ?? 0;
  const span = Math.max(1, (points.at(-1)?.at ?? 0) - first);
  const place = (at: number, share: number) => `${(at - first) / span * WIDTH} ${(1 - share) * HEIGHT}`;
  const runs: TrendPoint[][] = [];
  for (const point of points) {
    const run = runs.at(-1);
    if (run && point.at - run[run.length - 1].at <= GAP) run.push(point); else runs.push([point]);
  }
  // A point without a neighbour still has a width of its own.
  const drawn = runs.map(run => run.length > 1 ? run : [{ ...run[0], at: Math.max(first, run[0].at - span / 100) }, { ...run[0], at: Math.min(first + span, run[0].at + span / 100) }]);
  const bands = drawn.map(run => `M ${[...run.map(point => place(point.at, point.high)),
    ...run.toReversed().map(point => place(point.at, point.low))].join(' L ')} Z`);
  return <View testID={testID} accessible accessibilityRole="image" accessibilityLabel={read(label)} style={styles.root}>
    <View style={styles.plot}>
      <Svg width="100%" height="100%" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden>
        <Path d={bands.join(' ')} fill={theme.colors.muted} fillOpacity={0.22} />
        <Path d={drawn.map(run => `M ${run.map(point => place(point.at, point.value)).join(' L ')}`).join(' ')} fill="none" stroke={theme.colors.text}
          strokeWidth={2} strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
      </Svg>
    </View>
    <View style={styles.ends}>
      <Text variant="caption" muted selectable={false}>{from}</Text>
      <Text variant="caption" muted selectable={false}>{to}</Text>
    </View>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { width: '100%', minWidth: 0, gap: theme.spacing.tiny },
  plot: { height: 96, ...divider(theme, 'top'), ...divider(theme, 'bottom') },
  ends: { flexDirection: 'row', justifyContent: 'space-between', gap: theme.spacing.small },
}));
