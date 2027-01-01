import { useEffect, useState } from 'react';
import { ScrollView, View } from 'react-native';
import { router, useLocalSearchParams } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { catalog } from '../catalog';
import { ComponentSection } from '../ComponentSection';
import { Grounds } from '../Grounds';
import { SurfaceRoles } from '../SurfaceRoles';
import { useGallerySettings, type ForcedState, type GallerySettings } from '../GallerySettings';
import { surface } from '@mlearn/ui/surface';

const scales = ['0.85', '1', '1.25', '1.5'];
// A record, so a new interaction state fails to compile until the gallery can force it.
const stateLabels: { readonly [State in ForcedState]: string } = {
  none: 'Live', hovered: 'Hover', pressed: 'Pressed', focused: 'Focus', disabled: 'Disabled' };
const states = (Object.keys(stateLabels) as ForcedState[]).map(value => ({ value, label: stateLabels[value] }));

function Control({ label, children }: { readonly label: string; readonly children: React.ReactNode }) {
  return <View style={styles.control}><Text variant="detail" muted>{label}</Text>{children}</View>;
}

export default function Gallery() {
  const { settings, update } = useGallerySettings();
  const params = useLocalSearchParams<{ component?: string }>();
  const filter = (params.component ?? '').toLowerCase();
  const shown = catalog.filter(entry => entry.id.toLowerCase().includes(filter));
  const unmigrated = catalog.filter(entry => entry.interaction === 'own').map(entry => entry.name);
  const [ready, setReady] = useState(false);
  useEffect(() => setReady(true), []);
  return <ScrollView style={styles.page} contentContainerStyle={styles.content}>
    <View style={styles.header}>
      <Text variant="heading">UI Gallery</Text>
      <Text variant="caption" muted testID={ready ? 'gallery-ready' : undefined}>
        {`${catalog.length} components from @mlearn/ui`}
      </Text>
    </View>
    <View style={styles.controls}>
      <Control label="Theme"><SegmentedControl value={settings.scheme}
        options={[{ value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }]}
        onValueChange={scheme => update({ scheme: scheme as GallerySettings['scheme'] })} /></Control>
      <Control label="Surface"><SegmentedControl value={String(settings.surface)}
        options={['0', '1', '2'].map(value => ({ value, label: value }))}
        onValueChange={surface => update({ surface: Number(surface) as GallerySettings['surface'] })} /></Control>
      <Control label="Text scale"><SegmentedControl value={String(settings.textScale)}
        options={scales.map(value => ({ value, label: `${value}×` }))}
        onValueChange={scale => update({ textScale: Number(scale) })} /></Control>
      <Control label="State"><SegmentedControl value={settings.state} options={states}
        onValueChange={state => update({ state: state as ForcedState })} /></Control>
      <Control label="Texts"><SegmentedControl value={settings.language}
        options={[{ value: 'en', label: 'English' }, { value: 'xx-long', label: 'Long' }]}
        onValueChange={language => update({ language: language as GallerySettings['language'] })} /></Control>
      <Control label="Filter"><TextField label="Filter components" variant="search" value={params.component ?? ''}
        onChangeText={component => router.setParams({ component: component || undefined })} /></Control>
    </View>
    {unmigrated.length ? <Text variant="detail" muted selectable>
      {`Own interaction, not on useInteractionState yet: ${unmigrated.join(', ')}`}
    </Text> : null}
    {!filter || 'surface roles'.includes(filter) ? <><SurfaceRoles /><Grounds /></> : null}
    {shown.map(entry => <ComponentSection key={entry.id} entry={entry} />)}
  </ScrollView>;
}

const styles = StyleSheet.create(theme => ({
  page: { flex: 1, ...surface(theme, 'page') },
  content: { padding: theme.spacing.large, gap: theme.spacing.small },
  header: { gap: theme.spacing.tiny },
  controls: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.medium, paddingVertical: theme.spacing.small },
  // A control never outgrows the page: a long segmented control gives way instead of touching the edge.
  control: { gap: theme.spacing.tiny, minWidth: 180, maxWidth: '100%' },
}));
