import { Text, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import { surface } from './primitives/Surface';

/** A keyboard key shown as a keycap, for shortcut hints beside an action. `ink` is the host control's label ink,
 * so the key reads on whatever fill that control shows in its current state. */
export function Key({ label, ink }: { readonly label: Said; readonly ink?: string }) {
  const read = useTexts();
  return <View style={styles.cap} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
    <Text style={styles.label(ink)}>{read(label)}</Text>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  cap: {
    minWidth: theme.typography.detail.lineHeight + theme.spacing.tiny, alignItems: 'center', justifyContent: 'center',
    paddingHorizontal: theme.spacing.tiny + 2, paddingVertical: 1,
    ...surface(theme, 'keycap'), flexShrink: 0,
    _web: { userSelect: 'none' },
  },
  label: (ink: string | undefined) => ({ ...theme.typography.detail, color: ink ?? theme.colors.muted }),
}));
