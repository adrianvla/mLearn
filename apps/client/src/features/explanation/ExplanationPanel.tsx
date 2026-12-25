import { useState, type PropsWithChildren } from 'react';
import { View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { RuntimeClient } from '@mlearn/runtime-client';
import type { SourceAnchor } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { ContextPanel } from '@mlearn/ui/context-panel';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Icon } from '@mlearn/ui/icon';
import type { TextAnchor } from '@mlearn/ui/inline-word';
import { divider, surface } from '@mlearn/ui/surface';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { AnnotatedText } from '../annotated-text';
import { answerRegions, contextParts, provenance } from './answer';
import { useSentence } from './sentence';
import type { Explanation } from './useExplanation';

type Part = 'translation' | 'meaning' | 'grammar';
const Card = ({ part, title, children }: PropsWithChildren<{ readonly part: Part; readonly title: string }>) =>
  <View style={styles.card(part)} testID={`explanation-${part}`}>
    <Text variant="explanationHeading" tone={part} accessibilityRole="header">{title}</Text>
    {children}
  </View>;

/** The explanation of a word beside its source. Whatever it is doing is said in the footer, so its cards stay in place. */
export function ExplanationPanel({ client, explanation, source, anchor, handsOver }: {
  readonly client: RuntimeClient;
  readonly explanation: Explanation;
  readonly source: SourceAnchor;
  readonly anchor: TextAnchor;
  readonly handsOver?: () => boolean;
}) {
  const { theme } = useUnistyles();
  const sentence = useSentence(client, source);
  const [question, setQuestion] = useState('');
  const { state, answer, error } = explanation;
  const regions = answerRegions(answer);
  const { selectionStart, selectionEnd } = source.locator;
  const busy = state === 'writing' || state === 'stopping';
  const ask = () => {
    if (!question.trim()) return;
    explanation.ask(question.trim());
    setQuestion('');
  };
  return <ContextPanel name="Explanation" floating title={`AI Explanation - ${contextParts(source.text, selectionStart, selectionEnd).selected}`}
    anchor={anchor} onClose={explanation.close} handsOver={handsOver}
    headerAction={<Button label="Explain again" icon="sync" iconOnly variant="mediaSelect" size="compact" disabled={busy}
      accessibilityHint={busy ? 'Still writing' : undefined} onPress={explanation.retry} />}
    footer={<View style={styles.status} testID="explanation-status">
      {state === 'complete' ? <>
        <Icon name="conversation" size={16} color={theme.media.muted} />
        <Text variant="detail" tone="media" muted>{provenance(explanation.providerEndpoint)}</Text>
      </> : state === 'failed' ? <FailureNotice tone="media" size="bar" message={error?.message ?? ''} detail={error?.detail}>
        <Button label="Try again" variant="media" size="compact" onPress={explanation.retry} />
      </FailureNotice> : <>
        <Text variant="caption" tone="media" accessibilityLiveRegion="polite">
          {state === 'stopped' ? 'This explanation was stopped.' : state === 'stopping' ? 'Stopping…' : 'Writing…'}</Text>
        {state === 'stopped' ? <Button label="Try again" variant="media" size="compact" onPress={explanation.retry} />
          : <Button label="Stop" accessibilityLabel="Stop explanation" variant="media" size="compact" disabled={state === 'stopping'}
            onPress={explanation.stop} />}
      </>}
    </View>}>
    <Card part="translation" title="Translation">
      <View style={styles.sentence}><AnnotatedText variant="inspectionBody" rawText={source.text} analysis={sentence}
        annotations={sentence.annotations} packageId={source.packageId} marked={{ start: selectionStart, end: selectionEnd }} /></View>
      {regions.translation ? <View style={styles.translated}>
        <Text selectable variant="explanationTranslation" tone="media">{regions.translation}</Text></View> : null}
    </Card>
    {regions.explanation ? <Card part="meaning" title="Explanation">
      <Text selectable tone="media">{regions.explanation}</Text>
    </Card> : null}
    {regions.grammar.length ? <Card part="grammar" title="Main grammar points">
      {regions.grammar.map((item, index) => <View key={`${index}:${item.point}`} style={styles.point} testID="explanation-grammar-point">
        <Text selectable variant="listTitle" tone="media">{item.point}</Text>
        <Text selectable variant="caption" tone="media" muted>{item.note}</Text>
      </View>)}
    </Card> : null}
    {state === 'complete' ? <TextField testID="source-explanation-question" variant="composer" label="Question about this explanation"
      placeholder="Ask a question" value={question} onChangeText={setQuestion} maxLength={2048} onSubmitEditing={ask}
      trailing={<Button label="Ask" icon="send" iconOnly variant="mediaSelect" size="compact" disabled={!question.trim()} onPress={ask} />} /> : null}
  </ContextPanel>;
}

const styles = StyleSheet.create(theme => ({
  card: (part: Part) => ({ ...surface(theme, part), padding: theme.spacing.compact, gap: theme.spacing.small }),
  sentence: { ...surface(theme, 'inset', { media: true }), paddingHorizontal: theme.spacing.compact, paddingVertical: theme.spacing.small },
  translated: { ...divider(theme, 'top', 'media'), paddingTop: theme.spacing.small },
  point: { ...surface(theme, 'inset', { media: true }), ...divider(theme, 'left', 'grammar'), padding: theme.spacing.small, gap: theme.spacing.tiny },
  // As tall as its button in every state, so the cards above never move.
  status: { flex: 1, minWidth: 0, minHeight: theme.controls.height.touch + 2 * theme.spacing.tiny, paddingVertical: theme.spacing.tiny, flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', alignContent: 'center',
    gap: theme.spacing.small, paddingHorizontal: theme.spacing.small },
}));
