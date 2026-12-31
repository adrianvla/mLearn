import { useState, type PropsWithChildren } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { MixUpAnswer, MixUpQuestion } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { keyCapWidth } from './rating';
import { useReviewKeys } from './useReviewKeys';

/** What a missed part was taken for. It stands where the ratings stood, and any way on is one press. `children` say what
 * became of the answer, below the actions that gave it. */
export function MixUp({ question: { guesses, writing }, disabled, onAnswer, children }: PropsWithChildren<{
  readonly question: MixUpQuestion;
  readonly disabled: boolean;
  readonly onAnswer: (answer: MixUpAnswer) => void;
}>) {
  const [text, setText] = useState('');
  const showsKeys = useWindowDimensions().width >= keyCapWidth;
  const other = text.trim();
  const skip = () => onAnswer({ kind: 'skip' });
  const say = () => { if (other && !disabled) onAnswer({ kind: 'text', text: other }); };
  useReviewKeys(!disabled, key => {
    const guess = guesses[Number(key) - 1];
    if (guess) onAnswer({ kind: 'guess', link: guess.link });
    else if (key === 'Escape') skip();
    else return false;
    return true;
  });
  return <View style={styles.question} testID="review-mix-up">
    <Text variant="groupTitle">What did you think it was?</Text>
    <View style={styles.guesses}>
      {guesses.map((guess, at) => <View key={guess.link} style={styles.guess}>
        <Button label={guess.shown} writing={writing} shortcut={showsKeys ? String(at + 1) : undefined} variant="secondary" disabled={disabled}
          onPress={() => onAnswer({ kind: 'guess', link: guess.link })} />
      </View>)}
    </View>
    <TextField label="Something else" value={text} writing={writing} onChangeText={setText} editable={!disabled} maxLength={128}
      onSubmitEditing={say} onKeyPress={event => { if (event.nativeEvent.key === 'Escape' && !disabled) skip(); }} />
    <Row>
      {other ? <Button label="Save" size="compact" disabled={disabled} onPress={say} /> : null}
      <Button label="Skip" shortcut={showsKeys ? 'Esc' : undefined} variant="quiet" size="compact" disabled={disabled} onPress={skip} />
    </Row>
    {children}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  question: { gap: theme.spacing.small, width: '100%', minWidth: 0 },
  guesses: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small, alignItems: 'stretch' },
  guess: { flexGrow: 1, flexBasis: '45%', minWidth: 120 },
}));
