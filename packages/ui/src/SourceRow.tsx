import { Platform, Pressable, View, useWindowDimensions } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { Icon, type IconName } from './Icon';
import { Progress } from './Progress';
import { Text, type Learned } from './primitives/Text';
import { useInteractionState } from './primitives/InteractionState';
import { surface } from './primitives/Surface';

/** One source continuation target; unavailable progress stays explicitly unknown. */
export function SourceRow({ title, detail, meta, icon, progress, disabled = false, quotes, onPress }: Pick<Learned, 'quotes'> & {
  readonly title: string;
  readonly detail: string;
  readonly meta?: string;
  readonly icon: IconName;
  readonly progress?: number;
  readonly disabled?: boolean;
  readonly onPress: () => void;
}) {
  const { theme } = useUnistyles();
  const { width } = useWindowDimensions();
  const interaction = useInteractionState(disabled);
  const { hovered, focused, pressed, disabled: blocked } = interaction.state;
  // UIKit groups these descendants; its value keeps detail separate from the
  // action label. Android would append that value to the label instead.
  return <Pressable accessibilityRole="button" accessibilityLabel={`Continue ${title}`}
    accessibilityValue={Platform.OS === 'ios' ? { text: meta ? `${detail}, ${meta}` : detail } : undefined}
    disabled={blocked} onPress={onPress} {...interaction.handlers}
    style={[styles.row, !blocked && (hovered || pressed) && styles.hover,
      focused && styles.focus, blocked && styles.disabled]}>
    <Icon name={icon} size={24} color={theme.colors.muted} />
    <View style={styles.info}>
      <Text variant="sourceTitle" quotes={quotes} numberOfLines={1}>{title}</Text>
      <View style={styles.metadata}>
        <Text variant="detail" muted quotes={quotes} numberOfLines={2}>{detail}</Text>
        {meta ? <Text variant="detail" muted>{meta}</Text> : null}
      </View>
      {progress !== undefined ? <Progress label={`${title} progress`} value={progress} /> : null}
    </View>
    {width > 600 && progress !== undefined ? <Text variant="caption">{Math.round(progress)}%</Text> : null}
  </Pressable>;
}

const styles = StyleSheet.create(theme => ({
  row: { minHeight: 72, minWidth: 0, flexDirection: 'row', alignItems: 'center',
    gap: theme.spacing.compact, padding: theme.spacing.small + theme.spacing.tiny / 2,
    ...surface(theme, 'card') },
  info: { flex: 1, minWidth: 0, gap: theme.spacing.tiny },
  metadata: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small },
  hover: surface(theme, 'card', { state: 'hover' }),
  focus: { _web: { outlineWidth: 2, outlineStyle: 'solid',
    outlineColor: theme.colors.accent, outlineOffset: 2 } },
  disabled: { opacity: 0.5 },
}));
