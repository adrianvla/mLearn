import { Pressable, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { surface } from './Surface';

/** The handle of a touch bottom sheet: a full touch target that switches the sheet between its two heights. */
export function SheetGrabber({ name, expanded, disabled, onPress }: {
  readonly name: string;
  readonly expanded: boolean;
  readonly disabled: boolean;
  readonly onPress: () => void;
}) {
  return <Pressable accessibilityRole="button" accessibilityLabel={`${expanded ? 'Collapse' : 'Expand'} ${name}`}
    accessibilityState={{ expanded }} disabled={disabled} onPress={onPress} style={styles.grabber}>
    <View style={styles.bar} />
  </Pressable>;
}

const styles = StyleSheet.create(theme => ({
  // A full touch target whose lower part lies over the header's own top inset.
  grabber: { alignSelf: 'center', width: 96, height: 44, marginBottom: -24, paddingTop: theme.spacing.small,
    alignItems: 'center', zIndex: 1, ...surface(theme, 'bare', { web: { outlineOffset: -4 } }) },
  bar: { width: 36, height: 4, borderRadius: 2, backgroundColor: theme.media.metadata },
}));
