import { useRef, useState } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ReviewGrade, AskedPart, Way } from '@mlearn/contracts';
import { Key } from '@mlearn/ui/key';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { chosen, initialRating, isChosen, rateAll, ratePart, ratingActions, ratingGrade, ratingKey, tabletWidth, toggled, type RatingState } from './rating';
import { useReviewKeys } from './useReviewKeys';
import { text } from '@mlearn/texts';
import { divider } from '@mlearn/ui/surface';

/** What follows an answer that mLearn checked. Its grade is known, and only the learner can say that she worked it out. */
export function AfterCheck({ disabled, onNext }: { readonly disabled: boolean; readonly onNext: (way: Way) => void }) {
  const [workedOut, setWorkedOut] = useState(false);
  const next = (alt = false) => onNext(alt || workedOut ? 'worked_out' : 'remembered');
  useReviewKeys(!disabled, (key, _at, alt) => { if (key !== 'Enter' && key !== ' ') return false; next(alt); return true; });
  return <View style={styles.matrix} testID="review-checked">
    <Button label={text('review.nextItem')} disabled={disabled} onPress={() => next()} />
    <Row><Button label={text('review.workedOut')} variant="quiet" disabled={disabled}
      accessibilityState={{ selected: workedOut }} onPress={() => setWorkedOut(value => !value)} /></Row>
  </View>;
}

/** One compatible physical attempt, with explicit exceptions and untested rows. */
export function RatingMatrix({ parts, kept, disabled, onSubmit }: {
  readonly parts: readonly AskedPart[];
  /** While an answer is corrected: what it counts as until then. */
  readonly kept?: readonly ReviewGrade[] | undefined;
  readonly disabled: boolean;
  readonly onSubmit: (grades: ReviewGrade[]) => void;
}) {
  const wide = useWindowDimensions().width >= tabletWidth;
  // One part has nothing to adjust: its grade is the whole answer.
  const adjustable = parts.length > 1;
  const [state, setState] = useState(() => initialRating(false, kept));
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
            accessibilityLabel={text('review.gradePart', { part: part.label, grade: text('review.skipPart') })} accessibilityState={{ selected: chosen(state, part.id)?.quality === null }}
            onPress={() => apply(ratePart(parts, current.current, { partId: part.id, quality: null, way, easy: false }))} />
        </View>
        <View style={styles.columns(wide)}>
          {ratingActions.map(action => {
            const selected = isChosen(state, part.id, action);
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
      onPress={() => update(toggled(current.current))} /> : null}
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
