import { View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { SurfaceRole } from '@mlearn/theme';
import { OnSurface } from '@mlearn/ui/ground';
import { Text } from '@mlearn/ui/text';
import { pill, surface, type PillTone, type SurfaceOptions } from '@mlearn/ui/surface';

const mediaRoles: ReadonlySet<SurfaceRole> = new Set(['overlay', 'overlayBar', 'popover', 'stage', 'translation', 'meaning', 'grammar']);
const allEdges = ['top', 'bottom', 'left', 'right'] as const;
const tones: readonly PillTone[] = ['neutral', 'info', 'positive', 'negative', 'warning'];

type Tile = { readonly role: SurfaceRole; readonly label: string; readonly options: SurfaceOptions };

/** Every surface role side by side with the states it defines; media roles sit on the media stage they are drawn over. */
export function SurfaceRoles() {
  const { theme } = useUnistyles();
  const roles = (Object.keys(theme.surfaceRoles) as SurfaceRole[]).filter(role => role !== 'pill');
  const tiles: Tile[] = roles.flatMap(role => {
    const look = theme.surfaceRoles[role];
    return [{ role, label: role, options: {} },
      ...('hover' in look ? [{ role, label: `${role} · hover`, options: { state: 'hover' } as const }] : []),
      ...('selected' in look ? [{ role, label: `${role} · selected`, options: { state: 'selected' } as const }] : [])];
  });
  const row = (media: boolean) => tiles.filter(tile => mediaRoles.has(tile.role) === media).map(tile =>
    <View key={tile.label} style={styles.tile(tile.role, tile.options)} testID={`surface-role:${tile.label}`}>
      {/* The label sits on its own chip: a role such as readingCover is paper of any colour. */}
      <View style={styles.label}><OnSurface role="popover"><Text variant="detail">{tile.label}</Text></OnSurface></View>
    </View>);
  return <View style={styles.section} testID="gallery-surface-roles">
    <Text variant="groupTitle" accessibilityRole="header">Surface roles</Text>
    <View style={styles.backdrop('inset')}>{row(false)}</View>
    <View style={styles.backdrop('stage')}>{row(true)}</View>
    <View style={styles.backdrop('inset')}>
      {tones.map(tone => <View key={tone} style={styles.pill(tone)} testID={`surface-role:pill ${tone}`}>
        <Text variant="detail">{`pill · ${tone}`}</Text>
      </View>)}
    </View>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  section: { gap: theme.spacing.small, paddingVertical: theme.spacing.medium },
  backdrop: (role: 'inset' | 'stage') => ({ flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.compact,
    padding: theme.spacing.compact, ...surface(theme, role) }),
  tile: (role: SurfaceRole, options: SurfaceOptions) => ({ width: 150, height: 88, padding: theme.spacing.small,
    justifyContent: 'flex-end', ...surface(theme, role, { edges: allEdges, ...options }) }),
  label: { alignSelf: 'flex-start', paddingHorizontal: theme.spacing.tiny, ...pill(theme, { quiet: 'metadata' }) },
  pill: (tone: PillTone) => ({ paddingHorizontal: theme.spacing.compact, paddingVertical: theme.spacing.tiny,
    ...pill(theme, { tone }) }),
}));
