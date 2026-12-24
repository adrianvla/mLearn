import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExternalStorageRef, ImportedReview, MaterialContent, ReviewSchedule } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Facts, type Fact } from '@mlearn/ui/layout';
import { divider } from '@mlearn/ui/surface';
import { Text } from '@mlearn/ui/text';
import { failure, type Failure } from '../failure';
import { meaningLine } from '../linguistic';

/** One place that holds a card of a word: mLearn itself, or a connected store. */
export type SavedCard = { readonly materialId: string; readonly schedule?: ReviewSchedule; readonly storage: ExternalStorageRef | null };
export const sameCard = (a: SavedCard | null, b: SavedCard) => a !== null
  && a.materialId === b.materialId && a.storage?.providerId === b.storage?.providerId;

function span(seconds: number) {
  const minutes = Math.ceil(seconds / 60);
  return minutes < 60 ? `${minutes}m` : minutes < 48 * 60 ? `${Math.round(minutes / 60)}h` : `${Math.round(minutes / 1440)}d`;
}

/** What mLearn knows about when the card comes again. It asks a card nobody has answered yet right away; about a
 * connected store it knows only the reviews that came from there. */
function scheduling(card: SavedCard, last: ImportedReview | undefined): Fact[] {
  if (card.storage) return last ? [
    { label: 'Last review', value: new Date(last.answeredAtMs).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) },
    ...last.intervalDays > 0 ? [{ label: 'Interval', value: `${last.intervalDays}d`, testID: 'card-interval' }] : [],
  ] : [];
  const wait = card.schedule ? card.schedule.dueAt - Date.now() / 1000 : 0;
  return [{ label: 'Due', value: wait > 0 ? span(wait) : 'now', testID: 'card-due' },
    ...card.schedule ? [{ label: 'Interval', value: span(card.schedule.intervalSeconds), testID: 'card-interval' }] : []];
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
      if (active) setShown({ content: material.content, facts: material.excluded ? [] : scheduling(card, last) });
    }, (cause: unknown) => { if (active) setError(failure(cause, 'This card couldn’t be loaded.')); });
    return () => { active = false; };
  }, [client, card, reload]);
  return <View style={styles.panel} testID="inspector-card">
    {error ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
      <Button label="Retry" accessibilityLabel="Retry card" size="compact" variant="media" onPress={() => setReload(value => value + 1)} />
    </FailureNotice> : null}
    {shown ? <>
      <View style={styles.word}><View style={styles.facts}><Facts tone="media" facts={[
        { label: 'Word', value: shown.content.phrase, testID: 'card-word' },
        ...shown.content.sound && shown.content.sound !== shown.content.phrase ? [{ label: 'Reading', value: shown.content.sound, testID: 'card-reading' }] : [],
        ...shown.content.meaning ? [{ label: 'Meaning', value: meaningLine(shown.content.meaning), testID: 'card-meaning' }] : [],
      ]} /></View>
      {card.storage ? null : <Button label="Open" accessibilityLabel={`Open saved ${shown.content.phrase}`} size="compact" variant="media"
        disabled={disabled} onPress={() => onOpen(card.materialId)} />}</View>
      {shown.facts.length ? <View style={styles.scheduling}>
        <Text tone="media" muted variant="detail">Card scheduling</Text>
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
