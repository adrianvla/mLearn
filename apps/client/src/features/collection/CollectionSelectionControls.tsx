import { useRef, useState, type ReactNode } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { PackageSummary } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Said } from '@mlearn/texts';
import { languageName, type LanguageName } from '../linguistic';
import type { useCollectionSelection } from './useCollectionSelection';
import type { CollectionBulkActions } from './useCollectionBulkActions';
import { CollectionBulkBar, CollectionBulkConfirmation, CollectionBulkStatus } from './CollectionBulkActions';

type SelectionState = ReturnType<typeof useCollectionSelection>;

/** Turns selection on and off; it keeps its place in the screen header while the selection bar comes and goes. */
export function CollectionSelectionToggle({ state }: { readonly state: SelectionState }) {
  return <Button label={state.enabled ? text('action.done') : state.count ? text('selection.count', { count: state.count }) : text('selection.start')}
    accessibilityLabel={state.enabled ? text('selection.close') : undefined}
    variant="secondary" size="compact" disabled={state.pending}
    accessibilityState={{ expanded: state.enabled }}
    onPress={() => state.setEnabled(!state.enabled)} />;
}

/**
 * The selection bar: count, language, bulk actions and the screen's own selection
 * actions (children). It lives in the screen header, so it stays in view while the
 * list scrolls: a pending update and a failed change with its Retry take the count's place.
 */
export function CollectionSelectionBar({ state, bulk, count, ready, list, scope, packages, children }: {
  readonly state: SelectionState;
  readonly bulk: CollectionBulkActions;
  readonly count: number;
  readonly ready: boolean;
  readonly list: 'knowledge' | 'material';
  /** The language the screen's own picker shows (null: all languages). */
  readonly scope: string | null;
  readonly packages: readonly PackageSummary[];
  readonly children?: ReactNode;
}) {
  const [savedOpen, setSavedOpen] = useState(false);
  const actions = useRef<View>(null);
  const retained = state.retained.filter(value => list === 'knowledge'
    ? value.materialCount === 0 : value.itemCount === 0);
  const language = (id: string | null): LanguageName<Said> => id === null ? { label: text('language.all'), quotes: null }
    : languageName(packages.find(value => value.id === id), id);
  const elsewhere = state.selection && state.selection.packageId !== scope ? language(state.selection.packageId) : null;
  const retry = state.attempt && !state.pending ? <Button label={text('action.retry')} accessibilityLabel={text('selection.retry')} variant="secondary"
    size="compact" onPress={state.retry} /> : null;
  // Trying again cannot help while the list of saved selections is full: one of them has to go first.
  const recovery = state.error?.full && !state.pending ? <Button label={text('action.show')} accessibilityLabel={text('selection.showSaved')} variant="secondary"
    size="compact" onPress={() => setSavedOpen(true)} /> : retry;
  // A phone has room for the sentence, its Retry and the menu on one line, so the list keeps its place.
  const narrow = useWindowDimensions().width < 700;
  // The dialogs stay outside the wrapping row: even closed, each would take a gap in it.
  return <View><View style={styles.bar}>
    {state.error ? <FailureNotice size="bar" message={state.error.message} detail={narrow ? null : state.error.detail}>{recovery}</FailureNotice> : <>
      <Text variant="caption" accessibilityLiveRegion="polite">{state.pending ? text('state.updating') : text('selection.count', { count: state.count })}</Text>
      {state.hidden ? <Text variant="caption" muted>{text('selection.hidden', { count: state.hidden })}</Text> : null}
      {retry}
    </>}
    {/* The selection's language is named only when it differs from the language picker beside the list. */}
    {elsewhere ? <Text variant="caption" muted quotes={elsewhere.quotes}>{elsewhere.label}</Text> : null}
    <CollectionBulkBar bulk={bulk} list={list} retrying={retry !== null} menuRef={actions} additionalActions={[
      { id: 'matching', label: text('selection.allMatching', { count }), disabled: !ready || count === 0 || state.blocked, onPress: state.matching },
      { id: 'clear', label: text('selection.clear'), disabled: !state.selection || state.blocked, onPress: () => void state.clear() },
      { id: 'saved', label: text('selection.saved'), disabled: state.pending || !retained.length, onPress: () => setSavedOpen(true) },
      { id: 'refresh-selection', label: text('selection.refresh'), disabled: state.pending, onPress: () => void state.refresh() },
    ]} />
    {children}
    </View>
    <CollectionBulkConfirmation bulk={bulk} />
    <Dialog open={savedOpen && state.enabled} onOpenChange={setSavedOpen} title={text('selection.saved')}
      focusTarget={() => actions.current}>
      <Select label={text('selection.retained')} size="compact"
        value={state.selection?.id ?? ''} disabled={state.pending}
        options={[{ value: '', label: text('selection.none') }, ...retained.map((value, index) => {
          const { label, quotes } = language(value.packageId);
          return { value: value.id, quotes, label: text('selection.savedOne', { number: index + 1, count: value.itemCount + value.materialCount, language: label }) };
        })]} onValueChange={id => { state.choose(id); setSavedOpen(false); }} />
    </Dialog>
  </View>;
}

/** Bulk change results, shown with the collection below the bar. */
export function CollectionSelectionStatus({ state, bulk }: {
  readonly state: SelectionState;
  readonly bulk: CollectionBulkActions;
}) {
  return state.enabled ? <CollectionBulkStatus bulk={bulk} /> : null;
}

const styles = StyleSheet.create(theme => ({
  bar: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.compact, maxWidth: '100%' },
}));
