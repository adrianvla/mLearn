import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Ability, CollectionQuery, HistoryEntry, ProgressPage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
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
import { Inspector } from '../inspector';
import { useMeetings } from '../meeting';
import { AnsweredWord, type OpenedWord } from './AnsweredWord';
import { LearningView } from './LearningView';

/** The Knowledge view progress can be narrowed to: its language, search and filters. */
export interface ProgressLanguage {
  readonly query: CollectionQuery;
  readonly narrowed: boolean;
  readonly abilities: readonly Ability[];
}

function outcomes(observations: HistoryEntry['observations']) {
  const counts = new Map<string, { id: string; label: Phrase; state: BadgeState; count: number }>();
  for (const { label: ability, got } of observations) {
    const { label, state } = verdict[got];
    const id = `${ability ?? ''} ${got}`;
    const current = counts.get(id);
    if (current) current.count += 1;
    else counts.set(id, { id, label: ability ? text('progress.outcome', { ability, result: label }) : label, state, count: 1 });
  }
  return [...counts.values()];
}

/** What an answer said, and apart from it what is not in the totals because something helped. */
function Results({ observations }: Pick<HistoryEntry, 'observations'>) {
  return [false, true].map(isHelped => {
    const found = outcomes(observations.filter(({ helped }) => helped === isHelped));
    return found.length ? <View key={String(isHelped)} style={styles.outcomes}>
      {found.map(outcome => <Badge key={outcome.id} size="compact" state={outcome.state}
        label={outcome.count > 1 ? text('progress.times', { result: outcome.label, times: outcome.count }) : outcome.label} />)}
      {isHelped ? <Text variant="caption" muted>{text('progress.notCounted')}</Text> : null}
    </View> : null;
  });
}

/** The checked parts the percentage is worked out from, so its share is the first part of the bar. */
const results = ({ assessed, fluent, almost }: ProgressPage) => [
  { label: verdict.right.label, count: fluent, tone: 'positive' },
  { label: verdict.shaky.label, count: almost, tone: 'warning' },
  { label: verdict.wrong.label, count: assessed - fluent - almost, tone: 'negative' },
] as const;

function Stat({ value, label }: { readonly value: Phrase; readonly label: Phrase }) {
  return <View style={styles.stat} accessible accessibilityLabel={useTexts()(text('progress.stat', { value, label }))}>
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
  const [ability, setAbility] = useState('');
  const [after, setAfter] = useState<string | null>(null);
  const [page, setPage] = useState<ProgressPage | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  const [opened, setOpened] = useState<OpenedWord | null>(null);
  const meetings = useMeetings(client);
  const query = language?.query ?? null;
  const queryKey = JSON.stringify(query);
  useEffect(() => { setAfter(null); setAbility(''); }, [queryKey]);
  useEffect(() => {
    const controller = new AbortController();
    setPending(true); setError(null);
    client.progress({ scope: query, ability: language && ability ? ability : null, after }, controller.signal)
      .then(value => { if (!controller.signal.aborted) setPage(value); })
      .catch((cause: unknown) => {
        if (controller.signal.aborted) return;
        setPage(null); setError(failure(cause, text('progress.lost')));
      })
      .finally(() => { if (!controller.signal.aborted) setPending(false); });
    return () => controller.abort();
  }, [client, queryKey, ability, after, reload]);
  const abilities = language?.abilities ?? [];
  return <View style={styles.root} testID="progress-history">
    {abilities.length ? <View style={styles.controls}><Row>
      <Select label={text('progress.ability')} value={ability} size="compact"
        options={[{ value: '', label: text('progress.allAbilities') }, ...abilities.map(item => ({ value: item.id, label: item.label }))]}
        onValueChange={value => { setAfter(null); setAbility(value); }} />
    </Row></View> : null}
    {page ? <View style={styles.totals} testID="progress-totals">
      <Stat value={text('number.plain', { value: page.attempts })} label={text('progress.answers', { count: page.attempts })} />
      <Stat value={text('number.plain', { value: page.assessed })} label={text('progress.partsChecked', { count: page.assessed })} />
      {page.assessed ? <Stat value={text('progress.share', { share: page.fluent / page.assessed })} label={text('progress.correct')} /> : null}
      {page.assessed ? <View style={styles.results}><Proportions testID="progress-results" parts={results(page)} /></View> : null}
    </View> : null}
    {page?.attempts ? <LearningView client={client} packageId={query?.packageId ?? null} /> : null}
    <View accessibilityLiveRegion="polite">
      {pending && !page ? <View style={styles.notice}><Text>{text('progress.loading')}</Text></View> : null}
      {error ? <View style={styles.notice}><FailureNotice message={error.message} detail={error.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('progress.retry')} variant="secondary"
          onPress={() => setReload(value => value + 1)} />
      </FailureNotice></View> : null}
    </View>
    {page ? <>
      {page.items.map(entry => <View key={entry.id} testID="progress-entry" style={styles.entry(compact)}>
        <View style={styles.when(compact)}><Text variant="caption" muted>{text('time.date', { at: entry.at * 1000 })}</Text></View>
        <View style={styles.what}>
          {entry.word ? <View style={styles.word}><AnsweredWord word={entry.word} meetings={meetings} onOpen={setOpened} /></View> : null}
          <Text variant={entry.word ? 'caption' : 'listTitle'} muted={!!entry.word}>{environmentLabel(entry.environment)}</Text>
          <Results observations={entry.observations} />
        </View>
      </View>)}
      {!page.items.length ? <View style={styles.notice}>
        {language && (language.narrowed || ability) ? <Row>
          <Text>{text('progress.noMatch')}</Text>
          <Button label={text('progress.showAll')} size="compact" variant="secondary"
            onPress={() => { setAfter(null); setAbility(''); if (language.narrowed) onClearSearch(); }} />
        </Row> : <Row>
          <Text>{text('progress.empty')}</Text>
          <Button label={text('review.start')} size="compact" variant="secondary" onPress={onReview} />
        </Row>}
      </View> : null}
      {after !== null || page.next !== null ? <View style={styles.notice}><Row>
        <Button label={text('action.firstPage')} size="compact" variant="secondary" disabled={pending || after === null} onPress={() => setAfter(null)} />
        <Button label={text('action.nextPage')} size="compact" variant="secondary" disabled={pending || page.next === null}
          accessibilityHint={page.next === null ? text('state.lastPage') : undefined} onPress={() => setAfter(page.next)} />
      </Row></View> : null}
    </> : null}
    {opened ? <Inspector inspection={opened.inspection} packageId={opened.packageId} client={client} onClose={() => setOpened(null)} onChanged={async () => {}} /> : null}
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
  word: { flexDirection: 'row' },
  outcomes: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.tiny },
}));
