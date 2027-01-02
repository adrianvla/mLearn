import { useState, type PropsWithChildren } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { MixUpAnswer, MixUpGuess, MixUpQuestion, TypedGuess, WritingTag } from '@mlearn/contracts';
import { quote, text as phrase } from '@mlearn/texts';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { keyCapWidth } from './rating';
import { useReviewKeys } from './useReviewKeys';

type Answer = (answer: MixUpAnswer) => void;
const escape = phrase('key.escape');
/** What tells a word from another one that is written the same. */
const detailOf = ({ sound, meaning }: MixUpGuess) => [sound, meaning].filter(Boolean).join(' · ');

function Guesses({ guesses, writing, disabled, onAnswer, children }: PropsWithChildren<{
  readonly guesses: readonly MixUpGuess[]; readonly writing: WritingTag | undefined; readonly disabled: boolean; readonly onAnswer: Answer;
}>) {
  const showsKeys = useWindowDimensions().width >= keyCapWidth;
  return <View style={styles.guesses}>
    {guesses.map((guess, at) => <View key={guess.link} style={styles.guess}>
      <Button label={guess.shown} writing={writing} shortcut={showsKeys ? String(at + 1) : undefined} variant="secondary" disabled={disabled}
        onPress={() => onAnswer({ kind: 'guess', link: guess.link })} />
      {detailOf(guess) ? <Text variant="caption" muted align="center" numberOfLines={2}>{detailOf(guess)}</Text> : null}
    </View>)}
    {children}
  </View>;
}

/** What a typed text was taken for, or could be. It is saved already, so nothing here has to be answered. */
function Typed({ typed, writing, disabled, onAnswer }: {
  readonly typed: TypedGuess; readonly writing: WritingTag | undefined; readonly disabled: boolean; readonly onAnswer: Answer;
}) {
  const showsKeys = useWindowDimensions().width >= keyCapWidth;
  const inWriting = (value: string) => quote(value, writing ?? null);
  const written = inWriting(typed.text);
  switch (typed.kind) {
    case 'taken': return <>
      <Text variant="groupTitle">{typed.text === typed.guess.shown ? phrase('review.typed.takenSame', { word: written })
        : phrase('review.typed.taken', { text: written, word: inWriting(typed.guess.shown) })}</Text>
      {detailOf(typed.guess) ? <Text variant="caption" muted numberOfLines={3}>{detailOf(typed.guess)}</Text> : null}
      <Row>
        <Button label={phrase('review.typed.next')} size="compact" shortcut={showsKeys ? phrase('key.enter') : undefined} disabled={disabled} onPress={() => onAnswer({ kind: 'skip' })} />
        <Button label={phrase('review.typed.undo')} variant="secondary" size="compact" disabled={disabled} onPress={() => onAnswer({ kind: 'as_written' })} />
      </Row>
    </>;
    case 'offered': return <>
      <Text variant="groupTitle">{phrase('review.typed.offered', { text: written, count: typed.guesses.length })}</Text>
      <Guesses guesses={typed.guesses} writing={writing} disabled={disabled} onAnswer={onAnswer}>
        <View style={styles.guess}>
          <Button label={phrase('review.typed.asWritten')} shortcut={showsKeys ? escape : undefined} variant="secondary" disabled={disabled}
            onPress={() => onAnswer({ kind: 'as_written' })} />
        </View>
      </Guesses>
    </>;
  }
}

/** What a missed part was taken for. It stands where the ratings stood, and any way on is one press. `children` say what
 * became of the answer, below the actions that gave it. */
export function MixUp({ question: { guesses, writing, takesText, typed }, disabled, onAnswer, children }: PropsWithChildren<{
  readonly question: MixUpQuestion;
  readonly disabled: boolean;
  readonly onAnswer: Answer;
}>) {
  const [text, setText] = useState('');
  const showsKeys = useWindowDimensions().width >= keyCapWidth;
  const other = text.trim();
  const skip = () => onAnswer({ kind: 'skip' });
  const say = () => { if (other && !disabled) onAnswer({ kind: 'text', text: other }); };
  const offered = typed ? typed.kind === 'offered' ? typed.guesses : [] : guesses;
  useReviewKeys(!disabled, key => {
    const guess = offered[Number(key) - 1];
    if (guess) onAnswer({ kind: 'guess', link: guess.link });
    else if (key === 'Escape') onAnswer({ kind: typed ? 'as_written' : 'skip' });
    else if (key === 'Enter' && typed?.kind === 'taken') skip();
    else return false;
    return true;
  });
  return <View style={styles.question} testID="review-mix-up">
    {typed ? <Typed typed={typed} writing={writing} disabled={disabled} onAnswer={onAnswer} /> : <>
      <Text variant="groupTitle">{phrase('review.mixUp.question')}</Text>
      <Guesses guesses={guesses} writing={writing} disabled={disabled} onAnswer={onAnswer} />
      {takesText ? <TextField label={phrase('review.mixUp.other')} value={text} writing={writing} onChangeText={setText} editable={!disabled} maxLength={128}
        onSubmitEditing={say} onKeyPress={event => { if (event.nativeEvent.key === 'Escape' && !disabled) skip(); }} /> : null}
      <Row>
        {other ? <Button label={phrase('review.mixUp.save')} size="compact" disabled={disabled} onPress={say} /> : null}
        <Button label={phrase('review.mixUp.skip')} shortcut={showsKeys ? escape : undefined} variant="quiet" size="compact" disabled={disabled} onPress={skip} />
      </Row>
    </>}
    {children}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  question: { gap: theme.spacing.small, width: '100%', minWidth: 0 },
  guesses: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small, alignItems: 'stretch' },
  guess: { flexGrow: 1, flexBasis: '45%', minWidth: 120, gap: theme.spacing.tiny },
}));
