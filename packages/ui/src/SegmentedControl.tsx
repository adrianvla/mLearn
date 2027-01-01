import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Said } from '@mlearn/texts';
import { Button } from './Button';
import { surface } from './primitives/Surface';

export function SegmentedControl({ value, options, onValueChange }: {
  readonly value: string;
  readonly options: readonly { readonly value: string; readonly label: Said }[];
  readonly onValueChange: (value: string) => void;
}) {
  return <View style={styles.group}>{options.map(option => <View key={option.value} style={styles.segment}>
    <Button label={option.label} variant="segment" size="compact"
      accessibilityState={{ selected: value === option.value }}
      onPress={() => onValueChange(option.value)} />
  </View>)}</View>;
}

const styles = StyleSheet.create(theme => ({
  group: { flexDirection: 'row', flexWrap: 'wrap', padding: theme.spacing.tiny, gap: theme.spacing.tiny,
    ...surface(theme, 'control', { outline: false }) },
  // Segments share the track but size to their labels, so a long label never wraps onto a second line. Where the labels
  // of a language do not fit beside each other, a segment takes the next row and is not cut.
  segment: { flexGrow: 1, flexShrink: 1, flexBasis: 'auto', minWidth: 0 },
}));
