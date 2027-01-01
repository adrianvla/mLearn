import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExternalStorageRef, ImportedReview, MaterialContent } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Facts, type Fact } from '@mlearn/ui/layout';
import { divider } from '@mlearn/ui/surface';
import { Text } from '@mlearn/ui/text';
import { text } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import { meaningLine } from '../linguistic';

/** One place where a word is saved: mLearn itself, or a connected store. */
export type SavedPlace = { readonly materialId: string; readonly storage: ExternalStorageRef | null };
export const samePlace = (a: SavedPlace | null, b: SavedPlace) => a !== null
  && a.materialId === b.materialId && a.storage?.providerId === b.storage?.providerId;

/** What a connected store said about its card when it was last reviewed there. mLearn itself plans no dates. */
function scheduling(last: ImportedReview | undefined): Fact[] {
  return last ? [
    { label: text('card.lastReview'), value: text('time.date', { at: last.answeredAtMs }) },
    ...last.intervalDays > 0 ? [{ label: text('card.interval'), value: text('time.daysShort', { days: last.intervalDays }), testID: 'card-interval' }] : [],
  ] : [];
}

export function SavedPanel({ client, place, disabled, onOpen }: {
  readonly client: RuntimeClient;
  readonly place: SavedPlace;
  readonly disabled: boolean;
  readonly onOpen: (materialId: string) => void;
}) {
  const [shown, setShown] = useState<{ readonly content: MaterialContent; readonly facts: readonly Fact[] } | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let active = true;
    setShown(null); setError(null);
    Promise.all([client.material(place.materialId), place.storage ? client.materialOrigins(place.materialId) : []]).then(([material, origins]) => {
      const last = origins.find(origin => origin.format === place.storage?.providerId)?.reviews[0];
      if (active) setShown({ content: material.content, facts: material.excluded ? [] : scheduling(last) });
    }, (cause: unknown) => { if (active) setError(failure(cause, text('card.lost'))); });
    return () => { active = false; };
  }, [client, place, reload]);
  return <View style={styles.panel} testID="inspector-saved">
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label={text('action.retry')} size="compact" variant="secondary" onPress={() => setReload(value => value + 1)} />
    </FailureNotice> : null}
    {shown ? <>
      <View style={styles.word}><View style={styles.facts}><Facts facts={[
        { label: text('card.word'), value: shown.content.phrase, writing: true, testID: 'card-word' },
        ...shown.content.sound && shown.content.sound !== shown.content.phrase ? [{ label: text('card.reading'), value: shown.content.sound, writing: true, testID: 'card-reading' }] : [],
        ...shown.content.meaning ? [{ label: text('knowledge.meaning'), value: meaningLine(shown.content.meaning), testID: 'card-meaning' }] : [],
      ]} /></View>
      {place.storage ? null : <Button label={text('action.open')} accessibilityLabel={text('material.openSaved', { word: shown.content.phrase })} size="compact" variant="secondary"
        disabled={disabled} onPress={() => onOpen(place.materialId)} />}</View>
      {place.storage && shown.facts.length ? <View style={styles.scheduling}>
        <Text muted variant="detail">{text('card.scheduleOf', { place: place.storage.label })}</Text>
        <Facts facts={shown.facts} />
      </View> : null}
    </> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  panel: { gap: theme.spacing.small },
  word: { flexDirection: 'row', alignItems: 'flex-start', gap: theme.spacing.small },
  facts: { flex: 1, minWidth: 0 },
  scheduling: { gap: theme.spacing.tiny, paddingTop: theme.spacing.small, ...divider(theme, 'top', 'media') },
}));
