import { Component, type ErrorInfo, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Badge } from '@mlearn/ui/badge';
import { Text } from '@mlearn/ui/text';
import { InteractionStateOverride } from '@mlearn/ui/interaction-state';
import type { CatalogEntry } from './catalog';
import { fixtureFor, type GalleryFixture } from './fixtures';
import { forcedInteraction, useGallerySettings } from './GallerySettings';
import { variantsFor, type Variant } from './variants';
import { divider, pill, surface } from '@mlearn/ui/surface';

const interactionLabel = { hook: 'Interaction hook', composed: 'Via hook control', own: 'Own interaction', none: 'Static' } as const;

class RenderBoundary extends Component<{ readonly fallback: (error: Error) => ReactNode; readonly children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) { return { error }; }
  componentDidCatch(_error: Error, _info: ErrorInfo) {}
  render() { return this.state.error ? this.props.fallback(this.state.error) : this.props.children; }
}

function NeedsFixture({ entry, variant, message }: { readonly entry: CatalogEntry; readonly variant?: string; readonly message: string }) {
  return <View style={styles.failure} testID={`gallery-failed:${entry.id}`}>
    <Text variant="compactAction" tone="content">Needs fixture</Text>
    {variant ? <Text variant="detail" muted>{variant}</Text> : null}
    <Text variant="detail" selectable>{message}</Text>
    <Text variant="detail" muted selectable>{`Add apps/ui-gallery/fixtures/${entry.name}.gallery.tsx`}</Text>
  </View>;
}

/** A media-tone variant is drawn over video or the media panel in the product, so it is staged there too. */
const mediaValue = (value: unknown) => typeof value === 'string' && (value === 'media' || value.startsWith('media') || value === 'capsule' || value === 'subtitle');

function VariantCard({ entry, variant, fixture }: { readonly entry: CatalogEntry; readonly variant: Variant; readonly fixture?: GalleryFixture }) {
  const { settings } = useGallerySettings();
  const Rendered = entry.component!;
  const media = fixture?.stage === 'media' || Object.values(variant.props).some(mediaValue);
  return <RenderBoundary key={`${variant.key}:${settings.scheme}:${settings.state}:${settings.textScale}`}
    fallback={error => <NeedsFixture entry={entry} variant={variant.label} message={error.message} />}>
    <View style={styles.card} testID={`gallery-ok:${entry.id}`}>
      <Text variant="detail" muted numberOfLines={2}>{variant.label}</Text>
      <View testID={fixture?.empty ? 'gallery-stage-empty' : 'gallery-stage'}
        style={[media ? styles.mediaStage : styles.stage(settings.surface), fixture?.height ? { height: fixture.height } : null]}>
        <InteractionStateOverride state={forcedInteraction(settings.state)}>
          {fixture?.render ? fixture.render(Rendered, variant.props) : <Rendered {...variant.props} />}
        </InteractionStateOverride>
      </View>
    </View>
  </RenderBoundary>;
}

export function ComponentSection({ entry }: { readonly entry: CatalogEntry }) {
  const fixture = entry.component ? fixtureFor(entry.name) : undefined;
  const { variants, total } = variantsFor(entry.props, fixture);
  const generated = variants.length - (fixture?.variants?.length ?? 0);
  return <View style={styles.section} testID="gallery-component">
    <View style={styles.heading}>
      <Text variant="listTitle">{entry.name}</Text>
      <Text variant="detail" muted selectable>{entry.module}</Text>
      {entry.interaction ? <Badge variant="label" size="compact" label={interactionLabel[entry.interaction]} /> : null}
      {entry.component ? <Text variant="detail" muted>
        {total > generated ? `${generated} of ${total} combinations` : `${variants.length} variants`}
      </Text> : null}
    </View>
    <View style={styles.grid}>
      {entry.problem || !entry.component
        ? <NeedsFixture entry={entry} message={entry.problem ?? 'Not renderable.'} />
        : variants.map(variant => <VariantCard key={variant.key} entry={entry} variant={variant} fixture={fixture} />)}
    </View>
  </View>;
}

const stageRoles = ['page', 'pane', 'bar'] as const;

const styles = StyleSheet.create(theme => ({
  section: { gap: theme.spacing.small, paddingVertical: theme.spacing.medium,
    ...divider(theme, 'top') },
  heading: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small },
  grid: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small },
  card: { width: 280, maxWidth: '100%', gap: theme.spacing.tiny },
  stage: (stage: 0 | 1 | 2) => ({
    minHeight: 64, padding: theme.spacing.compact, overflow: 'hidden', justifyContent: 'center',
    // Each stage is outlined like an inset and filled with the material a component may sit on.
    ...surface(theme, 'inset'), ...surface(theme, stageRoles[stage], { outline: false }),
  }),
  mediaStage: { minHeight: 64, padding: theme.spacing.compact, overflow: 'hidden', justifyContent: 'center',
    ...surface(theme, 'inset'), ...surface(theme, 'stage', { outline: false }) },
  failure: { width: 280, maxWidth: '100%', gap: theme.spacing.tiny, padding: theme.spacing.compact,
    ...pill(theme, { tone: 'negative' }) },
}));
