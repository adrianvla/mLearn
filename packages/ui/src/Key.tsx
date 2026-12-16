import { Text, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { surface } from './primitives/Surface';

/** A keyboard key shown as a keycap, for shortcut hints beside an action. */
export function Key({ label }: { readonly label: string }) {
  return <View style={styles.cap} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
    <Text style={styles.label}>{label}</Text>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  cap: {
    minWidth: theme.typography.detail.lineHeight + theme.spacing.tiny, alignItems: 'center', justifyContent: 'center',
    paddingHorizontal: theme.spacing.tiny + 2, paddingVertical: 1,
    ...surface(theme, 'control'), flexShrink: 0,
    _web: { userSelect: 'none' },
  },
  label: { ...theme.typography.detail, color: theme.colors.muted },
}));
