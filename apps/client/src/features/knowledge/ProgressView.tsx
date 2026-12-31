import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Capability, CollectionQuery, HistoryEntry, ProgressPage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Select } from '@mlearn/ui/select';
import { Proportions } from '@mlearn/ui/progress';
import { Badge, type BadgeState } from '@mlearn/ui/badge';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { divider } from '@mlearn/ui/surface';
import { failure, type Failure } from '../failure';
import { environmentLabel, verdict } from '../results';
import { LearningView } from './LearningView';

/** The Knowledge view progress can be narrowed to: its language, search and filters. */
export interface ProgressLanguage {
  readonly query: CollectionQuery;
  readonly narrowed: boolean;
  readonly capabilities: readonly Capability[];
}

const when = (entry: HistoryEntry) =>
  new Date(entry.at * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });

function outcomes(entry: HistoryEntry) {
  const counts = new Map<string, { label: string; state: BadgeState; count: number }>();
  for (const { label: skill, got } of entry.observations) {
    const { label, state } = verdict[got];
    const text = skill ? `${skill} · ${label}` : label;
    const current = counts.get(text);
    if (current) current.count += 1;
    else counts.set(text, { label: text, state, count: 1 });
  }
  return [...counts.values()];
}

/** The skill checks the percentage is worked out from, so its share is the first part of the bar. */
const results = ({ assessed, fluent, almost }: ProgressPage) => [
  { label: verdict.right.label, count: fluent, tone: 'positive' },
  { label: verdict.shaky.label, count: almost, tone: 'warning' },
  { label: verdict.wrong.label, count: assessed - fluent - almost, tone: 'negative' },
] as const;

function Stat({ value, label }: { readonly value: string; readonly label: string }) {
  return <View style={styles.stat} accessible accessibilityLabel={`${value} ${label}`}>
    <Text variant="section" selectable={false}>{value}</Text>
    <Text variant="caption" muted selectable={false}>{label}</Text>
  </View>;
}

export function ProgressView({ client, language, compact, onReview, onClearSearch }: {
  readonly client: RuntimeClient;
  /** Where answers come from, offered while there are none. */
  readonly onReview: () => void;
  /** Takes back what narrows the words outside this view, so that all answers show again. */
  readonly onClearSearch: () => void;
  readonly language: ProgressLanguage | null;
  readonly compact: boolean;
}) {
  const [capability, setCapability] = useState('');
  const [after, setAfter] = useState<string | null>(null);
  const [page, setPage] = useState<ProgressPage | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  const query = language?.query ?? null;
  const queryKey = JSON.stringify(query);
  useEffect(() => { setAfter(null); setCapability(''); }, [queryKey]);
  useEffect(() => {
    const controller = new AbortController();
    setPending(true); setError(null);
    client.progress({ scope: query, capability: language && capability ? capability : null, after }, controller.signal)
      .then(value => { if (!controller.signal.aborted) setPage(value); })
      .catch((cause: unknown) => {
        if (controller.signal.aborted) return;
        setPage(null); setError(failure(cause, 'Your progress couldn’t be loaded.'));
      })
      .finally(() => { if (!controller.signal.aborted) setPending(false); });
    return () => controller.abort();
  }, [client, queryKey, capability, after, reload]);
  const skills = language?.capabilities ?? [];
  return <View style={styles.root} testID="progress-history">
    {skills.length ? <View style={styles.controls}><Row>
      <Select label="Progress skill" value={capability} size="compact"
        options={[{ value: '', label: 'All skills' }, ...skills.map(item => ({ value: item.id, label: item.label }))]}
        onValueChange={value => { setAfter(null); setCapability(value); }} />
    </Row></View> : null}
    {page ? <View style={styles.totals} testID="progress-totals">
      <Stat value={page.attempts.toLocaleString()} label={page.attempts === 1 ? 'answer' : 'answers'} />
      <Stat value={page.assessed.toLocaleString()} label={page.assessed === 1 ? 'skill check' : 'skill checks'} />
      {page.assessed ? <Stat value={`${Math.round(page.fluent / page.assessed * 100)}%`} label="correct" /> : null}
      {page.assessed ? <View style={styles.results}><Proportions testID="progress-results" parts={results(page)} /></View> : null}
    </View> : null}
    {page?.attempts ? <LearningView client={client} packageId={query?.packageId ?? null} /> : null}
    <View accessibilityLiveRegion="polite">
      {pending && !page ? <View style={styles.notice}><Text>Loading progress…</Text></View> : null}
      {error ? <View style={styles.notice}><FailureNotice message={error.message} detail={error.detail}>
        <Button label="Retry" accessibilityLabel="Retry loading progress" variant="secondary"
          onPress={() => setReload(value => value + 1)} />
      </FailureNotice></View> : null}
    </View>
    {page ? <>
      {page.items.map(entry => <View key={entry.id} testID="progress-entry" style={styles.entry(compact)}>
        <View style={styles.when(compact)}><Text variant="caption" muted>{when(entry)}</Text></View>
        <View style={styles.what}>
          <Text variant="listTitle">{environmentLabel(entry.environment)}</Text>
          <View style={styles.outcomes}>
            {outcomes(entry).map(outcome => <Badge key={outcome.label} size="compact" state={outcome.state}
              label={outcome.count > 1 ? `${outcome.label} ×${outcome.count}` : outcome.label} />)}
          </View>
        </View>
      </View>)}
      {!page.items.length ? <View style={styles.notice}>
        {language && (language.narrowed || capability) ? <Row>
          <Text>No answers match this view.</Text>
          <Button label="Show all answers" size="compact" variant="secondary"
            onPress={() => { setAfter(null); setCapability(''); if (language.narrowed) onClearSearch(); }} />
        </Row> : <Row>
          <Text>No answers yet.</Text>
          <Button label="Start Review" size="compact" variant="secondary" onPress={onReview} />
        </Row>}
      </View> : null}
      {after !== null || page.next !== null ? <View style={styles.notice}><Row>
        <Button label="First page" size="compact" variant="secondary" disabled={pending || after === null} onPress={() => setAfter(null)} />
        <Button label="Next page" size="compact" variant="secondary" disabled={pending || page.next === null}
          accessibilityHint={page.next === null ? 'This is the last page.' : undefined} onPress={() => setAfter(page.next)} />
      </Row></View> : null}
    </> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: 0 },
  controls: { paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.small },
  totals: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.large,
    paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.compact, ...divider(theme, 'bottom') },
  stat: { minWidth: 72 },
  results: { width: '100%' },
  notice: { paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.compact, gap: theme.spacing.small },
  entry: (compact: boolean) => ({ flexDirection: compact ? 'column' : 'row', alignItems: compact ? 'stretch' : 'center',
    gap: compact ? theme.spacing.tiny : theme.spacing.compact, paddingHorizontal: theme.spacing.medium,
    paddingVertical: theme.spacing.compact, ...divider(theme, 'bottom') }),
  when: (compact: boolean) => ({ width: compact ? undefined : 160, minWidth: 0 }),
  what: { flex: 1, minWidth: 0, gap: theme.spacing.tiny },
  outcomes: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.tiny },
}));
