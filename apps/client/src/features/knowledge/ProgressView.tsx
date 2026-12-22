import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { AttemptQuality, Capability, CollectionQuery, HistoryEntry, ProgressPage, ReviewPurpose } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Select } from '@mlearn/ui/select';
import { Badge, type BadgeState } from '@mlearn/ui/badge';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { divider, surface } from '@mlearn/ui/surface';
import { failure, type Failure } from '../failure';

/** The Knowledge view progress can be narrowed to: its language, search and filters. */
export interface ProgressLanguage {
  readonly label: string;
  readonly query: CollectionQuery;
  readonly narrowed: boolean;
  readonly capabilities: readonly Capability[];
}

const purposeLabel: Record<ReviewPurpose, string> = {
  review: 'Review', practice: 'Practice', calibration: 'Calibration', assessment: 'Assessment',
};
const qualityLabel: Record<AttemptQuality, { readonly label: string; readonly state: BadgeState }> = {
  missed: { label: 'Missed', state: 'negative' },
  struggled: { label: 'Hard', state: 'warning' },
  fluent: { label: 'Fluent', state: 'positive' },
};

function when(entry: HistoryEntry) {
  const date = new Date(entry.at * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
  switch (entry.period.kind) {
    case 'detail': return date;
    case 'summary': return entry.period.days === 7 ? `Week of ${date}` : date;
  }
}

function periodLabel(entry: HistoryEntry) {
  switch (entry.period.kind) {
    case 'detail': return null;
    case 'summary': return entry.period.days === 7 ? 'Weekly summary' : 'Daily summary';
  }
}

function outcomes(entry: HistoryEntry, capabilities: readonly Capability[]) {
  const counts = new Map<string, { label: string; state: BadgeState; count: number }>();
  for (const observation of entry.observations) {
    const skill = capabilities.find(item => item.id === observation.capability)?.label
      ?? observation.capability.charAt(0).toUpperCase() + observation.capability.slice(1).replace(/_/g, ' ');
    const quality = observation.quality === null ? { label: 'Seen', state: 'neutral' as const } : qualityLabel[observation.quality];
    const key = `${skill}\u0000${quality.label}`;
    const current = counts.get(key);
    if (current) current.count += 1;
    else counts.set(key, { label: `${skill} · ${quality.label}`, state: quality.state, count: 1 });
  }
  return [...counts.entries()].map(([key, value]) => ({ key, ...value }));
}

function Stat({ value, label }: { readonly value: string; readonly label: string }) {
  return <View style={styles.stat} accessible accessibilityLabel={`${value} ${label}`}>
    <Text variant="section" selectable={false}>{value}</Text>
    <Text variant="caption" muted selectable={false}>{label}</Text>
  </View>;
}

export function ProgressView({ client, language, compact }: {
  readonly client: RuntimeClient;
  readonly language: ProgressLanguage | null;
  readonly compact: boolean;
}) {
  const [choice, setScope] = useState<'all' | 'language' | null>(null);
  const scope = choice ?? (language ? 'language' : 'all');
  const [capability, setCapability] = useState('');
  const [after, setAfter] = useState<string | null>(null);
  const [page, setPage] = useState<ProgressPage | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  const scoped = scope === 'language' && language !== null;
  const query = scoped ? language.query : null;
  const queryKey = JSON.stringify(query);
  useEffect(() => { setAfter(null); setCapability(''); }, [queryKey]);
  useEffect(() => {
    const controller = new AbortController();
    setPending(true); setError(null);
    client.progress({ scope: query, capability: scoped && capability ? capability : null, after }, controller.signal)
      .then(value => { if (!controller.signal.aborted) setPage(value); })
      .catch((cause: unknown) => {
        if (controller.signal.aborted) return;
        setPage(null); setError(failure(cause, 'Your progress couldn’t be loaded.'));
      })
      .finally(() => { if (!controller.signal.aborted) setPending(false); });
    return () => controller.abort();
  }, [client, queryKey, scoped, capability, after, reload]);
  const firstSummary = page?.items.findIndex(item => item.period.kind === 'summary') ?? -1;
  const skills = scoped ? language.capabilities : [];
  return <View style={styles.root} testID="progress-history">
    {language ? <View style={styles.controls}><Row>
      {language ? <Select label="Progress scope" value={scope} size="compact" options={[
        { value: 'all', label: 'All languages' },
        { value: 'language', label: language.narrowed ? `${language.label} · matching words` : language.label },
      ]} onValueChange={value => { if (value === 'all' || value === 'language') { setAfter(null); setScope(value); } }} /> : null}
      {skills.length ? <Select label="Progress skill" value={capability} size="compact"
        options={[{ value: '', label: 'All skills' }, ...skills.map(item => ({ value: item.id, label: item.label }))]}
        onValueChange={value => { setAfter(null); setCapability(value); }} /> : null}
    </Row></View> : null}
    {page ? <View style={styles.totals} testID="progress-totals">
      <Stat value={page.attempts.toLocaleString()} label={page.attempts === 1 ? 'answer' : 'answers'} />
      <Stat value={page.assessed.toLocaleString()} label={page.assessed === 1 ? 'skill check' : 'skill checks'} />
      {page.assessed ? <Stat value={`${Math.round(page.fluent / page.assessed * 100)}%`} label="fluent" /> : null}
    </View> : null}
    <View accessibilityLiveRegion="polite">
      {pending && !page ? <View style={styles.notice}><Text>Loading progress…</Text></View> : null}
      {error ? <View style={styles.notice}><FailureNotice message={error.message} detail={error.detail}>
        <Button label="Retry" accessibilityLabel="Retry loading progress" variant="secondary"
          onPress={() => setReload(value => value + 1)} />
      </FailureNotice></View> : null}
    </View>
    {page ? <>
      {page.items.map((entry, index) => {
        const period = periodLabel(entry);
        return <View key={`${entry.at}-${entry.period.kind === 'detail' ? entry.period.attemptId : index}`}>
          {index === firstSummary ? <View style={styles.group}>
            <Text variant="caption" muted>Older history is kept as summaries. Individual answers are no longer kept.</Text>
          </View> : null}
          <View testID="progress-entry" style={styles.entry(compact)}>
            <View style={styles.when(compact)}><Text variant="caption" muted>{when(entry)}</Text></View>
            <View style={styles.what}>
              <View style={styles.title}>
                <Text variant="listTitle">{purposeLabel[entry.purpose]}</Text>
                {period ? <Badge label={period} size="compact" /> : null}
              </View>
              <View style={styles.outcomes}>
                {outcomes(entry, skills).map(outcome => <Badge key={outcome.key} size="compact" state={outcome.state}
                  label={outcome.count > 1 ? `${outcome.label} ×${outcome.count}` : outcome.label} />)}
              </View>
            </View>
            <View style={styles.count(compact)}><Text variant="caption" muted>
              {entry.attempts === 1 ? '1 answer' : `${entry.attempts.toLocaleString()} answers`}</Text></View>
          </View>
        </View>;
      })}
      {!page.items.length ? <View style={styles.notice}>
        <Text>{scoped && (language.narrowed || capability) ? 'No answers match this view.' : 'No answers yet.'}</Text>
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
  notice: { paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.compact, gap: theme.spacing.small },
  group: { paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.compact,
    ...surface(theme, 'bar', { edges: ['bottom'] }) },
  entry: (compact: boolean) => ({ flexDirection: compact ? 'column' : 'row', alignItems: compact ? 'stretch' : 'center',
    gap: compact ? theme.spacing.tiny : theme.spacing.compact, paddingHorizontal: theme.spacing.medium,
    paddingVertical: theme.spacing.compact, ...divider(theme, 'bottom') }),
  when: (compact: boolean) => ({ width: compact ? undefined : 160, minWidth: 0 }),
  what: { flex: 1, minWidth: 0, gap: theme.spacing.tiny },
  title: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small },
  outcomes: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.tiny },
  count: (compact: boolean) => ({ width: compact ? undefined : 96, alignItems: compact ? 'flex-start' : 'flex-end' }),
}));
