import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { AccessibilityInfo, findNodeHandle, Platform, View, useWindowDimensions, type Text as NativeText } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useFocusEffect, useLocalSearchParams, useRouter } from 'expo-router';
import { useIsFocused } from 'expo-router/react-navigation';
import type { CollectionFilter, CollectionItemId, CollectionQuery, CollectionResult, CollectionSort, Material, MaterialContent, PluginSummary } from '@mlearn/contracts';
import { AppShell, Panel, Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { Select } from '@mlearn/ui/select';
import { Badge } from '@mlearn/ui/badge';
import { Dialog } from '@mlearn/ui/dialog';
import { Menu } from '@mlearn/ui/menu';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { MaterialEditor, type MaterialEditorHandle } from './MaterialEditor';
import { MaterialProposalReview } from './MaterialProposalReview';
import { emptyMaterial } from './content';
import {
  CollectionFilters, CollectionSelectionBar, CollectionSelectionStatus, CollectionSelectionToggle,
  useCollectionBulkActions, useCollectionSelection,
} from '../collection';
import { ActivityCapsule, ActivityNavigation } from '../navigation';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { MaterialOrigins } from '../exchange';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import { LanguageScope, WritingNotice, languageOption, openingLanguage, useWritingOf } from '../linguistic';
import { MissingSource, isSourceMissing } from '../source-entry';

const orders = [
  { value: 'default', label: text('knowledge.orderDefault') },
  { value: 'label_ascending', label: text('material.orderUp') },
  { value: 'label_descending', label: text('material.orderDown') },
] as const;

type MaterialWindow = {
  readonly query: CollectionQuery;
  readonly next: string | null;
  readonly previous: string | null;
};
type MaterialStep = {
  readonly query: CollectionQuery;
  readonly backwards: boolean;
};

function focus(target: View | NativeText | null | undefined) {
  if (Platform.OS === 'web') target?.focus();
  else {
    const tag = findNodeHandle(target ?? null);
    if (tag) AccessibilityInfo.setAccessibilityFocus(tag);
  }
}

export function MaterialScreen() {
  const { theme } = useUnistyles();
  const compact = useWindowDimensions().width < 700;
  const touch = useFormFactor() !== 'desktop';
  const [viewOptions, setViewOptions] = useState(false);
  const [gridWidth, setGridWidth] = useState(0);
  const columns = Math.max(1, Math.floor((gridWidth + theme.spacing.medium) / (280 + theme.spacing.medium)));
  const tileWidth = gridWidth ? (gridWidth - (columns - 1) * theme.spacing.medium) / columns : undefined;
  const host = useRuntime();
  const router = useRouter();
  const focused = useIsFocused();
  const params = useLocalSearchParams<{ sourceId?: string; id?: string }>();
  const sourceId = typeof params.sourceId === 'string' ? params.sourceId : null;
  const [sourceOnly, setSourceOnly] = useState(true);
  const [search, setSearch] = useState('');
  const [query, setQuery] = useState('');
  const [after, setAfter] = useState<string | null>(null);
  const [includeExcluded, setIncludeExcluded] = useState(false);
  const [assigned, setAssigned] = useState(false);
  const [starting, setStarting] = useState(false);
  const [result, setResult] = useState<CollectionResult | null>(null);
  const [sort, setSort] = useState<CollectionSort>('default');
  const [collectionPackageId, setCollectionPackageId] = useState<string | null>(null);
  const [filter, setFilter] = useState<CollectionFilter>({ kind: 'all', filters: [] });
  const page = result?.state === 'ready' ? result.page : null;
  const assignments = useMemo(() => new Map(page?.assignments?.map(item => [item.materialId, item] as const)), [page]);
  const [packages, setPackages] = useState<PluginSummary[]>([]);
  const [startLanguage, setStartLanguage] = useState('');
  const [chosen, setPackageId] = useState('');
  const packageId = packages.some(item => item.id === chosen) ? chosen : startLanguage;
  const [editor, setEditor] = useState<{ key: string; content: MaterialContent; material?: Material; trigger: string | null;
    items: readonly { value: string; language: string; label: string }[]; window: MaterialWindow | null; returnToOrigin: boolean } | null>(null);
  const editorActions = useRef<MaterialEditorHandle>(null);
  const currentItems = useRef<readonly { value: string; language: string; label: string }[]>([]);
  const currentWindow = useRef<MaterialWindow | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [pending, setPending] = useState(false);
  const [opening, setOpening] = useState<{ id: string; pending: boolean; error: Failure | null; trigger: string | null;
    returnToOrigin: boolean; step?: MaterialStep } | null>(null);
  const [returning, setReturning] = useState<{
    material: Material; location: string; pending: boolean; error: Failure | null; missing?: boolean;
  } | null>(null);
  const [reload, setReload] = useState(0);
  const [proposalsOpen, setProposalsOpen] = useState(false);
  const [proposalSeed, setProposalSeed] = useState<Material | null>(null);
  const proposalTrigger = useRef<View>(null);
  const proposalFocus = useRef<View | null>(null);
  const owner = useRef<object | null>(null);
  const openRequest = useRef<object | null>(null);
  const returnRequest = useRef<{ location: string } | null>(null);
  const triggers = useRef(new Map<string, View>());
  const collectionHeading = useRef<NativeText>(null);
  const loadedQuery = useRef('');
  // Keep provenance across focus reads: the retained bookmark still contains
  // its pre-edit revision even after an explicit native refresh succeeds.
  const refreshQuery = useRef<string | null>(null);
  const queryKey = JSON.stringify([after, query, filter, collectionPackageId, sort, sourceId, sourceOnly, includeExcluded, assigned]);
  const restore = useRef<string | null>(null);
  const collectionQuery = useMemo<CollectionQuery>(() => {
    const filters: CollectionFilter[] = [filter];
    if (assigned) filters.push({ kind: 'material', state: 'assigned' });
    if (query) filters.push({ kind: 'text', text: query });
    if (!includeExcluded) filters.push({ kind: 'material', state: 'not_excluded' });
    if (sourceOnly && sourceId) filters.push({ kind: 'source', sourceId });
    return { packageId: collectionPackageId, surface: 'material', filter: { kind: 'all', filters }, sort, after: null };
  }, [filter, query, includeExcluded, assigned, sourceOnly, sourceId, collectionPackageId, sort]);
  const writingOf = useWritingOf();
  const visibleItems = useMemo<CollectionItemId[]>(() => page?.items.flatMap(item => item.kind === 'material'
    ? [{ kind: 'material' as const, id: item.material.id }] : []) ?? [], [page]);
  const selection = useCollectionSelection(host.available ? host.client : null, collectionQuery, visibleItems);
  const bulk = useCollectionBulkActions({ client: host.available ? host.client : null, selection: selection.selection,
    blocked: selection.blocked, onChanged: () => { setAfter(null); setReload(value => value + 1); } });
  currentItems.current = page?.items.flatMap(item => item.kind === 'material'
    ? [{ value: item.material.id, language: item.material.content.packageId, label: item.material.content.phrase || item.material.id }] : []) ?? [];
  currentWindow.current = page && loadedQuery.current === queryKey
    ? { query: { ...collectionQuery, after }, next: page.next, previous: page.previous } : null;
  useLayoutEffect(() => {
    if (!page?.items.length) return;
    setEditor(previous => previous && !previous.items.length
      ? { ...previous, items: currentItems.current, window: currentWindow.current } : previous);
  }, [page, editor?.key]);
  useLayoutEffect(() => {
    if (!editor && restore.current) {
      focus(triggers.current.get(restore.current) ?? collectionHeading.current);
      restore.current = null;
    }
  }, [editor?.key]);
  useFocusEffect(useCallback(() => {
    if (!host.available) return;
    const left = new AbortController();
    const { signal } = left;
    setPending(true); setError(null);
    if (loadedQuery.current !== queryKey) setResult(null);
    void Promise.all([
      refreshQuery.current === queryKey
        ? host.client.refreshMaterialCollection({ ...collectionQuery, after })
        : host.client.collection({ ...collectionQuery, after }, signal),
      host.client.snapshot(signal),
    ]).then(([value, snapshot]) => {
      if (signal.aborted) return;
      const languages = snapshot.installedPlugins.filter(item => item.capabilities.includes('read'));
      setResult(value); setPackages(languages); loadedQuery.current = queryKey;
      setStartLanguage(openingLanguage(snapshot, languages));
    }).catch((cause: unknown) => {
      if (!signal.aborted) setError(failure(cause, text('material.listLost')));
    }).finally(() => { if (!signal.aborted) setPending(false); });
    return () => left.abort();
  }, [host, after, collectionQuery, reload, queryKey]));
  const open = useCallback(async (id: string, trigger: string | null, returnToOrigin = false, step?: MaterialStep) => {
    if (!host.available || openRequest.current) return;
    const scope = owner.current;
    const request = {}; openRequest.current = request;
    setOpening({ id, trigger, returnToOrigin, step, pending: true, error: null });
    try {
      let window: MaterialWindow | null = null;
      let items: readonly { value: string; language: string; label: string }[] | null = null;
      let material: Material;
      if (step) {
        // The editor keeps one bounded window, independent of the originating
        // collection's bookmark and scroll. Only Rust interprets these cursors.
        const value = await host.client.refreshMaterialCollection(step.query);
        switch (value.state) {
          case 'preparing': throw new Error(`Preparing collection: ${value.processed} of ${value.total}`);
          case 'unavailable': throw new Error(value.message);
          case 'ready': {
            const materials = value.page.items.flatMap(item => item.kind === 'material' ? [item.material] : []);
            const selected = step.backwards ? materials.at(-1) : materials[0];
            if (!selected) throw new Error('No Material remains in this collection window.');
            material = selected;
            items = materials.map(item => ({ value: item.id, language: item.content.packageId, label: item.content.phrase || item.id }));
            window = { query: step.query, next: value.page.next, previous: value.page.previous };
            break;
          }
        }
      } else material = await host.client.material(id);
      if (scope && owner.current === scope && openRequest.current === request) {
        if (returnRequest.current?.location === 'editor') returnRequest.current = null;
        setReturning(previous => previous?.location === 'editor' ? null : previous);
        editorActions.current?.replace(material);
        setEditor(previous => ({ key: previous?.key ?? `${id}:${material.revision}`, material, content: material.content,
          trigger: previous ? previous.trigger : trigger, items: (items ?? previous?.items ?? currentItems.current)
            .map(item => item.value === material.id ? { ...item, label: material.content.phrase || material.id } : item),
          window: step ? window : previous ? previous.window : currentWindow.current,
          returnToOrigin: previous?.returnToOrigin ?? returnToOrigin }));
        setOpening(null);
        // Consume this entry intent. Keeping an old route id would reopen it
        // after a later in-dialog switch and management-route round trip.
        router.setParams({ id: undefined });
      }
    } catch (cause) {
      if (owner.current === scope && openRequest.current === request)
        setOpening({ id, trigger, returnToOrigin, step, pending: false, error: failure(cause, text('material.notOpened')) });
    } finally { if (openRequest.current === request) openRequest.current = null; }
  }, [host, router]);
  const requestOpen = useCallback((id: string, trigger: string | null, returnToOrigin = false, step?: MaterialStep) => {
    const scope = owner.current;
    const proceed = () => { if (scope && owner.current === scope) void open(id, trigger, returnToOrigin, step); };
    if (editorActions.current) editorActions.current.requestLeave(proceed);
    else proceed();
  }, [open]);
  useFocusEffect(useCallback(() => {
    if (!host.available) return;
    const scope = {}; owner.current = scope;
    if (typeof params.id === 'string') requestOpen(params.id, null, true);
    return () => {
      if (owner.current === scope) {
        owner.current = null; openRequest.current = null; returnRequest.current = null;
        setOpening(null); setReturning(null);
      }
    };
  }, [host, params.id, requestOpen]));
  function closeEditor() {
    const returnToOrigin = editor?.returnToOrigin;
    restore.current = editor?.trigger ?? null;
    router.setParams({ id: undefined });
    openRequest.current = null; setOpening(null);
    if (returning?.location === 'editor') { returnRequest.current = null; setReturning(null); }
    setEditor(null);
    if (returnToOrigin && router.canGoBack()) router.back();
  }
  async function returnSource(material: Material, location: string) {
    if (!host.available || returnRequest.current) return;
    const scope = owner.current;
    const request = { location }; returnRequest.current = request;
    setReturning({ material, location, pending: true, error: null });
    try {
      const result = await host.client.returnMaterialSource(material.id);
      if (scope && owner.current === scope && returnRequest.current === request) {
        setReturning(null);
        if (result.type === 'conversation_material_source') {
          router.push({ pathname: '../messenger', params: {
            id: result.conversation.id, messageId: result.message.id,
            messageSequence: String(result.message.sequence), materialId: material.id,
          } });
        } else {
          router.push({ pathname: result.type === 'material_source' ? '/watch' : '../reader',
            params: { id: result.window.source.id, materialId: material.id } });
        }
      }
    } catch (cause) {
      if (owner.current === scope && returnRequest.current === request)
        setReturning({ material, location, pending: false, missing: isSourceMissing(cause),
          error: failure(cause, text('material.sourceNotOpened')) });
    } finally { if (returnRequest.current === request) returnRequest.current = null; }
  }
  function openStatus(id: string) {
    return opening?.id === id ? <>
      {opening.pending ? <Text accessibilityLiveRegion="polite">{text('material.opening')}</Text> : null}
      {opening.error ? <FailureNotice message={opening.error.message} detail={opening.error.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('material.retryOpening')}
          onPress={() => requestOpen(opening.id, opening.trigger, opening.returnToOrigin, opening.step)} /></FailureNotice> : null}
    </> : null;
  }
  function returnStatus(location: string) {
    return returning?.location === location ? <>
      {returning.pending ? <Text accessibilityLiveRegion="polite">{text('source.returning')}</Text> : null}
      {/* A source that is not on this device is found again here, not retried. */}
      {returning.missing && returning.material.content.source ? <MissingSource anchor={returning.material.content.source}
        onLocated={() => void returnSource(returning.material, location)} onSkip={() => setReturning(null)} />
      : returning.error ? <FailureNotice message={returning.error.message} detail={returning.error.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('source.retryReturn')} onPress={() => void returnSource(returning.material, location)} /></FailureNotice> : null}
    </> : null;
  }
  const editorItems = editor?.material && !editor.items.some(item => item.value === editor.material?.id)
    ? [...editor.items, { value: editor.material.id, language: editor.material.content.packageId, label: editor.material.content.phrase || editor.material.id }]
    : editor?.items ?? [];
  const editorIndex = editorItems.findIndex(item => item.value === editor?.material?.id);
  function stepEditor(backwards: boolean) {
    if (!editor) return;
    const item = editorItems[editorIndex + (backwards ? -1 : 1)];
    if (item) requestOpen(item.value, editor.trigger);
    else {
      const bookmark = backwards ? editor.window?.previous : editor.window?.next;
      if (bookmark && editor.window && editor.material)
        requestOpen(editor.material.id, editor.trigger, editor.returnToOrigin,
          { query: { ...editor.window.query, after: bookmark }, backwards });
    }
  }
  const listStatus = pending || error || result?.state === 'preparing' || result?.state === 'unavailable' ? <View style={styles.notice}>
    {pending ? <Text accessibilityLiveRegion="polite">{text('material.loading')}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail}><Button label={text('action.retry')} accessibilityLabel={text('material.retryList')} variant="secondary"
      onPress={() => {
        if (refreshQuery.current !== queryKey) setAfter(null);
        setReload(value => value + 1);
      }} /></FailureNotice> : null}
    {result?.state === 'preparing' ? <Text accessibilityLiveRegion="polite">{text('collection.preparing', { done: result.processed, all: result.total })}</Text> : null}
    {result?.state === 'unavailable' ? <Text accessibilityRole="alert">{result.message}</Text> : null}
  </View> : null;
  const collectionLanguage = <Select label={text('material.listLanguage')} value={collectionPackageId ?? '*'} size="compact"
    options={[{ value: '*', label: text('language.all') }, ...packages.map(item => languageOption(item))]}
    onValueChange={value => {
      setAfter(null); setFilter({ kind: 'all', filters: [] }); setCollectionPackageId(value === '*' ? null : value);
    }} />;
  const startNew = () => {
    if (returnRequest.current?.location === 'editor') returnRequest.current = null;
    setReturning(previous => previous?.location === 'editor' ? null : previous);
    setEditor({ key: `manual:${Date.now()}`, content: emptyMaterial(packageId), trigger: 'add',
      items: currentItems.current, window: currentWindow.current, returnToOrigin: false });
  };
  const addMaterial = <Button label={text('material.add')} icon="plus" iconOnly={compact} size="compact"
    testID="material-add" ref={node => { if (node) triggers.current.set('add', node); else triggers.current.delete('add'); }}
    disabled={!packageId || !!opening?.pending} onPress={startNew} />;
  // "This source only" narrows the list only when Material was opened from a source.
  const narrowed = query !== '' || !(filter.kind === 'all' && filter.filters.length === 0) || sourceId !== null && sourceOnly || assigned;
  const listControls = host.available ? <>
    {page ? <Text variant="caption" muted>{text('material.shown', { shown: page.items.length, count: page.count })}</Text> : null}
    <Button label={text('material.refresh')} icon="sync" iconOnly variant="quiet" size="compact" disabled={pending}
      onPress={() => { setAfter(null); setReload(value => value + 1); }} />
    <Button ref={proposalTrigger} label={text('proposal.reviewAll')} variant="secondary" size="compact" onPress={() => {
      proposalFocus.current = proposalTrigger.current;
      setProposalSeed(null); setProposalsOpen(true);
    }} />
    {page?.assignments || assigned ? <Button label={text('managed.assignments')} variant="secondary" size="compact"
      icon={assigned ? 'check' : undefined}
      accessibilityState={{ selected: assigned }} onPress={() => { setAfter(null); setAssigned(value => !value); }} /> : null}
  </> : null;
  const viewControls = <>
    <Select label={text('material.order')} value={sort} options={orders} size="compact" onValueChange={value => {
      const selected = orders.find(item => item.value === value);
      if (selected) { setAfter(null); setSort(selected.value); }
    }} />
    {/* Toggles carry their state as a check, like every other on/off chip. */}
    <Button label={text('material.includeExcluded')} variant="secondary" size="compact" icon={includeExcluded ? 'check' : undefined}
      accessibilityState={{ selected: includeExcluded }}
      onPress={() => { setAfter(null); setIncludeExcluded(value => !value); }} />
    {sourceId ? <Button label={text('material.thisSourceOnly')} variant="secondary" size="compact" icon={sourceOnly ? 'check' : undefined}
      accessibilityState={{ selected: sourceOnly }}
      onPress={() => { setAfter(null); setSourceOnly(value => !value); }} /> : null}
  </>;
  const filters = host.available ? <CollectionFilters key={collectionPackageId ?? '*'} client={host.client} packageId={collectionPackageId}
    sourceId={sourceId} value={filter} onApply={value => { setAfter(null); setFilter(value); }} /> : null;
  const clearSearch = () => {
    setSearch(''); setQuery(''); setFilter({ kind: 'all', filters: [] });
    setSourceOnly(false); setAssigned(false); setAfter(null);
  };
  // Material of all languages mixes them, so there only a single installed language is certain.
  const language = collectionPackageId ?? (packages.length === 1 ? packages[0].id : null);
  const shownMaterial = page?.items.flatMap(item => item.kind === 'material' ? [{ packageId: item.material.content.packageId,
    text: [item.material.content.sound, item.material.content.phrase, item.material.content.meaning, item.material.content.context].join(' ') }] : []) ?? [];
  return <LanguageScope packageId={language}><AppShell contentInset="none"
    capsule={touch ? <ActivityCapsule active="material" packageId={packageId} /> : undefined} header={<>
    <Row>
      <ActivityNavigation active="material" packageId={packageId}>
        <Text ref={collectionHeading} variant="heading" accessibilityRole="header" accessible tabIndex={-1}>{text('place.material')}</Text>
      </ActivityNavigation>
    {host.available ? <>
      <View style={styles.headerSpace} />
      {packages.length > 1 ? <Select label={text('material.newLanguage')} value={packageId} size="compact"
        options={packages.map(item => languageOption(item))}
        onValueChange={setPackageId} /> : null}
      <CollectionSelectionToggle state={selection} />
      {!compact ? addMaterial : null}
    </> : null}
    </Row>
    {host.available ? <Row>
      <View style={styles.search}><TextField label={text('material.search')} testID="material-search" value={search}
        placeholder={text('material.search')} onChangeText={setSearch} maxLength={2048} variant="search"
        onSubmitEditing={() => { setAfter(null); setQuery(search); setReload(value => value + 1); }} /></View>
      <Button label={text('action.search')} accessibilityLabel={text('material.search')} testID="material-search-submit" icon="search" iconOnly={compact}
        size="compact" variant="secondary" disabled={pending}
        onPress={() => { setAfter(null); setQuery(search); setReload(value => value + 1); }} />
      {compact ? addMaterial : collectionLanguage}
    </Row> : null}
  </>} headerActions={host.available && selection.enabled ? <CollectionSelectionBar state={selection} bulk={bulk} count={page?.count ?? 0}
      ready={!!page && !pending} surface="material" scope={collectionPackageId} packages={packages} /> : null}>
    {!host.available ? <View style={styles.notice}><Text accessibilityRole="alert">{host.reason}</Text></View> : <>
      <View style={styles.collectionTools}>
      {compact ? <>
        <Row>{collectionLanguage}
          <Button label={text('knowledge.view')} accessibilityLabel={text('knowledge.viewOptions')} variant="secondary" size="compact"
            icon={viewOptions ? 'chevronDown' : 'chevronRight'} accessibilityState={{ expanded: viewOptions }}
            onPress={() => setViewOptions(value => !value)} />
          {filters}</Row>
        {viewOptions ? <Row>{viewControls}</Row> : null}
        <Row>{listControls}</Row>
      </> : <Row>{listControls}{viewControls}{filters}</Row>}
      <CollectionSelectionStatus state={selection} bulk={bulk} />
      <WritingNotice of={shownMaterial} />
      </View>
      {opening?.trigger === null && !editor ? openStatus(opening.id) : null}
      {editor ? <MaterialEditor key={editor.key} ref={editorActions} client={host.client}
        onAuthor={material => router.push({ pathname: '/review', params: { activity: 'authoring', materialId: material.id } })}
          authoredMedia={host.authoredMedia} initial={editor.content} material={editor.material}
          navigationPending={!!opening?.pending}
          renderFrame={(body, blocked) => <Dialog open={focused} title={editor.material ? text('material.editOne') : text('material.add')}
            description="" size="wide" closeLabel={text('material.closeEditor')} initialFocus="title" focusTarget={() => null}
            onOpenChange={open => {
              if (!open && focused) {
                const scope = owner.current;
                editorActions.current?.requestLeave(() => { if (scope && owner.current === scope) closeEditor(); });
              }
            }}>
            <Row>
              <Button label={text('action.previous')} accessibilityLabel={text('material.previous')} icon="arrowLeft" iconOnly={compact} variant="secondary" size="compact"
                disabled={blocked || !!opening?.pending || editorIndex < 0 || (editorIndex === 0 && !editor.window?.previous)}
                onPress={() => stepEditor(true)} />
              <Button label={text('action.next')} accessibilityLabel={text('material.next')} icon="chevronRight" iconOnly={compact} variant="secondary" size="compact"
                disabled={blocked || !!opening?.pending || (editorIndex + 1 >= editorItems.length && !editor.window?.next)}
                onPress={() => stepEditor(false)} />
              <View style={styles.editorSelection}>
                <Select label={text('material.current')} size="compact" value={editor.material?.id ?? ''}
                  placeholder={text('material.new')} options={editorItems.map(({ language, ...item }) => ({ ...item, quotes: writingOf(language) }))} disabled={blocked || !!opening?.pending}
                  onValueChange={id => { if (id !== editor.material?.id) requestOpen(id, editor.trigger); }} />
              </View>
              <Menu label={text('material.destinations')} icon="more" variant="quiet" actions={[
                { id: 'home', label: text('place.home'), onPress: () => router.navigate('/') },
                { id: 'knowledge', label: text('place.knowledge'), onPress: () => router.navigate({ pathname: '/knowledge', params: { packageId } }) },
              ]} />
            </Row>
            {listStatus}
            {opening ? openStatus(opening.id) : null}
            {editor.material ? <MaterialOrigins client={host.client} materialId={editor.material.id} revision={editor.material.revision} /> : null}
            {editor.material?.content.source ? <>
              <Button label={text('source.return')} variant="secondary" size="compact" busy={returning?.location === 'editor' && returning.pending}
                disabled={!!returning?.pending} onPress={() => {
                  if (editor.material) void returnSource(editor.material, 'editor');
                }} />
              {returnStatus('editor')}
            </> : null}
            {body}
          </Dialog>}
          onPropose={(material, trigger) => {
            proposalFocus.current = trigger;
            setProposalSeed(material); setProposalsOpen(true);
          }}
          onSaved={material => {
            setEditor(previous => previous ? { ...previous, material,
              items: previous.items.map(item => item.value === material.id
                ? { ...item, label: material.content.phrase || material.id } : item) } : previous);
            refreshQuery.current = queryKey;
            setReload(value => value + 1);
          }} /> : null}
      {!editor ? listStatus : null}
      <View style={styles.gridInset}>
      <View style={styles.grid} onLayout={event => setGridWidth(event.nativeEvent.layout.width)}>
        {page?.items.map(item => item.kind === 'material' ? <View key={item.material.id}
          testID={`material-tile-${item.material.id}`} style={{ width: tileWidth ?? '100%', minWidth: 0 }}>
        <LanguageScope packageId={item.material.content.packageId}><Panel inset="spacious">
          {assignments.has(item.material.id) ? <Row>
            <Badge label={text('material.managedBy', { institution: assignments.get(item.material.id)?.institution ?? '' })} variant="label" state="info" />
            <Text variant="caption">{assignments.get(item.material.id)?.title}</Text>
            {assignments.get(item.material.id)?.completed ? <Badge label={text('material.assignmentComplete')} variant="label" state="positive" /> : null}
          </Row> : null}
          <View style={styles.copy}>
          {item.material.content.sound ? <Text selectable variant="detail" muted writing>{item.material.content.sound}</Text> : null}
          <Text selectable variant="entryTitle" writing>{item.material.content.phrase}</Text>
          </View>
          <Text selectable variant="caption" muted>{item.material.content.meaning}</Text>
          {item.material.content.context ? <Text selectable muted>{item.material.content.context}</Text> : null}
          <View style={styles.actions}><Row>{item.material.excluded ? <Badge label={text('material.excluded')} variant="label" state="warning" /> : null}
            {assignments.has(item.material.id) ? <Button label={text('material.practiseAssignment')} size="compact" disabled={starting}
              onPress={() => {
                setStarting(true);
                const command = host.client.prepareReviewStart({ kind: 'practice', items: [{ materialId: item.material.id, source: null }] });
                void host.client.review(command).then(({ session }) => {
                  router.push({ pathname: '/review', params: { sessionId: session.id } });
                }).catch((cause: unknown) => setError(failure(cause, text('material.assignmentNotStarted'))))
                  .finally(() => setStarting(false));
              }} /> : null}
            {selection.enabled ? <Button label={text('action.select')} accessibilityLabel={text('action.selectWord', { word: item.material.content.phrase || item.material.id })}
              variant="secondary" size="compact" disabled={!selection.canToggle}
              accessibilityState={{ selected: selection.selected({ kind: 'material', id: item.material.id }) }}
              onPress={() => selection.toggle({ kind: 'material', id: item.material.id })} /> : null}
            <Button label={text('action.edit')} accessibilityLabel={text('material.edit', { word: item.material.content.phrase })} variant="secondary" size="compact" disabled={!!opening?.pending}
              ref={node => { if (node) triggers.current.set(item.material.id, node); else triggers.current.delete(item.material.id); }}
              busy={opening?.id === item.material.id && opening.pending} onPress={() => requestOpen(item.material.id, item.material.id)} />
            {item.material.content.source ? <Button label={text('source.return')} accessibilityLabel={text('source.returnWord', { word: item.material.content.phrase })} size="compact" disabled={!!returning?.pending}
              busy={returning?.location === item.material.id && returning.pending}
              variant="quiet" onPress={() => void returnSource(item.material, item.material.id)} /> : null}</Row></View>
          {!editor && opening?.trigger === item.material.id ? openStatus(item.material.id) : null}
          {returnStatus(item.material.id)}
        </Panel></LanguageScope></View> : null)}
      </View>
      </View>
      <View style={styles.notice}>
        {!pending && page?.items.length === 0 ? narrowed ? <Row>
          <Text>{text('material.noMatch')}</Text>
          <Button label={text('action.clearSearch')} variant="secondary" size="compact" onPress={clearSearch} />
        </Row> : packageId ? <Row>
          <Text>{text('material.empty')}</Text>
          <Button label={text('material.add')} accessibilityLabel={text('material.addFirst')} icon="plus" size="compact"
            variant="secondary" disabled={!!opening?.pending} onPress={startNew} />
        </Row> : <Row>
          <Text>{text('material.needsPackage')}</Text>
          <Button label={text('language.getPackages')} icon="package" size="compact"
            onPress={() => router.push({ pathname: '/settings', params: { section: 'languages' } })} />
        </Row> : null}
        {after !== null || page?.next != null ? <Row>
          <Button label={text('material.firstPage')} variant="secondary" disabled={pending || after === null} onPress={() => setAfter(null)} />
          <Button label={text('material.nextPage')} variant="secondary" disabled={pending || page?.next == null} onPress={() => setAfter(page?.next ?? null)} />
        </Row> : null}
      </View>
      <MaterialProposalReview client={host.client} open={proposalsOpen} onOpenChange={setProposalsOpen}
        seed={proposalSeed} focusTarget={() => proposalFocus.current ?? proposalTrigger.current}
        onOpenMaterial={id => requestOpen(id, null)}
        onChanged={() => { refreshQuery.current = queryKey; setReload(value => value + 1); }} />
    </>}
  </AppShell></LanguageScope>;
}

const styles = StyleSheet.create(theme => ({
  search: { flexGrow: 1, flexShrink: 1, flexBasis: 220, minWidth: 220, maxWidth: '100%' },
  headerSpace: { flexGrow: 1 },
  collectionTools: { paddingHorizontal: theme.spacing.large, paddingVertical: theme.spacing.small, gap: theme.spacing.small },
  editorSelection: { flexGrow: 1, flexShrink: 1, flexBasis: 100, minWidth: 0 },
  notice: { paddingHorizontal: theme.spacing.large, gap: theme.spacing.small },
  gridInset: { padding: theme.spacing.large },
  grid: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.medium, alignItems: 'flex-start' },
  copy: { gap: 0 },
  actions: { paddingTop: theme.spacing.medium, alignItems: 'flex-end' },
}));
