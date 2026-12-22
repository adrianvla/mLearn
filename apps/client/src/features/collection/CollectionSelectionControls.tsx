import { useRef, useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { PluginSummary } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Row, Stack } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import type { useCollectionSelection } from './useCollectionSelection';
import type { CollectionBulkActions } from './useCollectionBulkActions';
import { CollectionBulkBar, CollectionBulkStatus } from './CollectionBulkActions';

type SelectionState = ReturnType<typeof useCollectionSelection>;

/** Turns selection on and off; it keeps its place in the screen header while the selection bar comes and goes. */
export function CollectionSelectionToggle({ state }: { readonly state: SelectionState }) {
  return <Button label={state.enabled ? 'Done' : state.count ? `${state.count} selected` : 'Select items'}
    accessibilityLabel={state.enabled ? 'Close selection controls' : undefined}
    variant="secondary" size="compact" disabled={state.pending}
    accessibilityState={{ expanded: state.enabled }}
    onPress={() => state.setEnabled(!state.enabled)} />;
}

/**
 * The selection bar: count, language, bulk actions and the screen's own selection
 * actions (children). It lives in the screen header, so it stays in view while the
 * list scrolls, and a pending update changes its count in place instead of adding rows.
 */
export function CollectionSelectionBar({ state, bulk, count, ready, surface, scope, packages, children }: {
  readonly state: SelectionState;
  readonly bulk: CollectionBulkActions;
  readonly count: number;
  readonly ready: boolean;
  readonly surface: 'knowledge' | 'material';
  /** The language the screen's own picker shows (null: all languages). */
  readonly scope: string | null;
  readonly packages: readonly PluginSummary[];
  readonly children?: ReactNode;
}) {
  const [savedOpen, setSavedOpen] = useState(false);
  const actions = useRef<View>(null);
  const retained = state.retained.filter(value => surface === 'knowledge'
    ? value.materialCount === 0 : value.targetCount === 0);
  const language = (id: string | null) => id === null ? 'All languages'
    : packages.find(value => value.id === id)?.displayName ?? id;
  return <View style={styles.bar}>
    <Text variant="caption" accessibilityLiveRegion="polite">{state.pending ? 'Updating…' : `${state.count} selected`}</Text>
    {/* The selection's language is named only when it differs from the language picker beside the list. */}
    {state.selection && state.selection.packageId !== scope
      ? <Text variant="caption" muted>{language(state.selection.packageId)}</Text> : null}
    <CollectionBulkBar bulk={bulk} surface={surface} menuRef={actions} additionalActions={[
      { id: 'matching', label: `Select all ${count.toLocaleString()} matching`, disabled: !ready || count === 0 || state.blocked, onPress: state.matching },
      { id: 'clear', label: 'Clear selection', disabled: !state.selection || state.blocked, onPress: () => void state.clear() },
      { id: 'saved', label: 'Saved selections', disabled: state.pending || !retained.length, onPress: () => setSavedOpen(true) },
      { id: 'refresh-selection', label: 'Refresh selections', disabled: state.pending, onPress: () => void state.refresh() },
    ]} />
    {children}
    <Dialog open={savedOpen && state.enabled} onOpenChange={setSavedOpen} title="Saved selections"
      focusTarget={() => actions.current}>
      <Select label="Retained selection" size="compact"
        value={state.selection?.id ?? ''} disabled={state.pending}
        options={[{ value: '', label: 'No selection' }, ...retained.map((value, index) => ({
          value: value.id,
          label: `${index + 1}: ${value.targetCount + value.materialCount} items · ${language(value.packageId)}`,
        }))]} onValueChange={id => { state.choose(id); setSavedOpen(false); }} />
    </Dialog>
  </View>;
}

/** Selection failures and bulk change results, shown with the collection below the bar. */
export function CollectionSelectionStatus({ state, bulk }: {
  readonly state: SelectionState;
  readonly bulk: CollectionBulkActions;
}) {
  if (!state.enabled) return null;
  const retry = state.attempt && !state.pending ? <Button label="Retry selection" variant="secondary"
    size="compact" onPress={state.retry} /> : null;
  return <Stack>
    {state.error ? <FailureNotice message={state.error.message} detail={state.error.detail}>{retry}</FailureNotice>
      : retry ? <Row>{retry}</Row> : null}
    <CollectionBulkStatus bulk={bulk} />
  </Stack>;
}

const styles = StyleSheet.create(theme => ({
  bar: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.compact, maxWidth: '100%' },
}));
