import { View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { ResolvedTheme } from '@mlearn/theme';
import type { Said } from '@mlearn/texts';
import { useGround } from './primitives/Ground';
import { textOnMedia, Words, type Learned } from './primitives/Text';

/** Short lines under each other, each behind its bullet; a line that wraps stays clear of the bullet. */
export function BulletList({ items, variant = 'body', tone: asked, color, selectable = true, writing, quotes }: Learned & {
  readonly items: readonly Said[];
  readonly variant?: keyof ResolvedTheme['typography'];
  readonly tone?: 'content' | 'media';
  /** The ink of the control that holds the list. */
  readonly color?: string;
  readonly selectable?: boolean;
}) {
  const { theme } = useUnistyles();
  const ground = useGround();
  const tone = asked ?? ground;
  const ink = { color: color ?? (tone === 'media' || textOnMedia(variant) ? theme.media.text : theme.colors.text) };
  return <View style={styles.list}>{items.map((item, index) => <View key={index} style={styles.item}>
    <Words aria-hidden style={[styles.text(variant), ink]}>•</Words>
    <Words writing={writing} quotes={quotes} selectable={selectable} style={[styles.text(variant), styles.line, ink]}>{item}</Words>
  </View>)}</View>;
}

const styles = StyleSheet.create(theme => ({
  list: { flexShrink: 1, minWidth: 0 },
  item: { flexDirection: 'row', gap: theme.spacing.small },
  text: (variant: keyof ResolvedTheme['typography']) => ({ ...theme.typography[variant] }),
  line: { flexShrink: 1, minWidth: 0 },
}));
