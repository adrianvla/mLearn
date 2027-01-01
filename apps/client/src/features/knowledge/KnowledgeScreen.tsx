import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AccessibilityInfo, findNodeHandle, Platform, View, useWindowDimensions, type Text as NativeText } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useRouter } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import type { CollectionFilter, CollectionItemId, CollectionPreparationCommand, CollectionPreparationStatus, CollectionQuery, CollectionResult, CollectionSort, Description, PluginSummary, ReviewCommand } from '@mlearn/contracts';
import { AppShell, Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Select } from '@mlearn/ui/select';
import { TextField } from '@mlearn/ui/text-field';
import { Badge } from '@mlearn/ui/badge';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { follow, RuntimeError } from '@mlearn/runtime-client';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { Inspector, knowledgeState, type Inspection } from '../inspector';
import { around, lookUpScene, reads, useMeetings } from '../meeting';
import { LinguisticWord, LanguageScope, WritingNotice, languageOption, meaningLine, openingLanguage, useLanguageLook } from '../linguistic';
import { useDrawnWriting } from '@mlearn/ui/writing';
import {
  CollectionFilters, CollectionSelectionBar, CollectionSelectionStatus, CollectionSelectionToggle,
  useCollectionBulkActions, useCollectionSelection,
} from '../collection';
import { ActivityCapsule, ActivityNavigation } from '../navigation';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { divider, surface } from '@mlearn/ui/surface';
import { text, type Phrase } from '@mlearn/texts';
import { ProgressView } from './ProgressView';

const preparationLabel: Record<CollectionPreparationStatus['phase'], Phrase> = {
  preparing: text('knowledge.preparing'), cancelling: text('state.stopping'), succeeded: text('knowledge.ready'), cancelled: text('knowledge.preparationStopped'), failed: text('knowledge.preparationFailed'),
};

