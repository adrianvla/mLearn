import { useCallback, useEffect, useMemo, useState } from 'react';
import { OutcomeAttribution } from './OutcomeAttribution';
import { View } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useRouter } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import type { AssessmentAvailability, AssessmentGap, Description, PlanGoal, PackageSummary, ScopeCoverage, ItemPracticeItem } from '@mlearn/contracts';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { AppShell, Panel, Row, Section } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Select } from '@mlearn/ui/select';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { ActivityCapsule, useActivityHeader } from '../navigation';
import { LanguageScope, languageOption, openingLanguage } from '../linguistic';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { failure, type Failure } from '../failure';
import { Coverage } from './Coverage';
import { AssessmentResultView } from './AssessmentResultView';
import { NextStep } from '../learner';
import { duration } from './limits';
import { divider } from '@mlearn/ui/surface';

type Draft = { readonly groups: readonly string[]; readonly deadline: string; readonly minutes: string };
const empty: Draft = { groups: [], deadline: '', minutes: '' };
// A real calendar day: 2027-13-45 has the right shape but no such date.
const validDate = (value: string) => {
  if (value === '') return true;
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) return false;
  const date = new Date(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3])));
  return !Number.isNaN(date.getTime()) && date.toISOString().slice(0, 10) === value;
};
const validMinutes = (value: string) => value === '' || /^[1-9]\d{0,3}$/.test(value) && Number(value) <= 1440;

/** Why an assessment cannot be taken. */
function missing(gap: AssessmentGap): Phrase {
  switch (gap.kind) {
    case 'outside_goal': return text('assessment.outsideGoal');
    case 'no_group': return text('assessment.noGroup');
    case 'too_few': return text('assessment.tooFew', { section: gap.section });
  }
}

