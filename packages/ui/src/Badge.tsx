import { View, Text as NativeText } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { pill as pillMaterial } from './primitives/Surface';

export type BadgeState = 'neutral' | 'info' | 'positive' | 'negative' | 'warning';

/** Static metadata or a state, distinct from actionable Knowledge pills. A state takes its theme pill color. */
export function Badge({ label, color, state, variant = 'partOfSpeech', tone = 'content', selectable = false, size = 'default' }: {
  readonly label: string;
  readonly color?: string | null;
  readonly state?: BadgeState;
  readonly variant?: 'reading' | 'label' | 'partOfSpeech';
  readonly tone?: 'content' | 'media';
  readonly selectable?: boolean;
  readonly size?: 'default' | 'compact';
}) {
  const { theme } = useUnistyles();
  const channels = color ? [1, 3, 5].map(offset => Number.parseInt(color.slice(offset, offset + 2), 16)) : null;
  // Package hues are valid hex colors, not contrast-certified ink: the ink keeps the hue but is lifted toward white.
  const pill = state ? theme.pills[state] : variant === 'reading' ? theme.pills.neutral : null;
  const material = color ? pillMaterial(theme, { hue: color })
    : pill ? pillMaterial(theme, { tone: state ?? 'neutral' })
    : pillMaterial(theme, { quiet: variant === 'partOfSpeech' ? 'metadata' : tone === 'media' ? 'media' : 'content' });
  const foreground = channels ? `rgb(${channels.map(channel => Math.round(channel * 0.7 + 255 * 0.3)).join(',')})` : (pill ? pill.text
    : variant === 'label' && tone === 'content' ? theme.colors.text : theme.media.text);
  return <View style={[styles.root(variant, size === 'compact'), styles.material(material)]}>
    <NativeText selectable={selectable} style={[styles.label(variant, size === 'compact'), { color: foreground }]}>{label}</NativeText>
  </View>;
}
const styles = StyleSheet.create(theme => ({
  root: (variant: 'reading' | 'label' | 'partOfSpeech', compact: boolean) => ({
    maxWidth: '100%',
    // A reading and the labels beside it form one row of equal-height pills.
    minHeight: variant === 'partOfSpeech' || compact ? undefined : theme.typography.inspectionReading.lineHeight + theme.spacing.tiny * 2,
    justifyContent: 'center',
    paddingVertical: compact ? 5 : variant === 'partOfSpeech' ? theme.spacing.tiny * 0.75 : theme.spacing.tiny,
    paddingHorizontal: compact ? 10 : variant === 'partOfSpeech' ? theme.spacing.small * 0.75 : theme.spacing.compact,
  }),
  // The material crosses into a stylesheet so its web sheen is applied.
  material: (material: ReturnType<typeof pillMaterial>) => material,
  label: (variant: 'reading' | 'label' | 'partOfSpeech', compact: boolean) => ({
    ...theme.typography[compact ? 'compactPill' : variant === 'reading' ? 'inspectionReading' : variant === 'label' ? 'knowledgeAction' : 'badge'],
    flexShrink: 1,
  }),
}));
