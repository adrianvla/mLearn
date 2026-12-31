import { Children, type PropsWithChildren, type ReactNode } from 'react';
import { Platform, Pressable, View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import { Icon, type IconName } from './Icon';
import { Text } from './primitives/Text';
import { useInteractionState } from './primitives/InteractionState';
import { shape, surface } from './primitives/Surface';

export function ActivityTile({ title, description, icon, onPress, accessibilityLabel = title, testID, disabled = false, action, dense = false, children }: PropsWithChildren<{
  readonly title: Said;
  readonly accessibilityLabel?: Said;
  readonly testID?: string;
  readonly description?: Said;
  readonly icon: IconName;
  readonly onPress: () => void;
  readonly disabled?: boolean;
  /** The tile's own control at the end of its heading row, instead of a row of its own. */
  readonly action?: ReactNode;
  /** Hub density: several activities fit one phone screen. */
  readonly dense?: boolean;
}>) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const interaction = useInteractionState(disabled);
  const { hovered, focused, pressed, disabled: blocked } = interaction.state;
  const header = <View pointerEvents="none" style={[styles.header, blocked && styles.disabledHeader]}>
    <View style={styles.icon(dense)}><Icon name={icon} size={dense ? 20 : 22} color={theme.colors.text} /></View>
    <View style={styles.copy}>
      <Text variant={dense ? 'listTitle' : 'section'} numberOfLines={dense ? 1 : undefined} accessibilityRole="header">{title}</Text>
      {description ? <Text variant="caption" muted>{description}</Text> : null}
    </View>
  </View>;
  const web = Platform.OS === 'web';
  const press = <Pressable testID={testID} accessibilityRole="button" accessibilityLabel={read(accessibilityLabel)}
    disabled={blocked} onPress={onPress} {...interaction.handlers}
    style={web ? styles.stretchedAction : styles.nativeAction}>
    {web ? null : header}
  </Pressable>;
  // Web stretches the tile's target under a plain heading; native keeps the heading itself as the target.
  const heading = web ? header : press;
  return <View style={[styles.tile(dense), !blocked && (hovered || pressed) && styles.hover,
    !blocked && focused && styles.focus]}>
    {web ? press : null}
    {action ? <View style={styles.headingRow}><View style={styles.copy}>{heading}</View>
      <View style={styles.action}>{action}</View></View> : heading}
    {Children.count(children) ? <View style={styles.content}>{children}</View> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  tile: (dense: boolean) => ({ flexGrow: 1, minWidth: 0, position: 'relative', padding: dense ? theme.spacing.compact : theme.spacing.medium,
    gap: dense ? theme.spacing.small : theme.spacing.compact, ...surface(theme, 'tile') }),
  headingRow: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  // Like the content region, the heading action is lifted above the tile's own stretched target.
  action: { flexShrink: 0, _web: { zIndex: 2 } },
  stretchedAction: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    zIndex: 1, ...surface(theme, 'bare'), ...shape(theme, 'tile') },
  // Native sibling stacking does not lift descendant controls above an overlay.
  // Keep the header action separate so every preview/import retains its target.
  nativeAction: { minHeight: 44, justifyContent: 'center', ...surface(theme, 'bare') },
  header: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.compact },
  icon: (dense: boolean) => ({ width: dense ? 36 : 40, height: dense ? 36 : 40, alignItems: 'center', justifyContent: 'center',
    ...surface(theme, 'control') }),
  copy: { flex: 1, minWidth: 0 },
  // RN Web Views create stacking contexts. Lift the whole independent preview
  // region, not a descendant button that cannot escape its ancestors.
  content: { gap: theme.spacing.compact, _web: { zIndex: 2 } },
  disabledHeader: { opacity: 0.5 },
  hover: surface(theme, 'tile', { state: 'hover' }),
  focus: { _web: { outlineWidth: 2, outlineStyle: 'solid',
    outlineColor: theme.colors.accent, outlineOffset: 2 } },
}));
