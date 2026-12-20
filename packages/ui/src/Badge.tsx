import { View, Text as NativeText } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';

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
  // Package hues are valid hex colors, not contrast-certified ink. The badge is
  // the same translucent tinted material as a pill, over a dark floor so a bright
  // parent cannot wash it out; the ink keeps the hue but is lifted toward white.
  const tint = channels ? (alpha: number) => `rgba(${channels.join(',')},${alpha})` : null;
  const pill = state ? theme.pills[state] : variant === 'reading' ? theme.pills.neutral : null;
  const backgroundColor = tint ? tint(0.2) : pill ? pill.surface
    : variant === 'partOfSpeech' ? theme.media.metadata : tone === 'media' ? theme.media.badge : theme.controls.surface;
  const foreground = channels ? `rgb(${channels.map(channel => Math.round(channel * 0.7 + 255 * 0.3)).join(',')})` : (pill ? pill.text
    : variant === 'label' && tone === 'content' ? theme.colors.text : theme.media.text);
  return <View style={[styles.root(variant, size === 'compact'), { backgroundColor },
    pill ? styles.pill(pill.top, pill.surface) : null, tint ? styles.tinted(tint(0.32), tint(0.18)) : null]}>
    <NativeText selectable={selectable} style={[styles.label(variant, size === 'compact'), { color: foreground }]}>{label}</NativeText>
  </View>;
}
const styles = StyleSheet.create(theme => ({
  root: (variant: 'reading' | 'label' | 'partOfSpeech', compact: boolean) => ({
    maxWidth: '100%',
    // A reading and the labels beside it form one row of equal-height pills.
    minHeight: variant === 'partOfSpeech' || compact ? undefined : theme.typography.inspectionReading.lineHeight + theme.spacing.tiny * 2,
    justifyContent: 'center',
    borderRadius: variant === 'partOfSpeech' && !compact ? 4 : theme.radius,
    paddingVertical: compact ? 5 : variant === 'partOfSpeech' ? theme.spacing.tiny * 0.75 : theme.spacing.tiny,
    paddingHorizontal: compact ? 10 : variant === 'partOfSpeech' ? theme.spacing.small * 0.75 : theme.spacing.compact,
  }),
  pill: (top: string, surface: string) => ({ _web: { backgroundImage: `linear-gradient(${top}, ${surface})` } }),
  tinted: (top: string, bottom: string) => ({
    _web: { backgroundImage: `linear-gradient(${top}, ${bottom}), linear-gradient(#000000A6, #000000A6)`,
      boxShadow: 'inset 0 1px 0 #FFFFFF0D' },
  }),
  label: (variant: 'reading' | 'label' | 'partOfSpeech', compact: boolean) => ({
    ...theme.typography[compact ? 'compactPill' : variant === 'reading' ? 'inspectionReading' : variant === 'label' ? 'knowledgeAction' : 'badge'],
    flexShrink: 1,
  }),
}));
