import { useRef, useState } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ReviewGrade, AskedPart } from '@mlearn/contracts';
import { Key } from '@mlearn/ui/key';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { initialRating, rateAll, ratePart, ratingActions, ratingGrade, ratingKey, tabletWidth, type RatingState } from './rating';
import { useReviewKeys } from './useReviewKeys';
import { text } from '@mlearn/texts';
import { divider } from '@mlearn/ui/surface';

/** One compatible physical attempt, with explicit exceptions and untested rows. */
export function RatingMatrix({ parts, disabled, onSubmit }: {
  readonly parts: readonly AskedPart[];
  readonly disabled: boolean;
  readonly onSubmit: (grades: ReviewGrade[]) => void;
}) {
  const wide = useWindowDimensions().width >= tabletWidth;
  // One part has nothing to adjust: its grade is the whole answer.
  const adjustable = parts.length > 1;
  const [state, setState] = useState(() => initialRating());
  const [workedOut, setWorkedOut] = useState(false);
  const current = useRef(state);
  const submitted = useRef(false);
  function update(next: RatingState) { current.current = next; setState(next); }
  function submit(grades: ReviewGrade[]) {
    if (disabled || submitted.current || parts.length === 0) return;
    submitted.current = true;
    onSubmit(grades);
  }
  function apply(result: ReturnType<typeof ratingKey>) {
    update(result.state);
    if (result.grades) submit(result.grades);
    return result.handled;
  }
  useReviewKeys(!disabled, (key, at, alt) => apply(ratingKey(parts, current.current, key, at, alt || workedOut)));
  const way = workedOut ? 'worked_out' : 'remembered';
  return <View style={styles.matrix} testID="review-rating">
    <Text variant="groupTitle">{text('review.rate')}</Text>
    <View style={styles.columns(wide)}>
      {ratingActions.map(action => <View key={action.key} style={styles.column}>
        <Button label={action.label} accessibilityLabel={state.expanded ? text('review.gradeAll', { grade: action.label }) : undefined} tone={action.tone} variant="pill" size={wide ? 'large' : 'column'} disabled={disabled}
          onPress={() => submit(rateAll(parts, current.current, action, way))} />
      </View>)}
    </View>
    {state.expanded ? <>
      {state.pending ? <Text variant="caption" accessibilityLiveRegion="polite">{text('review.chord', { key: state.pending.key })}</Text> : null}
      {parts.map(part => <View key={part.id} style={styles.part}>
        <View style={styles.targetHeader}>
          <View style={styles.partLabel}><Text variant="caption">{part.label}</Text>
            {part.mnemonic ? <Key label={part.mnemonic.toUpperCase()} /> : null}</View>
          <Button label={text('review.skipPart')} variant="quiet" size="compact" disabled={disabled}
            accessibilityLabel={text('review.gradePart', { part: part.label, grade: text('review.skipPart') })} accessibilityState={{ selected: state.drafts[part.id]?.quality === null }}
            onPress={() => apply(ratePart(parts, current.current, { partId: part.id, quality: null, way, easy: false }))} />
        </View>
        <View style={styles.columns(wide)}>
          {ratingActions.map(action => {
            const grade = state.drafts[part.id];
            const selected = grade?.quality === action.quality && grade.easy === action.easy;
            return <View key={action.key} style={styles.column}><Button label={action.label} tone={action.tone} variant="pill" size="column"
              accessibilityLabel={text('review.gradePart', { part: part.label, grade: action.label })} disabled={disabled}
              accessibilityState={{ selected }}
              onPress={() => apply(ratePart(parts, current.current, ratingGrade(part.id, action, way)))} /></View>;
          })}
        </View>
      </View>)}
    </> : null}
    <Row>{adjustable ? <Button label={state.expanded ? text('review.closeAdjust') : text('review.adjust')} variant="quiet"
      accessibilityState={{ expanded: state.expanded }} disabled={disabled}
      onPress={() => update({ ...current.current, expanded: !current.current.expanded, pending: null })} /> : null}
      <Button label={text('review.workedOut')} variant="quiet" disabled={disabled}
        accessibilityState={{ selected: workedOut }} onPress={() => setWorkedOut(value => !value)} />
    </Row>
  </View>;
}
const styles = StyleSheet.create(theme => ({
  matrix: { gap: theme.spacing.small, width: '100%', minWidth: 0 },
  // The grades and every row of the matrix stand in the same equal columns, however wide a word is.
  columns: (wide: boolean) => ({ flexDirection: 'row', gap: wide ? theme.spacing.small : theme.spacing.tiny, alignItems: 'stretch' }),
  targetHeader: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: theme.spacing.small },
  partLabel: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.tiny, flexShrink: 1, minWidth: 0 },
  column: { flex: 1, minWidth: 0 },
  part: { gap: theme.spacing.small, paddingTop: theme.spacing.small, ...divider(theme, 'top') },
}));
