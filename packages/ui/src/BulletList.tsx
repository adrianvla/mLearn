import { Text, View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { ResolvedTheme } from '@mlearn/theme';

/** Short lines under each other, each behind its bullet; a line that wraps stays clear of the bullet. */
export function BulletList({ items, variant = 'body', tone = 'content', color, selectable = true }: {
  readonly items: readonly string[];
  readonly variant?: keyof ResolvedTheme['typography'];
  readonly tone?: 'content' | 'media';
  /** The ink of the control that holds the list. */
  readonly color?: string;
  readonly selectable?: boolean;
}) {
  const { theme } = useUnistyles();
  const ink = { color: color ?? (tone === 'media' ? theme.media.text : theme.colors.text) };
  return <View style={styles.list}>{items.map((item, index) => <View key={index} style={styles.item}>
    <Text aria-hidden style={[styles.text(variant), ink]}>•</Text>
    <Text selectable={selectable} style={[styles.text(variant), styles.line, ink]}>{item}</Text>
  </View>)}</View>;
}

const styles = StyleSheet.create(theme => ({
  list: { flexShrink: 1, minWidth: 0 },
  item: { flexDirection: 'row', gap: theme.spacing.small },
  text: (variant: keyof ResolvedTheme['typography']) => ({ ...theme.typography[variant] }),
  line: { flexShrink: 1, minWidth: 0 },
}));
