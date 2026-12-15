import { Pressable, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { Icon, type IconName } from './Icon';
import { Text } from './Text';

/** Primary destinations on touch layouts: one row along the bottom edge, above the home indicator. */
export function TabBar({ label, value, tabs, onValueChange }: {
  readonly label: string;
  /** The destination being shown; none is marked when the screen belongs to no tab. */
  readonly value: string | null;
  readonly tabs: readonly { readonly value: string; readonly label: string; readonly icon: IconName }[];
  readonly onValueChange: (value: string) => void;
}) {
  const { theme } = useUnistyles();
  const insets = useSafeAreaInsets();
  return <View testID="tab-bar" accessibilityRole="tablist" accessibilityLabel={label} style={styles.bar(insets.bottom)}>
    <View style={styles.tabs}>
      {tabs.map(tab => {
        const selected = tab.value === value;
        return <Pressable key={tab.value} accessibilityRole="tab" accessibilityLabel={tab.label}
          accessibilityState={{ selected }} aria-selected={selected} onPress={() => onValueChange(tab.value)}
          style={({ pressed }) => [styles.tab, pressed && styles.pressed]}>
          <View style={styles.icon(selected)}>
            <Icon name={tab.icon} size={22} color={selected ? theme.colors.text : theme.colors.muted} />
          </View>
          <Text variant="detail" muted={!selected} numberOfLines={1}>{tab.label}</Text>
        </Pressable>;
      })}
    </View>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  bar: (bottom: number) => ({ flexShrink: 0, paddingBottom: bottom, borderTopWidth: 1, borderColor: theme.colors.border,
    backgroundColor: theme.shell.navigation, _web: { userSelect: 'none' } }),
  // A tablet keeps the destinations together in the middle instead of spreading five targets across the edge.
  tabs: { flexDirection: 'row', width: '100%', maxWidth: 560, alignSelf: 'center', paddingHorizontal: theme.spacing.tiny },
  tab: { flex: 1, minWidth: 44, minHeight: 52, alignItems: 'center', justifyContent: 'center',
    gap: theme.spacing.tiny / 2, paddingVertical: theme.spacing.tiny },
  icon: (selected: boolean) => ({ width: 52, height: 28, alignItems: 'center', justifyContent: 'center',
    borderRadius: theme.radius, backgroundColor: selected ? theme.controls.selected : 'transparent' }),
  pressed: { opacity: 0.6 },
}));