export function PlanScreen() {
  const host = useRuntime();
  const touch = useFormFactor() !== 'desktop';
  const router = useRouter();
  const params = useLocalSearchParams<{ packageId?: string; result?: string }>();
  const [packages, setPackages] = useState<PackageSummary[] | null>(null);
  const [opening, setOpening] = useState('');
  const [chosen, setPackageId] = useState(typeof params.packageId === 'string' ? params.packageId : '');
  const packageId = chosen || opening;
  const [description, setDescription] = useState<{ packageId: string; value: Description } | null>(null);
  const [goals, setGoals] = useState<PlanGoal[]>([]);
  const [outcomeId, setOutcomeId] = useState('');
  const [draft, setDraft] = useState<Draft>(empty);
  const [coverage, setCoverage] = useState<ScopeCoverage | null>(null);
  const [prepared, setPrepared] = useState<boolean | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  // A scope change that failed: shown beside Save, and its Retry repeats that change.
  const [scopeFailure, setScopeFailure] = useState<{ failure: Failure; retry: () => void } | null>(null);
  const [pending, setPending] = useState(false);
  const [reload, setReload] = useState(0);
  // Assessments the learner switched to self-grading; a package's checked form is the default.
  const [selfGraded, setSelfGraded] = useState<ReadonlySet<string>>(new Set());
  const client = host.available ? host.client : null;
  const outcomes = description?.packageId === packageId ? description.value.catalog?.outcomes ?? [] : [];
  const outcome = outcomes.find(value => value.id === outcomeId) ?? outcomes[0];
  const saved = goals.find(goal => goal.packageId === packageId && goal.outcomeId === outcome?.id);
  const result = typeof params.result === 'string' && params.result ? params.result : null;
  useFocusEffect(useCallback(() => {
    if (!client) return;
    let live = true;
    Promise.all([client.snapshot(), client.planGoals()]).then(([snapshot, stored]) => {
      if (!live) return;
      const languages = snapshot.installedPackages.filter(item => item.capabilities.includes('links'));
      setPackages(languages); setGoals(stored);
      setOpening(openingLanguage(snapshot, languages));
    }, (cause: unknown) => { if (live) setError(failure(cause, text('plan.lost'))); });
    return () => { live = false; };
  }, [client, reload]));
  useEffect(() => {
    if (!client || !packageId) return;
    let live = true;
    setPrepared(null);
    client.describeLanguage(packageId).then(value => { if (live) setDescription({ packageId, value }); },
      (cause: unknown) => { if (live) setError(failure(cause, text('plan.outcomesLost'))); });
    return () => { live = false; };
  }, [client, packageId, reload]);
  // Words are prepared in Knowledge while this route stays mounted, so readiness is re-read on every visit.
  useFocusEffect(useCallback(() => {
    if (!client || !packageId) return;
    let live = true;
    client.collection({ packageId, list: 'knowledge', filter: { kind: 'all', filters: [] }, sort: 'default', after: null })
      .then(collection => { if (live) setPrepared(collection.state === 'ready'); },
        (cause: unknown) => { if (live) setError(failure(cause, text('plan.outcomesLost'))); });
    return () => { live = false; };
  }, [client, packageId, reload]));
  useEffect(() => {
    setDraft(saved ? { groups: saved.groups, deadline: saved.deadline ?? '', minutes: saved.dailyMinutes ? String(saved.dailyMinutes) : '' } : empty);
  }, [saved]);
  const goal = useMemo<PlanGoal | null>(() => outcome && draft.groups.length && validDate(draft.deadline) && validMinutes(draft.minutes) ? {
    packageId, outcomeId: outcome.id, groups: [...draft.groups], deadline: draft.deadline || null,
    dailyMinutes: draft.minutes ? Number(draft.minutes) : null, revision: saved?.revision ?? 0,
  } : null, [packageId, outcome, draft, saved]);
  const scope = useMemo<PlanGoal | null>(() => outcome && draft.groups.length ? {
    packageId, outcomeId: outcome.id, groups: [...draft.groups], deadline: null, dailyMinutes: null, revision: 0,
  } : null, [packageId, outcome, draft.groups]);
  useEffect(() => {
    if (!client || !scope || !prepared) { setCoverage(null); return; }
    let live = true;
    client.planCoverage(scope).then(value => { if (live) setCoverage(value); },
      (cause: unknown) => { if (live) setError(failure(cause, text('coverage.lost'))); });
    return () => { live = false; };
  }, [client, scope, prepared, reload]);
  async function run(action: () => Promise<void>, message: Said) {
    setPending(true); setError(null);
    try { await action(); } catch (cause) { setError(failure(cause, message)); } finally { setPending(false); }
  }
  async function changeScope(action: () => Promise<void>, message: Said, retry: () => void) {
    setPending(true); setScopeFailure(null);
    try { await action(); } catch (cause) { setScopeFailure({ failure: failure(cause, message), retry }); } finally { setPending(false); }
  }
  const save = (): void => void changeScope(async () => {
    if (!client || !goal) return;
    const stored = await client.savePlanGoal(goal);
    setGoals(previous => [...previous.filter(value => value.packageId !== stored.packageId || value.outcomeId !== stored.outcomeId), stored]);
  }, text('plan.scopeNotSaved'), () => save());
  const remove = (): void => void changeScope(async () => {
    if (!client || !saved) return;
    setGoals(await client.removePlanGoal(saved.packageId, saved.outcomeId));
  }, text('plan.scopeNotRemoved'), () => remove());
  const start = (assessment: AssessmentAvailability) => void run(async () => {
    if (!client || !outcome) return;
    const query = { packageId, outcomeId: outcome.id, assessmentId: assessment.assessment,
      checked: assessment.checkedOptions !== null && !selfGraded.has(assessment.assessment) };
    const sections = await client.prepareAssessment(query);
    const { session } = await client.review(client.prepareReviewStart({ kind: 'assessment', query, sections }));
    router.push({ pathname: '/review', params: { sessionId: session.id, origin: 'plan' } });
  }, text('assessment.notStarted'));
  async function practise(items: ItemPracticeItem[]) {
    if (!client || !items.length) return;
    const { session } = await client.review(client.prepareReviewStart({ kind: 'item_practice', items }));
    router.push({ pathname: '/review', params: { sessionId: session.id, origin: 'plan' } });
  }
  const place = useActivityHeader({ active: 'plan', ...(packageId ? { packageId } : {}) });
  const changed = goal !== null && (!saved || JSON.stringify([saved.groups, saved.deadline, saved.dailyMinutes])
    !== JSON.stringify([goal.groups, goal.deadline, goal.dailyMinutes]));
  const toggle = (id: string) => setDraft(value => ({ ...value,
    groups: value.groups.includes(id) ? value.groups.filter(item => item !== id) : [...value.groups, id] }));
  return <LanguageScope packageId={packageId}><AppShell capsule={touch ? <ActivityCapsule active="plan" {...(packageId ? { packageId } : {})} /> : undefined}
    header={{ title: text('place.plan'), ...place }}>
    <View style={styles.workspace}>
      {error ? <FailureNotice message={error.message} detail={error.detail}>
        <Button label={text('action.retry')} variant="secondary" onPress={() => { setError(null); setReload(value => value + 1); }} />
      </FailureNotice> : null}
      {result && client ? <AssessmentResultView client={client} sessionId={result} onPractice={practise}
        onClose={() => router.setParams({ result: '' })} /> : null}
      {packages?.length === 0 ? <Panel>
        <Text>{text('plan.needsPackage')}</Text>
        <Row><Button label={text('language.getPackages')} icon="package"
          onPress={() => router.push({ pathname: '/settings', params: { section: 'languages' } })} /></Row>
      </Panel> : null}
      {packages && packages.length > 1 ? <Select label={text('language.title')} value={packageId} onValueChange={setPackageId}
        options={packages.map(item => languageOption(item))} /> : null}
      {client && packageId && !result ? <NextStep key={`${packageId}/${outcome?.id ?? ''}`} origin="plan"
        client={client} packageId={packageId} outcomeId={outcome?.id ?? null} goalRevision={saved?.revision ?? 0} /> : null}
      {packageId && description?.packageId === packageId && !outcomes.length
        ? <Panel>
          <Text>{text('plan.noCurriculum')}</Text>
          <Row><Button label={text('knowledge.open')} variant="secondary"
            onPress={() => router.navigate({ pathname: '/knowledge', params: { packageId } })} /></Row>
        </Panel> : null}
      {outcome ? <Panel>
        {outcomes.length > 1 ? <Select label={text('plan.outcome')} value={outcome.id} onValueChange={setOutcomeId}
          options={outcomes.map(item => ({ value: item.id, label: item.label }))} />
          : <Text variant="section" accessibilityRole="header">{outcome.label}</Text>}
        <OutcomeAttribution key={outcome.id} attribution={outcome.attribution} />
        <Section title={text('plan.groups')}>
          <View style={styles.groups}>
            {outcome.groups.map(group => <Button key={group.id} label={group.label} variant="secondary" size="compact"
              icon={draft.groups.includes(group.id) ? 'check' : undefined}
              accessibilityState={{ selected: draft.groups.includes(group.id) }} onPress={() => toggle(group.id)} />)}
          </View>
        </Section>
        <Row>
          <TextField label={text('plan.deadline')} value={draft.deadline} maxLength={10}
            onChangeText={deadline => setDraft(value => ({ ...value, deadline }))} />
          <TextField label={text('plan.minutesPerDay')} value={draft.minutes} keyboardType="number-pad" maxLength={4}
            onChangeText={minutes => setDraft(value => ({ ...value, minutes }))} />
        </Row>
        {!validDate(draft.deadline) ? <Text variant="caption">{text('plan.dateExample')}</Text> : null}
        {!validMinutes(draft.minutes) ? <Text variant="caption">{text('plan.minutesRange')}</Text> : null}
        <Row>
          <Button label={saved ? text('action.saveChanges') : text('plan.saveScope')} disabled={pending || !changed} onPress={save} />
          {saved ? <Button label={text('plan.removeScope')} variant="quiet" disabled={pending} onPress={remove} /> : null}
          {!draft.groups.length ? <Text variant="caption" muted>{text('plan.needsGroup')}</Text> : null}
        </Row>
        {scopeFailure ? <FailureNotice message={scopeFailure.failure.message} detail={scopeFailure.failure.detail}>
          <Button label={text('action.retry')} variant="secondary" disabled={pending}
            onPress={scopeFailure.retry} />
        </FailureNotice> : null}
      </Panel> : null}
      {outcome && prepared === false ? <Panel>
        <Text>{text('coverage.needsWords')}</Text>
        <Button label={text('knowledge.prepareWords')} variant="secondary"
          onPress={() => router.push({ pathname: '/knowledge', params: { packageId } })} />
      </Panel> : null}
      {coverage && outcome ? <>
        <Coverage coverage={coverage} abilities={description?.value.catalog?.abilities ?? []} />
        <Section title={text('assessment.title')}>
          <View style={styles.assessments}>
            {coverage.assessments.map(assessment => <View key={assessment.assessment} style={styles.assessment}
              testID={`assessment-row-${assessment.assessment}`}>
              <View style={styles.assessmentCopy}>
                <Text variant="listTitle">{assessment.label}</Text>
                <Text variant="caption" muted>{assessment.timeLimitSeconds === null ? text('assessment.untimed', { count: assessment.items })
                  : text('assessment.timed', { count: assessment.items, limit: duration(assessment.timeLimitSeconds) })}</Text>
                {assessment.unavailable ? <Text variant="caption">{missing(assessment.unavailable)}</Text> : null}
              </View>
              {assessment.checkedOptions !== null ? <SegmentedControl
                value={selfGraded.has(assessment.assessment) ? 'self' : 'checked'}
                options={[{ value: 'checked', label: text('assessment.choices', { count: assessment.checkedOptions }) }, { value: 'self', label: text('assessment.selfGraded') }]}
                onValueChange={value => setSelfGraded(previous => {
                  const next = new Set(previous);
                  if (value === 'self') next.add(assessment.assessment); else next.delete(assessment.assessment);
                  return next;
                })} /> : <Text variant="caption" muted>{text('assessment.selfGraded')}</Text>}
              <Button label={text('action.start')} accessibilityLabel={text('assessment.start', { assessment: assessment.label })} variant="secondary" size="compact"
                disabled={pending || assessment.unavailable !== null} onPress={() => start(assessment)} />
            </View>)}
          </View>
        </Section>
      </> : null}
    </View>
  </AppShell></LanguageScope>;
}

const styles = StyleSheet.create(theme => ({
  workspace: { width: '100%', maxWidth: 760, alignSelf: 'center', minWidth: 0, gap: theme.spacing.medium },
  groups: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small },
  assessments: { gap: 0 },
  assessment: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small,
    paddingVertical: theme.spacing.small, ...divider(theme, 'bottom') },
  assessmentCopy: { flexGrow: 1, flexBasis: '60%', minWidth: 0, gap: theme.spacing.tiny },
}));
