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

/** One place that holds a card of a word: mLearn itself, or a connected store. */
export type SavedCard = { readonly materialId: string; readonly storage: ExternalStorageRef | null };
export const sameCard = (a: SavedCard | null, b: SavedCard) => a !== null
  && a.materialId === b.materialId && a.storage?.providerId === b.storage?.providerId;

/** What a connected store said about the card when it was last reviewed there. mLearn itself plans no dates. */
function scheduling(last: ImportedReview | undefined): Fact[] {
  return last ? [
    { label: text('card.lastReview'), value: text('time.date', { at: last.answeredAtMs }) },
    ...last.intervalDays > 0 ? [{ label: text('card.interval'), value: text('time.daysShort', { days: last.intervalDays }), testID: 'card-interval' }] : [],
  ] : [];
}

export function CardPanel({ client, card, disabled, onOpen }: {
  readonly client: RuntimeClient;
  readonly card: SavedCard;
  readonly disabled: boolean;
  readonly onOpen: (materialId: string) => void;
}) {
  const [shown, setShown] = useState<{ readonly content: MaterialContent; readonly facts: readonly Fact[] } | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let active = true;
    setShown(null); setError(null);
    Promise.all([client.material(card.materialId), card.storage ? client.materialOrigins(card.materialId) : []]).then(([material, origins]) => {
      const last = origins.find(origin => origin.format === card.storage?.providerId)?.reviews[0];
      if (active) setShown({ content: material.content, facts: material.excluded ? [] : scheduling(last) });
    }, (cause: unknown) => { if (active) setError(failure(cause, text('card.lost'))); });
    return () => { active = false; };
  }, [client, card, reload]);
  return <View style={styles.panel} testID="inspector-card">
    {error ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
      <Button label={text('action.retry')} size="compact" variant="media" onPress={() => setReload(value => value + 1)} />
    </FailureNotice> : null}
    {shown ? <>
      <View style={styles.word}><View style={styles.facts}><Facts tone="media" facts={[
        { label: text('card.word'), value: shown.content.phrase, writing: true, testID: 'card-word' },
        ...shown.content.sound && shown.content.sound !== shown.content.phrase ? [{ label: text('card.reading'), value: shown.content.sound, writing: true, testID: 'card-reading' }] : [],
        ...shown.content.meaning ? [{ label: text('knowledge.meaning'), value: meaningLine(shown.content.meaning), testID: 'card-meaning' }] : [],
      ]} /></View>
      {card.storage ? null : <Button label={text('action.open')} accessibilityLabel={text('material.openSaved', { word: shown.content.phrase })} size="compact" variant="media"
        disabled={disabled} onPress={() => onOpen(card.materialId)} />}</View>
      {card.storage && shown.facts.length ? <View style={styles.scheduling}>
        <Text tone="media" muted variant="detail">{text('card.scheduleOf', { place: card.storage.label })}</Text>
        <Facts tone="media" facts={shown.facts} />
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