export function KnowledgeScreen() {
  const host = useRuntime();
  const router = useRouter();
  const params = useLocalSearchParams<{ packageId?: string; view?: string }>();
  // The view lives in the URL, so a reload or a link reopens Progress.
  const view = params.view === 'progress' ? 'progress' : 'words';
  const compact = useWindowDimensions().width < 700;
  const touch = useFormFactor() !== 'desktop';
  const [packages, setPackages] = useState<PluginSummary[]>([]);
  const [languagesLoaded, setLanguagesLoaded] = useState(false);
  const [opening, setOpening] = useState('');
  const [chosen, setPackageId] = useState(typeof params.packageId === 'string' ? params.packageId : '');
  const packageId = chosen || opening;
  const appliedRoutePackage = useRef(params.packageId);
  const openReview = () => router.push({ pathname: '/review', params: packageId ? { packageId } : {} });
  // Progress may cover every language; Words always shows one.
  const [everyLanguage, setEveryLanguage] = useState(false);
  const [search, setSearch] = useState('');
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState<CollectionSort>('default');
  const [entityKind, setEntityKind] = useState('');
  const [layout, setLayout] = useState<'list' | 'grid'>('list');
  const [viewOptions, setViewOptions] = useState(false);
  const [filter, setFilter] = useState<CollectionFilter>({ kind: 'all', filters: [] });
  const [after, setAfter] = useState<string | null>(null);
  const [result, setResult] = useState<CollectionResult | null>(null);
  const [described, setDescribed] = useState<{ packageId: string; value: Description } | null>(null);
  const description = described?.packageId === packageId ? described.value : null;
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  const [inspection, setInspection] = useState<Inspection | null>(null);
  const meetings = useMeetings(host.available ? host.client : null);
  const writing = useDrawnWriting(useLanguageLook(packageId).writing);
  const [practiceCapability, setPracticeCapability] = useState('');
  const [practicePending, setPracticePending] = useState(false);
  const [practiceError, setPracticeError] = useState<Failure | null>(null);
  const practiceCommand = useRef<ReviewCommand | null>(null);
  const practiceFlight = useRef(false);
  const [preparation, setPreparation] = useState<CollectionPreparationStatus | null>(null);
  const preparing = useRef<CollectionPreparationCommand | null>(null);
  // The preparation whose own final result has arrived; later progress reads for it are stale.
  const finished = useRef<string | null>(null);
  const owner = useRef<object | null>(null);
  const heading = useRef<NativeText>(null);
  const inspectionChanged = useRef(false);
  const loadedQuery = useRef('');
  const queryKey = JSON.stringify([packageId, query, filter, entityKind, sort, after]);
  useEffect(() => {
    if (appliedRoutePackage.current === params.packageId) return;
    appliedRoutePackage.current = params.packageId;
    if (typeof params.packageId !== 'string' || params.packageId === packageId) return;
    setAfter(null); setFilter({ kind: 'all', filters: [] }); setEntityKind('');
    setPackageId(params.packageId);
  }, [params.packageId, packageId]);
  // Without a choice made here, the screen follows the language being learned, and filters belong to a language.
  useEffect(() => {
    if (chosen) return;
    setAfter(null); setFilter({ kind: 'all', filters: [] }); setEntityKind('');
  }, [opening, chosen]);
  const collectionQuery = useMemo<CollectionQuery>(() => ({
    packageId, surface: 'knowledge', filter: { kind: 'all', filters: [
      { kind: 'text', text: query }, filter,
      ...(entityKind ? [{ kind: 'entity_kind' as const, id: entityKind }] : []),
    ] }, sort, after: null,
  }), [packageId, query, filter, entityKind, sort]);
  const currentResult = loadedQuery.current === queryKey ? result : null;
  const page = currentResult?.state === 'ready' ? currentResult.page : null;
  const visibleItems = useMemo<CollectionItemId[]>(() => page?.items.flatMap(item => item.kind === 'target'
    ? [{ kind: 'target' as const, targetId: item.target.summary.targetId }] : []) ?? [], [page]);
  const selection = useCollectionSelection(host.available ? host.client : null, collectionQuery, visibleItems);
  const bulk = useCollectionBulkActions({ client: host.available ? host.client : null, selection: selection.selection,
    blocked: selection.blocked, onChanged: () => { setAfter(null); setReload(value => value + 1); } });
  useFocusEffect(useCallback(() => {
    if (!host.available) return;
    const scope = {};
    owner.current = scope;
    void Promise.all([host.client.snapshot(), host.client.currentCollectionPreparation()]).then(([snapshot, status]) => {
      if (owner.current !== scope) return;
      const languages = snapshot.installedPlugins.filter(item => item.capabilities.includes('read'));
      setPackages(languages); setLanguagesLoaded(true);
      // An explicit unavailable scope stays selected until the user replaces it.
      setOpening(openingLanguage(snapshot, languages));
      setPreparation(status);
    }).catch((cause: unknown) => {
      if (owner.current === scope) setError(failure(cause, text('language.listLost')));
    });
    return () => { if (owner.current === scope) owner.current = null; };
  }, [host]));
  useFocusEffect(useCallback(() => {
    if (!host.available || !packageId) return;
    let active = true;
    void host.client.describeLanguage(packageId).then(value => {
      if (active) setDescribed({ packageId, value });
    }).catch((cause: unknown) => {
      if (active) setError(failure(cause, text('language.detailsLost')));
    });
    return () => { active = false; };
  }, [host, packageId, reload]));
  useFocusEffect(useCallback(() => {
    if (!host.available || !packageId) return;
    let active = true;
    setPending(true); setError(null);
    // Refreshing an unchanged page must preserve the Inspector's real trigger
    // and focus anchor. A different query must never display the old rows.
    if (loadedQuery.current !== queryKey) {
      loadedQuery.current = queryKey; setResult(null);
    }
    void host.client.collection({ ...collectionQuery, after }).then(value => {
      if (active) setResult(value);
    })
      .catch((cause: unknown) => { if (active) setError(failure(cause, text('knowledge.listLost'))); })
      .finally(() => { if (active) setPending(false); });
    return () => { active = false; };
  }, [host, packageId, collectionQuery, after, queryKey, reload]));
  useEffect(() => { setInspection(null); }, [packageId, query, filter, entityKind, sort, after]);
  useEffect(() => { setPracticeCapability(''); }, [packageId]);
  async function practice() {
    if (!host.available || !owner.current || practiceFlight.current) return;
    const scope = owner.current;
    practiceFlight.current = true;
    try {
      let command = practiceCommand.current;
      if (command === null) {
        const selected = selection.selection;
        if (!selected || selected.targetCount === 0 || selected.materialCount !== 0 || !practiceChoice) return;
        command = host.client.prepareReviewStart({
          kind: 'collection_practice', selectionId: selected.id, capabilities: [practiceChoice],
        });
        practiceCommand.current = command;
      }
      setPracticePending(true); setPracticeError(null);
      const committed = await host.client.review(command);
      if (owner.current !== scope) return;
      practiceCommand.current = null;
      router.navigate({ pathname: '/review', params: { sessionId: committed.session.id } });
    } catch (cause) {
      if (owner.current !== scope) return;
      // A rejected choice is final: resending it cannot succeed, so the learner changes the choice instead.
      const rejected = cause instanceof RuntimeError && cause.code === 'invalid_review';
      if (rejected) practiceCommand.current = null;
      setPracticeError(failure(cause, rejected
        ? text('practice.rejected')
        : text('practice.didNotStart')));
    } finally {
      practiceFlight.current = false;
      setPracticePending(false);
    }
  }
  async function prepare() {
    if (!host.available || preparing.current || !packageId) return;
    const scope = owner.current;
    const command = host.client.prepareCollection(packageId);
    preparing.current = command;
    setPreparation({ command, phase: 'preparing', processed: 0, total: null, message: null });
    setError(null);
    try {
      const status = await host.client.prepareCollectionCatalog(command);
      finished.current = command.commandId;
      if (scope && owner.current === scope) {
        setPreparation(status);
        setAfter(null); setReload(value => value + 1);
      }
    } catch (cause) {
      if (scope && owner.current === scope) setError(failure(cause, text('knowledge.collectionNotPrepared')));
    } finally { if (preparing.current === command) preparing.current = null; }
  }
  function prepared(status: CollectionPreparationStatus | null) {
    setPreparation(status);
    if (status?.phase === 'succeeded') { setAfter(null); setReload(value => value + 1); }
  }
  async function cancelPreparation() {
    if (!host.available || !preparation) return;
    const scope = owner.current;
    try {
      const status = await host.client.cancelCollectionPreparation(preparation.command.commandId);
      if (scope && owner.current === scope) prepared(status);
    } catch (cause) {
      if (scope && owner.current === scope) setError(failure(cause, text('knowledge.notCancelled')));
    }
  }
  // Levels are package data; a package without them gets no empty Level column.
  const showLevels = !!description?.catalog?.levels.length;
  const narrowed = query !== '' || entityKind !== '' || !(filter.kind === 'all' && filter.filters.length === 0);
  function clearSearch() {
    setSearch(''); setQuery(''); setEntityKind(''); setFilter({ kind: 'all', filters: [] }); setAfter(null);
  }
  // Practice offers only what every selected target on this page supports; the runtime owns the final check.
  const selectedTargets = page?.items.flatMap(item => item.kind === 'target'
    && selection.selected({ kind: 'target', targetId: item.target.summary.targetId }) ? [item.target] : []) ?? [];
  const practiceOptions = description?.abilities.filter(capability =>
    selectedTargets.every(target => !!target.main[capability.id])) ?? [];
  const practiceChoice = practiceOptions.some(option => option.id === practiceCapability) ? practiceCapability : '';
  const activePreparation = preparation?.phase === 'preparing' || preparation?.phase === 'cancelling';
  // Preparation runs as one long native command. One that this screen did not start (after a reload or remount) is
  // followed to its end as well.
  const preparationId = activePreparation ? preparation.command.commandId : null;
  useEffect(() => {
    if (!host.available || !preparationId) return;
    const left = new AbortController();
    const { client } = host;
    void follow(client, 'word_list', () => client.collectionPreparationStatus(preparationId), {
      signal: left.signal,
      told: status => {
        // The command itself has returned, and what it said is newer.
        if (finished.current === preparationId) return 'done';
        prepared(status);
        return status?.phase === 'preparing' || status?.phase === 'cancelling' ? undefined : 'done';
      },
      failed: cause => setError(failure(cause, text('knowledge.preparationLost'))),
      recovered: () => setError(null),
    });
    return () => left.abort();
  }, [host, preparationId]);
  const progress = view === 'progress';
  const languageControl = !packages.length ? null : <Select label={text('knowledge.language')} size="compact"
    value={progress && everyLanguage ? '*' : packageId}
    options={[...progress ? [{ value: '*', label: text('language.all') }] : [], ...packages.map(item => languageOption(item)).map(item => ({ ...item,
      label: progress && narrowed && item.value === packageId ? text('progress.matchingWords', { language: item.label }) : item.label }))]}
    onValueChange={value => {
      setEveryLanguage(value === '*');
      if (value === '*' || value === packageId) return;
      setAfter(null); setFilter({ kind: 'all', filters: [] }); setEntityKind(''); setPackageId(value);
      router.setParams({ packageId: value });
    }} />;
  const viewControl = <SegmentedControl value={view} options={[{ value: 'words', label: text('knowledge.words') }, { value: 'progress', label: text('progress.title') }]}
    onValueChange={value => router.setParams({ view: value === 'progress' ? 'progress' : undefined })} />;
  // Narrow headers keep only search; the view and language controls sit in the first body row.
  const bodyControls = compact ? <View style={styles.viewOptions}><Row>{viewControl}{languageControl}</Row></View> : null;
  const selectable = host.available && view === 'words' && packages.length > 0;
  const selectedTargetCount = selection.selection?.targetCount ?? 0;
  // Practice sits in the selection bar from the moment selection starts, so choosing items never moves the list.
  const practiceControls = <View style={styles.practice(compact)}>
    <View style={styles.practiceChoice(compact)}><Select label={text('practice.title')} value={practiceChoice} disabled={practicePending || !selectedTargetCount || !practiceOptions.length}
      options={[{ value: '', label: practiceOptions.length ? text('practice.choose') : text('practice.nothing') },
        ...practiceOptions.map(capability => ({ value: capability.id, label: capability.label }))]}
      onValueChange={value => {
        // A new choice replaces a failed start; Retry only ever resends the choice shown.
        practiceCommand.current = null; setPracticeError(null); setPracticeCapability(value);
      }} /></View>
    <Button label={text('practice.selected')} size="compact"
      accessibilityHint={!selectedTargetCount ? text('practice.needsWords') : !practiceChoice ? text('practice.needsChoice') : undefined}
      disabled={selection.blocked || practicePending || practiceCommand.current !== null || !practiceChoice || !selectedTargetCount}
      onPress={() => void practice()} />
    {practicePending || practiceError || practiceCommand.current
      ? <View style={styles.barNote}>
        {practicePending ? <Text accessibilityLiveRegion="polite">{text('practice.startingSelected')}</Text> : null}
        {practiceError ? <FailureNotice message={practiceError.message} detail={practiceError.detail} /> : null}
        {practiceCommand.current && !practicePending ? <Row>
          <Button label={text('action.retry')} size="compact" variant="secondary" onPress={() => void practice()} />
        </Row> : null}
      </View> : null}
  </View>;
  const viewSelects = <>
      <Select label={text('knowledge.order')} value={sort} size="compact" options={[
        { value: 'default', label: text('knowledge.orderDefault') },
        { value: 'label_ascending', label: text('knowledge.orderUp') },
        { value: 'label_descending', label: text('knowledge.orderDown') },
      ]} onValueChange={value => {
        const option = ['default', 'label_ascending', 'label_descending'] as const;
        const selected = option.find(item => item === value);
        if (selected) { setAfter(null); setSort(selected); }
      }} />
      {description?.catalog?.kinds.length ? <Select label={text('knowledge.kind')} value={entityKind}
        size="compact"
        options={[{ value: '', label: text('knowledge.allKinds') }, ...description.catalog.kinds.map(kind => ({ value: kind.id, label: kind.label }))]}
        onValueChange={value => { setAfter(null); setEntityKind(value); }} /> : null}
      <Select label={text('knowledge.layout')} value={layout} size="compact" options={[
        { value: 'list', label: text('knowledge.asList') }, { value: 'grid', label: text('knowledge.asGrid') },
      ]} onValueChange={value => { if (value === 'list' || value === 'grid') setLayout(value); }} />
  </>;
  const filters = host.available && packageId ? <CollectionFilters key={packageId} client={host.client} packageId={packageId}
    value={filter} onApply={value => { setAfter(null); setFilter(value); }} /> : null;
  const collectionError = error ? <View style={styles.notice}><FailureNotice message={error.message} detail={error.detail}>
    <Button label={text('knowledge.retry')} variant="secondary" onPress={() => setReload(value => value + 1)} /></FailureNotice></View> : null;
  // Words and one language's Progress both need its prepared list; while it is prepared, the live progress is the only status shown.
  const preparationNotice = <>
    {currentResult?.state === 'unavailable' && !activePreparation ? <View style={styles.notice}>
      {description?.catalog ? <Text>{text('knowledge.needsWords')}</Text>
        : description ? <FailureNotice message={text('knowledge.unavailable')} detail={currentResult.message} /> : null}
      {description?.catalog ? <Row><Button label={text('knowledge.prepare')} disabled={activePreparation || !packageId}
        onPress={() => void prepare()} /></Row> : null}
    </View> : null}
    {currentResult?.state === 'preparing' && !activePreparation ? <View style={styles.notice}>
      <Text>{text('knowledge.wordsNotReady', { done: currentResult.processed, all: currentResult.total })}</Text>
      <Row><Button label={text('knowledge.prepare')} disabled={activePreparation || !packageId} onPress={() => void prepare()} /></Row>
    </View> : null}
    {preparation?.command.packageId === packageId && !page ? <View style={styles.notice}>
      <Text accessibilityLiveRegion="polite">{preparation.total === null
        ? text('knowledge.preparation', { phase: preparationLabel[preparation.phase], done: preparation.processed })
        : text('knowledge.preparationOf', { phase: preparationLabel[preparation.phase], done: preparation.processed, all: preparation.total })}</Text>
      {preparation.message ? <FailureNotice message={preparation.phase === 'failed' ? text('knowledge.wordsNotPrepared') : text('knowledge.stoppedEarly')}
        detail={preparation.message} /> : null}
      {activePreparation ? <Row>
        <Button label={text('knowledge.cancelPreparation')} variant="quiet" onPress={() => void cancelPreparation()} />
      </Row> : null}
    </View> : null}
  </>;
  return <LanguageScope packageId={packageId}><AppShell contentInset="none"
    capsule={touch ? <ActivityCapsule active="knowledge" packageId={packageId} /> : undefined} header={<>
    <Row>
      <ActivityNavigation active="knowledge" packageId={packageId}>
        <Text ref={heading} variant="heading" accessibilityRole="header" accessible tabIndex={-1}>{text('place.knowledge')}</Text>
      </ActivityNavigation>
      {selectable ? <><View style={styles.headerSpace} /><CollectionSelectionToggle state={selection} /></> : null}
    </Row>
    {!compact || view === 'words' ? <Row>{!compact ? viewControl : null}
      {view === 'words' ? <><View style={styles.search}><TextField label={text('knowledge.search')} variant="search" placeholder={text('knowledge.search')} value={search} onChangeText={setSearch}
      onSubmitEditing={() => { setAfter(null); setQuery(search); }} /></View>
      <Button label={text('action.search')} icon="search" iconOnly={compact} size="compact" variant="secondary"
        disabled={pending} onPress={() => { setAfter(null); setQuery(search); }} /></> : null}
      {!compact ? languageControl : null}</Row> : null}
    {selectable && selection.enabled ? <CollectionSelectionBar state={selection} bulk={bulk} count={page?.count ?? 0}
      ready={!!page && !pending} surface="knowledge" scope={packageId || null} packages={packages}>{practiceControls}</CollectionSelectionBar> : null}
  </>}>
    {!host.available ? <View style={styles.notice}><Text accessibilityRole="alert">{host.reason}</Text></View>
    : progress ? <>{bodyControls}
      {everyLanguage || languagesLoaded && !packageId ? <ProgressView client={host.client} compact={compact} language={null} onReview={openReview} onClearSearch={clearSearch} />
        : page && description ? <ProgressView client={host.client} compact={compact} onReview={openReview} onClearSearch={clearSearch}
          language={{ query: collectionQuery, narrowed, capabilities: description.abilities }} />
        : <>{collectionError ?? (pending || !currentResult ? <View style={styles.notice}><Text>{text('progress.loading')}</Text></View> : null)}
          {preparationNotice}</>}
    </>
    : languagesLoaded && !packages.length ? <View style={styles.notice}>
      {compact ? <Row>{viewControl}</Row> : null}
      <Text>{text('knowledge.needsPackage')}</Text>
      <Row><Button label={text('language.getPackages')} icon="package"
        onPress={() => router.push({ pathname: '/settings', params: { section: 'languages' } })} /></Row>
    </View> : <>
      <View style={styles.viewOptions}>
      {compact ? <>
        <Row>{viewControl}{languageControl}
          <Button label={text('knowledge.view')} accessibilityLabel={text('knowledge.viewOptions')} variant="secondary" size="compact"
            icon={viewOptions ? 'chevronDown' : 'chevronRight'} accessibilityState={{ expanded: viewOptions }}
            onPress={() => setViewOptions(value => !value)} />
          {filters}</Row>
        {viewOptions ? <Row>{viewSelects}</Row> : null}
      </> : <Row><Text variant="caption" muted>{text('knowledge.view')}</Text>{viewSelects}{filters}</Row>}
      </View>
      <View style={styles.results} accessibilityLiveRegion="polite">
        <View style={styles.notice}>
          {page ? <Text variant="caption">{text('knowledge.entries', { count: page.count })}</Text> : null}
          <WritingNotice />
          <CollectionSelectionStatus state={selection} bulk={bulk} />
        </View>
        {pending ? <View style={styles.notice}><Text>{text('knowledge.loading')}</Text></View> : null}
        {collectionError}
        {preparationNotice}
        {page ? <>
          {!compact && layout === 'list' ? <View style={styles.columns}>
            <View style={styles.word(false)}><Text variant="caption">{text('knowledge.entry')}</Text></View>
            <View style={styles.meaning(false)}><Text variant="caption">{text('knowledge.meaning')}</Text></View>
            {showLevels ? <View style={styles.level(false)}><Text variant="caption">{text('knowledge.level')}</Text></View> : null}
            <View style={styles.knowledge(false)}><Text variant="caption">{text('state.known')}</Text></View>
          </View> : null}
          <View style={layout === 'grid' ? styles.grid : undefined}>
          {page.items.map(item => {
            if (item.kind !== 'target') return null;
            const target = item.target;
            // The first ability the item has, as in the Inspector: a grammar item has none of the usual ones.
            const link = description?.abilities.map(ability => target.main[ability.id]).find(Boolean);
            const state = item.knowledge.find(value => value.link === link)?.state;
            return <View key={target.summary.targetId} testID={`knowledge-target-${target.summary.targetId}`}
              style={layout === 'grid' ? styles.gridEntry : styles.entry(compact)}>
              <View style={layout === 'grid' ? styles.gridWord : styles.word(compact)}><LinguisticWord text={target.summary.title} presentation={target.summary.presentation}
                variant={layout === 'grid' ? 'entryTitle' : 'listTitle'}
                activation={{ layout: layout === 'grid' ? 'tile' : 'inline', status: link ? state ?? 'untracked' : 'unavailable', inspectionMode: 'click', onActivate: anchor => {
                  inspectionChanged.current = false;
                  const listed = layout === 'list';
                  const word = { sourceForm: target.summary.title, words: [{ item: target.summary.targetId, seen: [], link: link ?? null }], sourceAnchor: null,
                    ...around({ sound: reads(target.summary) || listed && !!target.summary.sound, meaning: listed && !!target.summary.summary }) };
                  setInspection({
                  ...word, context: '', openedAt: meetings.opened(lookUpScene('knowledge', packageId, writing, word)),
                  anchor: { ...anchor, restoreFocus: () => {
                    if (!inspectionChanged.current) { anchor.restoreFocus(); return; }
                    if (Platform.OS === 'web') heading.current?.focus();
                    else {
                      const tag = findNodeHandle(heading.current);
                      if (tag) AccessibilityInfo.setAccessibilityFocus(tag);
                    }
                  } }, packageRevision: page.packageRevision ?? undefined,
                }); } }} />
                {layout === 'list' && target.summary.sound && !target.summary.presentation?.readings.length
                  ? <Text variant="caption" muted writing>{target.summary.sound}</Text> : null}
              </View>
              {layout === 'list' ? <>
                <View style={styles.meaning(compact)}><Text numberOfLines={compact ? 3 : 2}>{target.summary.summary === null ? null : meaningLine(target.summary.summary)}</Text></View>
                {showLevels ? <View style={styles.level(compact)}><Text variant="caption">{target.levels.map(level => level.level).join(' · ') || '—'}</Text></View> : null}
              </> : null}
              {layout === 'list' || selection.enabled ? <View style={layout === 'grid' ? styles.gridSelection : styles.knowledge(compact)}>
                {selection.enabled ? <Button label={text('action.select')} accessibilityLabel={text('action.selectWord', { word: target.summary.title })}
                  variant="secondary" size="compact" disabled={!selection.canToggle}
                  accessibilityState={{ selected: selection.selected({ kind: 'target', targetId: target.summary.targetId }) }}
                  onPress={() => selection.toggle({ kind: 'target', targetId: target.summary.targetId })} /> : null}
                {layout === 'list' ? <>
                  {link ? (label => label ? <Badge label={label.label} state={label.tone} /> : null)(knowledgeState(state))
                    : <Text variant="caption">—</Text>}
                </> : null}
              </View> : null}
            </View>;
          })}
          </View>
          {!page.items.length ? <View style={styles.notice}><Row>
            <Text>{narrowed ? text('knowledge.noMatch') : text('knowledge.empty')}</Text>
            {narrowed ? <Button label={text('action.clearSearch')} size="compact" variant="secondary" onPress={clearSearch} /> : null}
          </Row></View> : null}
          {after !== null || page.next !== null ? <View style={styles.notice}><Row>
            <Button label={text('action.firstPage')} size="compact" variant="secondary" disabled={pending || after === null} onPress={() => setAfter(null)} />
            <Button label={text('action.nextPage')} size="compact" variant="secondary" disabled={pending || page.next === null} onPress={() => setAfter(page.next)} />
          </Row></View> : null}
        </> : null}
      </View>
      {inspection ? <Inspector inspection={inspection} packageId={packageId} client={host.client}
        onClose={() => {
          setInspection(null);
          // A claim can invalidate any cursor or change the sorted membership.
          // Keep the active Inspector intact, then reload at a real focus target.
          if (inspectionChanged.current) { setAfter(null); setReload(value => value + 1); }
        }} onChanged={async () => { inspectionChanged.current = true; }} /> : null}
    </>}
  </AppShell></LanguageScope>;
}

