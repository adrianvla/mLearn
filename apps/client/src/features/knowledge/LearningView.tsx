import { useCallback, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { LearningLine } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Select } from '@mlearn/ui/select';
import { divider } from '@mlearn/ui/surface';
import { Text } from '@mlearn/ui/text';
import { Trend } from '@mlearn/ui/trend';
import { languageName, type LanguageName } from '../linguistic';
import { learningChange, learningLines, useLearnerRead } from '../learner';

const month = (at: number) => new Date(at).toLocaleDateString(undefined, { month: 'long', year: 'numeric' });
const nameOf = ({ packageId, label }: LearningLine) => `${packageId ?? ''} ${label ?? ''}`;

/** How learning itself changes: how well words stay after a right answer, then and now, for one kind of question. */
export function LearningView({ client, packageId }: {
  readonly client: RuntimeClient;
  /** The language to stay with. Missing: all of them. */
  readonly packageId: string | null;
}) {
  const read = useCallback(async (signal: AbortSignal) => {
    const [report, { installedPlugins }] = await Promise.all([client.learning(signal), client.snapshot()]);
    return { value: report && { report, languages: installedPlugins }, ready: report !== null };
  }, [client]);
  const { value, gettingReady, problem, retry } = useLearnerRead(client, read, 'How your learning changes couldn’t be loaded.');
  const [chosen, setChosen] = useState('');
  const lines = value ? learningLines(value.report, packageId) : [];
  const line = lines.find(item => nameOf(item) === chosen) ?? lines[0];
  const change = line ? learningChange(line, Date.now()) : null;
  const several = new Set(lines.flatMap(item => item.packageId ?? [])).size > 1;
  // The kind of question is in the words of its package, so the whole name is about that language.
  const named = (item: LearningLine): LanguageName => {
    const language = languageName(value?.languages.find(plugin => plugin.id === item.packageId), '');
    return { label: [item.label ?? 'All questions', several ? language.label : ''].filter(Boolean).join(' · '), quotes: language.quotes };
  };
  const shown = line ? named(line) : null;
  return <View style={styles.root} testID="learning-change">
    <View style={styles.heading}>
      <Text variant="listTitle" accessibilityRole="header">How words stay with you</Text>
      {lines.length > 1 ? <Select label="Kind of question" value={nameOf(line)} size="compact" onValueChange={setChosen}
        options={lines.map(item => ({ value: nameOf(item), ...named(item) }))} />
        : shown ? <Text variant="caption" muted quotes={shown.quotes}>{shown.label}</Text> : null}
    </View>
    {problem ? <FailureNotice message={problem.message} detail={problem.detail}>
      <Button label="Retry" accessibilityLabel="Retry loading how learning changes" variant="secondary" onPress={retry} />
    </FailureNotice> : gettingReady ? <Text muted accessibilityLiveRegion="polite">Getting ready…</Text>
      : change ? <>
        <Text>{change.line}</Text>
        {change.points.length > 1 ? <Trend testID="learning-trend" points={change.points} label={change.line}
          from={month(change.points[0].at)} to="Now" /> : null}
      </> : <Text>There are too few answers yet to show how this changes.</Text>}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.small, paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.compact, ...divider(theme, 'bottom') },
  heading: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: theme.spacing.small },
}));
