import { View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import type { Said } from '@mlearn/texts';
import { useGround } from './primitives/Ground';
import { hueInk, pill as pillLook, stateInk } from './primitives/Surface';
import { useTouchLayout } from './primitives/PointerLayout';
import { useRowHeight } from './primitives/RowHeight';
import { Words, type Learned } from './primitives/Text';

export type BadgeState = 'neutral' | 'info' | 'positive' | 'negative' | 'warning';

/** Static metadata on a tint, or a state. A state is only its word in its colour: on a surface it would look like the
 * action that brings it about. */
export function Badge({ label, color, state, variant = 'partOfSpeech', selectable = false, size = 'default', writing, quotes }: Learned & {
  readonly label: Said;
  readonly color?: string | null;
  readonly state?: BadgeState;
  readonly variant?: 'reading' | 'label' | 'partOfSpeech';
  readonly selectable?: boolean;
  readonly size?: 'default' | 'compact';
}) {
  const { theme } = useUnistyles();
  const ground = useGround();
  const rowHeight = useRowHeight(), touchLayout = useTouchLayout();
  const reading = variant === 'reading' ? (ground === 'media' ? theme.media.pills : theme.pills).neutral : null;
  const look = color ? pillLook(theme, { hue: color, palette: ground })
    : state ? null
    : reading ? pillLook(theme, { tone: 'neutral', palette: ground })
    : pillLook(theme, { quiet: variant === 'partOfSpeech' ? 'metadata' : ground === 'media' ? 'media' : 'content' });
  // Package hues are valid hex colors, not contrast-certified ink: the ink keeps the hue but reads at 4.5:1 on its pill.
  const foreground = color ? hueInk(theme, color, ground) : state ? stateInk(theme, state, ground) : (reading ? reading.text
    : variant === 'label' && ground === 'content' ? theme.colors.text : theme.media.text);
  return <View style={[styles.root(variant, size === 'compact', look !== null, rowHeight && (touchLayout ? 'touch' : rowHeight)), look && styles.look(look)]}>
    <Words writing={writing} quotes={quotes} selectable={selectable} style={[styles.label(variant, size === 'compact'), { color: foreground }]}>{label}</Words>
  </View>;
}
const styles = StyleSheet.create(theme => ({
  root: (variant: 'reading' | 'label' | 'partOfSpeech', compact: boolean, tinted: boolean, height: 'regular' | 'compact' | 'touch' | null) => ({
    maxWidth: '100%',
    // A reading and the labels beside it form one row of equal-height pills.
    minHeight: height ? theme.controls.height[height] : variant === 'partOfSpeech' || compact ? undefined : theme.typography.inspectionReading.lineHeight + theme.spacing.tiny * 2,
    justifyContent: 'center',
    paddingVertical: compact ? 5 : variant === 'partOfSpeech' ? theme.spacing.tiny * 0.75 : theme.spacing.tiny,
    paddingHorizontal: !tinted ? 0 : compact ? 10 : variant === 'partOfSpeech' ? theme.spacing.small * 0.75 : theme.spacing.compact,
  }),
  // The look crosses into a stylesheet so its web sheen is applied.
  look: (look: ReturnType<typeof pillLook>) => look,
  label: (variant: 'reading' | 'label' | 'partOfSpeech', compact: boolean) => ({
    ...theme.typography[compact ? 'compactPill' : variant === 'reading' ? 'inspectionReading' : variant === 'label' ? 'knowledgeAction' : 'badge'],
    flexShrink: 1,
  }),
}));