const styles = StyleSheet.create(theme => ({
  search: { flexGrow: 1, flexShrink: 1, minWidth: 220, maxWidth: '100%', flexBasis: 220 },
  viewOptions: { paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.small, gap: theme.spacing.small },
  headerSpace: { flexGrow: 1 },
  // On narrow screens Practice takes its own line in the selection bar, so the bar never wraps into a third row.
  practice: (compact: boolean) => ({ flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.compact,
    flexBasis: compact ? '100%' : undefined }),
  // Narrow: the choice shrinks (its label truncates) so it shares one line with Practise selected, as long as enough of
  // it can be read. The header has a bounded height, so a third line is for languages that need it.
  practiceChoice: (compact: boolean) => compact ? { flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 140 } : {},
  barNote: { flexBasis: '100%', gap: theme.spacing.small },
  results: { gap: 0 },
  // The collection page remains the only data window and AppShell owns scrolling.
  // Shared inline controls retain activation, Knowledge color and focus semantics.
  grid: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.tiny,
    paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.small },
  gridEntry: { minWidth: 96, maxWidth: '100%',
    gap: theme.spacing.tiny, ...surface(theme, 'inset') },
  gridWord: { minWidth: 0, alignSelf: 'stretch' },
  gridSelection: { alignItems: 'center', paddingHorizontal: theme.spacing.tiny, paddingBottom: theme.spacing.tiny },
  notice: { paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.compact, gap: theme.spacing.small },
  columns: { flexDirection: 'row', paddingHorizontal: theme.spacing.medium, paddingVertical: theme.spacing.compact,
    gap: theme.spacing.compact, ...surface(theme, 'bar', { edges: ['bottom'] }) },
  entry: (compact: boolean) => ({ flexDirection: compact ? 'column' : 'row', alignItems: compact ? 'stretch' : 'center',
    gap: compact ? theme.spacing.tiny : theme.spacing.compact, paddingHorizontal: theme.spacing.medium,
    paddingVertical: theme.spacing.compact, ...divider(theme, 'bottom') }),
  word: (compact: boolean) => ({ flex: compact ? undefined : 3, minWidth: 0, alignItems: 'flex-start' }),
  meaning: (compact: boolean) => ({ flex: compact ? undefined : 5, minWidth: 0 }),
  level: (compact: boolean) => ({ width: compact ? undefined : 80, minWidth: 0 }),
  knowledge: (compact: boolean) => ({ flex: compact ? undefined : 2.5, minWidth: 0, alignItems: 'flex-start' }),
}));
