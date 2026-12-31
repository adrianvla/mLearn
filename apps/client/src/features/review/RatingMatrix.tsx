import { useRef, useState } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ReviewGrade, ReviewTarget } from '@mlearn/contracts';
import { Key } from '@mlearn/ui/key';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { initialRating, rateAll, rateTarget, ratingActions, ratingGrade, ratingKey, tabletWidth, type RatingState } from './rating';
import { useReviewKeys } from './useReviewKeys';
import { divider } from '@mlearn/ui/surface';

/** One compatible physical attempt, with explicit exceptions and untested rows. */
export function RatingMatrix({ targets, disabled, focused = false, onSubmit }: {
  readonly targets: readonly ReviewTarget[];
  readonly disabled: boolean;
  readonly focused?: boolean;
  readonly onSubmit: (grades: ReviewGrade[]) => void;
}) {
  const wide = useWindowDimensions().width >= tabletWidth;
  // One target has nothing to adjust: its grade is the whole answer.
  const adjustable = targets.length > 1;
  const [state, setState] = useState(() => initialRating(focused && adjustable));
  const [workedOut, setWorkedOut] = useState(false);
  const current = useRef(state);
  const submitted = useRef(false);
  function update(next: RatingState) { current.current = next; setState(next); }
  function submit(grades: ReviewGrade[]) {
    if (disabled || submitted.current || targets.length === 0) return;
    submitted.current = true;
    onSubmit(grades);
  }
  function apply(result: ReturnType<typeof ratingKey>) {
    update(result.state);
    if (result.grades) submit(result.grades);
    return result.handled;
  }
  useReviewKeys(!disabled, (key, at, alt) => apply(ratingKey(targets, current.current, key, at, alt || workedOut)));
  const method = workedOut ? 'worked_out' : 'remembered';
  return <View style={styles.matrix} testID="review-rating">
    <Text variant="groupTitle">How did you recall it?</Text>
    <View style={styles.columns(wide)}>
      {ratingActions.map(action => <View key={action.key} style={styles.column}>
        <Button label={action.label} accessibilityLabel={state.expanded ? `All ${action.label}` : undefined} tone={action.tone} variant="pill" size={wide ? 'large' : 'column'} disabled={disabled}
          onPress={() => submit(rateAll(targets, current.current, action, method))} />
      </View>)}
    </View>
    {state.expanded ? <>
      {state.pending ? <Text variant="caption" accessibilityLiveRegion="polite">{`Rating ${state.pending.key}: choose a row or repeat for All`}</Text> : null}
      {targets.map(target => <View key={target.id} style={styles.target}>
        <View style={styles.targetHeader}>
          <View style={styles.targetLabel}><Text variant="caption">{target.label}</Text>
            {target.mnemonic ? <Key label={target.mnemonic.toUpperCase()} /> : null}</View>
          <Button label="Untested" variant="quiet" size="compact" disabled={disabled}
            accessibilityLabel={`${target.label}: Untested`} accessibilityState={{ selected: state.drafts[target.id]?.quality === null }}
            onPress={() => apply(rateTarget(targets, current.current, { targetId: target.id, quality: null, method, easy: false }))} />
        </View>
        <View style={styles.columns(wide)}>
          {ratingActions.map(action => {
            const grade = state.drafts[target.id];
            const selected = grade?.quality === action.quality && grade.easy === action.easy;
            return <View key={action.key} style={styles.column}><Button label={action.label} tone={action.tone} variant="pill" size="column"
              accessibilityLabel={`${target.label}: ${action.label}`} disabled={disabled}
              accessibilityState={{ selected }}
              onPress={() => apply(rateTarget(targets, current.current, ratingGrade(target.id, action, method)))} /></View>;
          })}
        </View>
      </View>)}
    </> : null}
    <Row>{adjustable ? <Button label={state.expanded ? 'Close Adjust' : 'Adjust'} variant="quiet"
      accessibilityState={{ expanded: state.expanded }} disabled={disabled}
      onPress={() => update({ ...current.current, expanded: !current.current.expanded, pending: null })} /> : null}
      <Button label="Worked out" variant="quiet" disabled={disabled}
        accessibilityState={{ selected: workedOut }} onPress={() => setWorkedOut(value => !value)} />
    </Row>
  </View>;
}
const styles = StyleSheet.create(theme => ({
  matrix: { gap: theme.spacing.small, width: '100%', minWidth: 0 },
  // The grades and every row of the matrix stand in the same equal columns, however wide a word is.
  columns: (wide: boolean) => ({ flexDirection: 'row', gap: wide ? theme.spacing.small : theme.spacing.tiny, alignItems: 'stretch' }),
  targetHeader: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: theme.spacing.small },
  targetLabel: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.tiny, flexShrink: 1, minWidth: 0 },
  column: { flex: 1, minWidth: 0 },
  target: { gap: theme.spacing.small, paddingTop: theme.spacing.small, ...divider(theme, 'top') },
}));
