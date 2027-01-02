import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { AccessibilityInfo, findNodeHandle, Platform, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { CollectionDescription, CollectionFilter } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { documentTitle } from '../source-entry';
import { failure, type Failure } from '../failure';
import { divider } from '@mlearn/ui/surface';
import { text, type Phrase, type Said } from '@mlearn/texts';

type Predicate = Exclude<CollectionFilter, { kind: 'all' | 'any' | 'not' }>;
type Draft = { id: number; negated: boolean } & (
  | { kind: 'group'; mode: 'all' | 'any'; children: Draft[] }
  | { kind: 'rule'; predicate: Predicate }
);
type Option = { value: string; label: Said };
const states = [
  { value: 'untracked', label: text('filter.untracked') },
  { value: 'known', label: text('state.known') },
  { value: 'inferred_known', label: text('state.knownGuess') },
  { value: 'inferred_unknown', label: text('state.unknownGuess') },
  { value: 'unknown', label: text('state.unknown') },
] as const;
const materialStates = [
  { value: 'saved', label: text('filter.isSaved') },
  { value: 'unsaved', label: text('filter.isNotSaved') },
  { value: 'excluded', label: text('material.excluded') },
  { value: 'not_excluded', label: text('filter.isNotExcluded') },
] as const;

function expression(node: Draft): CollectionFilter {
  const filter: CollectionFilter = node.kind === 'group'
    ? { kind: node.mode, filters: node.children.map(expression) } : node.predicate;
  return node.negated ? { kind: 'not', filter } : filter;
}
function replace(node: Draft, id: number, next: Draft): Draft {
  if (node.id === id) return next;
  return node.kind === 'group' ? { ...node, children: node.children.map(child => replace(child, id, next)) } : node;
}
function size(filter: CollectionFilter): { nodes: number; depth: number } {
  switch (filter.kind) {
    case 'all': case 'any': {
      const children = filter.filters.map(size);
      return { nodes: 1 + children.reduce((total, child) => total + child.nodes, 0),
        depth: children.length ? 1 + Math.max(...children.map(child => child.depth)) : 0 };
    }
    case 'not': {
      const child = size(filter.filter);
      return { nodes: child.nodes + 1, depth: child.depth + 1 };
    }
    default: return { nodes: 1, depth: 0 };
  }
}

/** Query editor shared by Knowledge and Material; native code owns membership. */
export function CollectionFilters({ client, packageId, value, sourceId, onApply }: {
  readonly client: RuntimeClient;
  readonly packageId: string | null;
  readonly value: CollectionFilter;
  readonly sourceId?: string | null;
  readonly onApply: (filter: CollectionFilter) => void;
}) {
  const sequence = useRef(size(value).nodes);
  function draftFor(filter: CollectionFilter): Draft {
    let nextId = 0;
    function visit(filter: CollectionFilter): Draft {
      const id = nextId++;
      switch (filter.kind) {
        case 'all': case 'any': return { id, negated: false, kind: 'group', mode: filter.kind, children: filter.filters.map(visit) };
        case 'not': {
          const child = visit(filter.filter);
          return { ...child, negated: !child.negated };
        }
        default: return { id, negated: false, kind: 'rule', predicate: filter };
      }
    }
    return visit(filter);
  }
  const [draft, setDraft] = useState(() => draftFor(value));
  const groupActions = useRef(new Map<number, View>());
  const restore = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (restore.current === null) return;
    const target = groupActions.current.get(restore.current);
    if (Platform.OS === 'web') target?.focus();
    else {
      const tag = findNodeHandle(target ?? null);
      if (tag) AccessibilityInfo.setAccessibilityFocus(tag);
    }
    restore.current = null;
  }, [draft]);
  const [expanded, setExpanded] = useState(false);
  const [catalog, setCatalog] = useState<CollectionDescription | null>(null);
  const [sources, setSources] = useState<Option[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [draftError, setDraftError] = useState<Phrase | null>(null);
  const [retry, setRetry] = useState(0);
  useEffect(() => {
    if (!expanded) return;
    let active = true;
    setLoading(true); setError(null);
    void Promise.all([
      packageId ? client.describeLanguage(packageId) : Promise.resolve(null),
      client.recentSources(), client.recentDocuments(),
    ]).then(([language, videos, documents]) => {
      if (!active) return;
      setCatalog(language?.catalog ?? null);
      const options = new Map<string, Option>([...videos.map(source => ({ value: source.id, label: source.title })), ...documents.map(source => ({ value: source.id, label: documentTitle(source) }))].map(option => [option.value, option]));
      if (sourceId && !options.has(sourceId)) options.set(sourceId, { value: sourceId, label: text('filter.currentSource') });
      setSources([...options.values()]);
    }).catch((cause: unknown) => {
      if (active) setError(failure(cause, text('filter.lost')));
    }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [client, packageId, sourceId, expanded, retry]);
  function change(next: Draft) {
    const bounds = size(expression(next));
    // Leave four nodes and one depth level for the screen's search/source scope.
    if (bounds.nodes > 60 || bounds.depth > 7) {
      setDraftError(text('filter.tooLarge'));
      return;
    }
    setDraftError(null); setDraft(next);
  }
  function newPredicate(kind: Predicate['kind']): Predicate | null {
    switch (kind) {
      case 'text': return { kind, text: '' };
      case 'material': return { kind, state: 'saved' };
      case 'scope': return catalog?.scopes[0] ? { kind, id: catalog.scopes[0].id } : null;
      case 'item_kind': return catalog?.kinds[0] ? { kind, id: catalog.kinds[0].id } : null;
      case 'level': return catalog?.levels[0] ? { kind, scaleId: catalog.levels[0].scaleId, level: catalog.levels[0].level } : null;
      case 'ability': return catalog?.abilities[0] ? { kind, ability: catalog.abilities[0].id, states: ['untracked'] } : null;
      case 'source': return sources[0] ? { kind, sourceId: sources[0].value } : null;
    }
  }
  const fields: { value: Predicate['kind']; label: Phrase }[] = [
    { value: 'text', label: text('filter.byText') }, { value: 'material', label: text('filter.byMaterialState') },
    ...(catalog?.scopes.length ? [{ value: 'scope' as const, label: text('filter.byScope') }] : []),
    ...(catalog?.levels.length ? [{ value: 'level' as const, label: text('knowledge.level') }] : []),
    ...(catalog?.abilities.length ? [{ value: 'ability' as const, label: text('place.knowledge') }] : []),
    ...(catalog?.kinds.length ? [{ value: 'item_kind' as const, label: text('filter.byKind') }] : []),
    ...(sources.length ? [{ value: 'source' as const, label: text('filter.bySource') }] : []),
  ];
  function render(node: Draft, remove?: () => void): ReactNode {
    const update = (next: Draft) => change(replace(draft, node.id, next));
    const number = node.id + 1, place = text(node.kind === 'group' ? 'filter.group' : 'filter.condition', { number });
    function predicateControls(predicate: Predicate) {
      const set = (next: Predicate) => update({ ...node, kind: 'rule', predicate: next });
      switch (predicate.kind) {
        case 'text': return <View style={styles.field}><TextField label={text('filter.textOf', { place })} value={predicate.text}
          maxLength={2048} onChangeText={typed => set({ ...predicate, text: typed })} /></View>;
        case 'material': return <Select label={text('filter.materialStateOf', { place })} value={predicate.state} options={materialStates} size="compact"
          onValueChange={value => { const choice = materialStates.find(item => item.value === value); if (choice) set({ ...predicate, state: choice.value }); }} />;
        case 'scope': case 'item_kind': return <Select label={text('filter.valueOf', { place })} value={predicate.id} size="compact"
          options={(predicate.kind === 'scope' ? catalog?.scopes : catalog?.kinds)?.map(item => ({ value: item.id, label: item.label })) ?? []}
          onValueChange={id => set({ ...predicate, id })} />;
        case 'level': {
          const levels = catalog?.levels ?? [];
          const selected = levels.findIndex(level => level.scaleId === predicate.scaleId && level.level === predicate.level);
          return <Select label={text('filter.levelOf', { place })} value={String(selected)} size="compact"
            options={levels.map((level, index) => ({ value: String(index), label: level.label }))}
            onValueChange={value => { const level = levels.find((_, index) => String(index) === value);
              if (level) set({ ...predicate, scaleId: level.scaleId, level: level.level }); }} />;
        }
        case 'ability': return <>
          <Select label={text('filter.abilityOf', { place })} value={predicate.ability} size="compact"
            options={catalog?.abilities.map(item => ({ value: item.id, label: item.label })) ?? []}
            onValueChange={ability => set({ ...predicate, ability })} />
          <Select label={text('filter.knowledgeStateOf', { place })} value={predicate.states[0]} options={states} size="compact"
            onValueChange={value => { const state = states.find(item => item.value === value); if (state) set({ ...predicate, states: [state.value] }); }} />
        </>;
        case 'source': return <Select label={text('filter.sourceOf', { place })} value={predicate.sourceId} options={sources} size="compact"
          onValueChange={sourceId => set({ ...predicate, sourceId })} />;
      }
    }
    return <View key={node.id} style={styles.group}>
      <Row>
        {node.kind === 'group' ? <Select label={text('filter.matchingOf', { place })} value={node.mode} size="compact"
          options={[{ value: 'all', label: text('filter.matchAll') }, { value: 'any', label: text('filter.matchAny') }]}
          onValueChange={mode => { if (mode === 'all' || mode === 'any') update({ ...node, mode }); }} />
          : <><Select label={text('filter.typeOf', { place })} value={node.predicate.kind} options={fields} size="compact"
            onValueChange={value => {
              const field = fields.find(field => field.value === value);
              const predicate = field ? newPredicate(field.value) : null;
              if (predicate) update({ ...node, predicate });
            }} />{predicateControls(node.predicate)}</>}
        <Button label={text('filter.not')} accessibilityLabel={text('filter.negatedOf', { place })} variant="secondary" size="compact"
          accessibilityState={{ selected: node.negated }} onPress={() => update({ ...node, negated: !node.negated })} />
        {remove ? <Button label={text('action.remove')} accessibilityLabel={text(node.kind === 'group' ? 'filter.removeGroup' : 'filter.removeCondition', { number })} variant="quiet" size="compact" onPress={remove} /> : null}
      </Row>
      {node.kind === 'group' ? <>
        {node.children.map(child => render(child, () => {
          restore.current = node.id;
          update({ ...node, children: node.children.filter(value => value.id !== child.id) });
        }))}
        <Row><Button label={text('filter.addCondition')} accessibilityLabel={text('filter.addConditionTo', { place })} variant="secondary" size="compact"
          ref={target => { if (target) groupActions.current.set(node.id, target); else groupActions.current.delete(node.id); }}
          onPress={() => update({ ...node, children: [...node.children, { id: sequence.current++, kind: 'rule', negated: false, predicate: { kind: 'text', text: '' } }] })} />
          <Button label={text('filter.addGroup')} accessibilityLabel={text('filter.addGroupTo', { place })} variant="secondary" size="compact"
            onPress={() => update({ ...node, children: [...node.children, { id: sequence.current++, kind: 'group', negated: false, mode: 'all', children: [] }] })} /></Row>
      </> : null}
    </View>;
  }
  return <Dialog title={text('filter.title')}
    open={expanded} onOpenChange={setExpanded} trigger={
      <Button label={text('filter.title')} variant="secondary" size="compact"
        icon={expanded ? 'chevronDown' : 'chevronRight'}
        accessibilityState={{ expanded, selected: value.kind !== 'all' || value.filters.length > 0 }}
      />
    }>
    <View style={styles.root}>
      {loading ? <Text accessibilityLiveRegion="polite">{text('filter.loading')}</Text> : null}
      {error ? <FailureNotice message={error.message} detail={error.detail}><Button label={text('filter.retry')} variant="secondary"
        onPress={() => setRetry(value => value + 1)} /></FailureNotice> : null}
      {!packageId ? <Text variant="caption" muted>{text('filter.needsLanguage')}</Text> : null}
      {render(draft)}
      {draftError ? <Text accessibilityRole="alert">{draftError}</Text> : null}
      <Row><Button label={text('filter.apply')} size="compact" disabled={loading || !!error} onPress={() => {
        onApply(expression(draft)); setExpanded(false);
      }} />
        <Button label={text('filter.clear')} variant="secondary" size="compact" onPress={() => {
          const empty: CollectionFilter = { kind: 'all', filters: [] };
          sequence.current = 1; setDraft(draftFor(empty)); setDraftError(null); onApply(empty); setExpanded(false);
        }} /></Row>
    </View>
  </Dialog>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.small, minWidth: 0 },
  group: { gap: theme.spacing.small, paddingLeft: theme.spacing.compact, ...divider(theme, 'left') },
  field: { flexGrow: 1, flexShrink: 1, flexBasis: 180, minWidth: 0 },
}));
