import { text, type Phrase, type Said } from '@mlearn/texts';
import { useEffect, useRef, useState, type ComponentProps, type ReactNode } from 'react';
import { Platform, View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { AnalyzedToken, CaptureExclusion, MaterialContent, MaterialCreate, MaterialEligibility } from '@mlearn/contracts';
import type { CaptureResult, RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Panel, Row } from '@mlearn/ui/layout';
import { Menu } from '@mlearn/ui/menu';
import { dialogSidebarBreakpoint } from '@mlearn/ui/dialog';
import type { TextAnchor } from '@mlearn/ui/inline-word';
import { LanguageScope, LinguisticWord, Pronunciation, meaningLine } from '../linguistic';
import { around, reads, type Help } from '../meeting';
import { samePlace, type SavedPlace } from './SavedPanel';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { explained, failure, type Failure } from '../failure';
import { surface } from '@mlearn/ui/surface';

export type CaptureCandidate = {
  readonly key: string;
  readonly content: MaterialContent;
  readonly resolveCuePosition?: boolean;
  readonly knowledgeStatus?: string;
  readonly presentation?: AnalyzedToken['presentation'];
  /** The exact source slice the presentation's reading offsets index; its readings carry the shown base. */
  readonly surface?: string;
  /** The dictionary form, where the text has another one. */
  readonly headword?: { readonly text: string; readonly presentation: AnalyzedToken['presentation'] | null };
};
/** The help a tile of this list gives about its word. */
export const tileHelp = ({ headword, presentation, content }: CaptureCandidate): Help =>
  around({ sound: reads(headword ?? { presentation }), meaning: !!content.meaning });
type Entry = { readonly candidate: CaptureCandidate; readonly command: MaterialCreate; readonly result?: CaptureResult };

/** Names a duplicate choice by its saved context, shortened, numbered when contexts alone cannot tell choices apart. */
function existingChoice(phrase: string, ids: readonly string[], index: number, contexts: ReadonlyMap<string, string>): Phrase {
  const shorten = (words: string) => words.length > 40 ? `${words.slice(0, 39)}…` : words;
  const context = shorten(contexts.get(ids[index] ?? '') ?? '');
  const repeated = ids.filter(other => shorten(contexts.get(other) ?? '') === context).length > 1;
  const choice = context ? text('material.useExistingIn', { word: phrase, context }) : text('material.useExisting', { word: phrase });
  return ids.length > 1 && (!context || repeated) ? text('choice.numbered', { choice, number: index + 1 }) : choice;
}

const placeName = ({ storage }: SavedPlace) => storage?.label ?? 'mLearn';

/** A place where the word is saved, under its own name. It shows what is saved there: beside it where the caller
 * can, and otherwise as Material. */
function SavedPill({ place, size, disabled, shown, name, onPress }: {
  readonly place: SavedPlace;
  readonly size: 'default' | 'compact';
  readonly disabled: boolean;
  readonly shown?: boolean;
  readonly name?: Said;
  readonly onPress: (place: SavedPlace, opener: View | null) => void;
}) {
  const pill = useRef<View>(null);
  return <Button ref={pill} label={placeName(place)} accessibilityLabel={name}
    icon={place.storage ? 'cards' : 'mlearn'} variant="pill" size={size} disabled={disabled}
    accessibilityState={shown === undefined ? undefined : { expanded: shown }} onPress={() => onPress(place, pill.current)} />;
}

/** The footer's Save action while it cannot run: it keeps its place and says why on hover or touch. */
export function UnavailableSave({ reason }: { readonly reason: Said }) {
  const { width } = useWindowDimensions();
  return <Button label={text('material.save')} variant="pill" tone="info" icon="plusCircle"
    size={width >= 720 ? 'default' : 'compact'} disabled accessibilityHint={reason} />;
}

/** One bounded availability read and one capture owner for every source surface. */
export function CaptureList({ client, candidates, onOpenMaterial, refreshKey = 0, onInspect, onLocate, presentation = 'tiles', header, disabled = false, renderMenu, leading, shownPlace, onShowPlace, captureAllLabel = text('capture.saveAll') }: {
  readonly client: RuntimeClient;
  readonly candidates: readonly CaptureCandidate[];
  readonly onOpenMaterial?: (id: string) => void;
  readonly refreshKey?: number;
  readonly onInspect?: (candidate: CaptureCandidate, anchor: TextAnchor) => void;
  readonly onLocate?: (candidate: CaptureCandidate) => void;
  readonly presentation?: 'tiles' | 'actions';
  readonly header?: ReactNode;
  readonly disabled?: boolean;
  readonly renderMenu?: (actions: ComponentProps<typeof Menu>['actions']) => ReactNode;
  /** Actions the caller owns, shown ahead of the capture action in the `actions` presentation. */
  readonly leading?: ReactNode;
  /** The place the caller shows beside the actions, and how a pill asks for one. */
  readonly shownPlace?: SavedPlace | null;
  readonly onShowPlace?: (place: SavedPlace, opener: View | null) => void;
  readonly captureAllLabel?: Said;
}) {
  const { width } = useWindowDimensions();
  const [availability, setAvailability] = useState<MaterialEligibility[]>([]);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [error, setError] = useState<Failure | null>(null);
  const [availabilityError, setAvailabilityError] = useState<Failure | null>(null);
  const [pending, setPending] = useState(false);
  const [reload, setReload] = useState(0);
  const [exclusionRetry, setExclusionRetry] = useState<CaptureExclusion | null>(null);
  // Duplicate choices are told apart by the context each existing Material was saved with.
  const [existingContexts, setExistingContexts] = useState<ReadonlyMap<string, string>>(new Map());
  const unknownDuplicates = entries.flatMap(entry => entry.result?.state === 'duplicate' ? entry.result.materialIds : [])
    .filter(id => !existingContexts.has(id)).join('\n');
  useEffect(() => {
    if (!unknownDuplicates) return;
    let live = true;
    void Promise.all(unknownDuplicates.split('\n').map(id => client.material(id).then(
      item => [id, item?.content.context.trim() ?? ''] as const, () => [id, ''] as const)))
      .then(pairs => { if (live) setExistingContexts(previous => new Map([...previous, ...pairs])); });
    return () => { live = false; };
  }, [client, unknownDuplicates]);
  const owner = useRef<object | null>(null);
  const lock = useRef(false);
  const identity = JSON.stringify(candidates.map(({ key, content, resolveCuePosition }) => ({ key, content, resolveCuePosition })));
  // Reject callbacks immediately on a new source/range, before effect cleanup.
  const current = useRef(identity); current.current = identity;
  useEffect(() => {
    const scope = {}; owner.current = scope;
    lock.current = false; setPending(false);
    setEntries([]); setAvailability([]); setError(null); setAvailabilityError(null); setExclusionRetry(null);
    return () => { if (owner.current === scope) owner.current = null; };
  }, [client, identity]);
  useEffect(() => {
    const scope = owner.current;
    let active = true;
    setAvailabilityError(null);
    const targets = candidates.flatMap(({ content }) => content.itemId ? [{ packageId: content.packageId, itemId: content.itemId }] : []);
    if (!targets.length) { setAvailability([]); return () => { active = false; }; }
    void client.materialEligibility(targets).then(items => {
      if (active && scope && owner.current === scope && current.current === identity) setAvailability(items);
    }).catch((cause: unknown) => {
      if (active && scope && owner.current === scope && current.current === identity) setAvailabilityError(failure(cause, text('capture.notChecked')));
    });
    return () => { active = false; };
  }, [client, identity, reload, refreshKey]);
  function eligibility(candidate: CaptureCandidate) {
    return availability.find(item => item.item.packageId === candidate.content.packageId && item.item.itemId === candidate.content.itemId);
  }
  function available(candidate: CaptureCandidate) {
    return eligibility(candidate)?.availability;
  }
  const unsaved = candidates.length === 1 ? text('capture.wordNotSaved') : text('capture.wordsNotSaved');
  async function capture(selected: Entry[]) {
    if (lock.current || !selected.length) return;
    lock.current = true; setPending(true); setError(null);
    const scope = owner.current;
    // Retain intent before admission: even a whole-call rejection can lose a
    // committed receipt. Until a result arrives, only this command may retry.
    setEntries(previous => [...previous.filter(item => !selected.some(next => next.candidate.key === item.candidate.key)), ...selected]);
    try {
      const results = await client.captureMaterials({ packageId: selected[0].command.content.packageId, commands: selected.map(item => item.command) });
      if (scope && owner.current === scope && current.current === identity) {
        setEntries(previous => {
          const replacements = selected.map(item => ({ ...item, result: results.find(result => result.commandId === item.command.commandId) }));
          return [...previous.filter(item => !selected.some(next => next.candidate.key === item.candidate.key)), ...replacements];
        });
        setReload(value => value + 1);
      }
    } catch (cause) {
      if (scope && owner.current === scope && current.current === identity) setError(failure(cause, unsaved));
    } finally { if (owner.current === scope) { lock.current = false; setPending(false); } }
  }
  async function begin(selected: readonly CaptureCandidate[], distinct = false) {
    if (lock.current) return;
    const scope = owner.current;
    lock.current = true; setPending(true); setError(null);
    try {
      const next: Entry[] = [];
      const positions = new Map<string, number>();
      for (const candidate of selected) {
        const source = candidate.content.source;
        let content = candidate.content;
        if (candidate.resolveCuePosition && source?.locator.kind === 'video' && source.locator.cueIndex !== null && source.locator.subtitleRevision !== null) {
          const key = JSON.stringify([source.sourceId, source.locator.subtitleRevision, source.locator.cueIndex]);
          let position = positions.get(key);
          if (position === undefined) {
            position = await client.cuePosition(source.sourceId, source.locator.subtitleRevision, source.locator.cueIndex);
            positions.set(key, position);
          }
          if (!scope || owner.current !== scope || current.current !== identity) return;
          content = { ...content, source: { ...source, locator: { ...source.locator, positionMs: position } } };
        }
        next.push({ candidate, command: client.prepareMaterial(content, distinct) });
      }
      lock.current = false;
      if (scope && owner.current === scope && current.current === identity) await capture(next);
    } catch (cause) {
      if (scope && owner.current === scope && current.current === identity) setError(failure(cause, unsaved));
    } finally { if (owner.current === scope) { lock.current = false; setPending(false); } }
  }
  async function reuse(candidate: CaptureCandidate, id: string) {
    if (lock.current) return;
    const scope = owner.current;
    lock.current = true; setPending(true); setError(null);
    try {
      const material = await client.material(id);
      const targets = candidates.flatMap(({ content }) => content.itemId ? [{ packageId: content.packageId, itemId: content.itemId }] : []);
      const items = await client.materialEligibility(targets);
      if (scope && owner.current === scope && current.current === identity) {
        setAvailability(items);
        setEntries(previous => previous.filter(item => item.candidate.key !== candidate.key));
        onOpenMaterial?.(material.id);
      }
    } catch (cause) {
      if (scope && owner.current === scope && current.current === identity) setError(failure(cause, unsaved));
    } finally { if (owner.current === scope) { lock.current = false; setPending(false); } }
  }
  async function exclude(command: CaptureExclusion) {
    if (lock.current) return;
    lock.current = true; setPending(true); setError(null);
    const scope = owner.current;
    try {
      const item = await client.setCaptureExclusion(command);
      if (scope && owner.current === scope && current.current === identity) {
        setAvailability(previous => [...previous.filter(value => value.item.itemId !== item.item.itemId || value.item.packageId !== item.item.packageId), item]);
        setExclusionRetry(null);
      }
    } catch (cause) {
      if (scope && owner.current === scope && current.current === identity) {
        setError(failure(cause, text('capture.settingNotSaved'))); setExclusionRetry(command);
      }
    } finally { if (owner.current === scope) { lock.current = false; setPending(false); } }
  }
  const eligible = candidates.filter(candidate => available(candidate)?.state === 'eligible' && !entries.some(item => item.candidate.key === candidate.key));
  const failed = entries.filter(item => !item.result || item.result.state === 'failed');
  const actions = presentation === 'actions';
  // In a footer the recovery is as quiet as the actions beside it.
  const primary = actions ? 'secondary' : 'primary', recovery = actions ? 'compact' : 'default';
  const batchActions = <Row>{candidates.length ? <Button label={captureAllLabel}
      variant="secondary" size="compact" disabled={disabled || pending || !eligible.length} onPress={() => begin(eligible)} /> : null}
      {failed.length ? <Button label={text('capture.retryFailed', { failed: failed.length })} variant={primary} size="compact" disabled={disabled || pending} onPress={() => void capture(failed)} /> : null}</Row>;
  return <View style={[styles.list, actions && styles.actionsList]}>
    {actions ? null : header ? <View style={styles.header(Platform.OS === 'web' && width >= dialogSidebarBreakpoint)}>
      {header}<View style={styles.batchActions}>{batchActions}</View>
    </View> : <View style={styles.batchActions}>{batchActions}</View>}
    {candidates.map(candidate => {
      const item = entries.find(entry => entry.candidate.key === candidate.key);
      const result = item?.result;
      const status = available(candidate);
      const savedId = result?.state === 'saved' ? result.materialId : status?.state === 'existing' ? status.materialId : null;
      const known = eligibility(candidate);
      const places: readonly SavedPlace[] = savedId === null ? [] : [{ materialId: savedId, storage: null },
        ...(known?.externalStorage ?? []).map(storage => ({ materialId: savedId, storage }))];
      // A narrow footer has one row: one place keeps its pill, and the others go into the menu.
      const inMenu = actions && width < 720 ? places.slice(0, -1) : [];
      const excluded = status?.state === 'excluded' || status?.state === 'existing' && status.excluded;
      const menuActions: ComponentProps<typeof Menu>['actions'] = [
        ...inMenu.map(place => ({
          id: `card-${place.storage?.providerId ?? 'mlearn'}`, label: placeName(place), disabled,
          current: samePlace(shownPlace ?? null, place),
          onPress: () => onShowPlace ? onShowPlace(place, null) : onOpenMaterial?.(place.materialId),
        })),
        ...(status?.state === 'existing' && result?.state !== 'saved' ? [{
          id: 'open-saved-material', label: text('material.openSaved', { word: candidate.content.phrase }),
          disabled: disabled || pending, onPress: () => onOpenMaterial?.(status.materialId),
        }] : []),
        // A further context for a saved word: its place already has a pill.
        ...(actions && !item && status?.state === 'existing' && !excluded ? [{
          id: 'recapture', label: text('capture.again'), disabled: disabled || pending, onPress: () => void begin([candidate]),
        }] : []),
        ...(status && candidate.content.itemId ? [{
          id: 'capture-exclusion',
          label: text(excluded ? 'capture.allowWord' : 'capture.excludeWord', { word: candidate.content.phrase }),
          disabled: disabled || pending, onPress: () => {
            if (candidate.content.itemId) void exclude(client.prepareCaptureExclusion({
              packageId: candidate.content.packageId, itemId: candidate.content.itemId,
            }, !excluded));
          },
        }] : []),
      ];
      const actionSize = actions && width >= 720 ? 'default' : 'compact';
      const checking = !status ? <Text muted variant="caption">{text('capture.checking')}</Text> : null;
      const exclusion = status && candidate.content.itemId ? <Button label={excluded ? text('capture.include') : text('capture.exclude')}
        accessibilityLabel={text(excluded ? 'capture.allowWord' : 'capture.excludeWord', { word: candidate.content.phrase })}
        variant="pill" size="compact"
        disabled={disabled || pending} onPress={() => {
          if (candidate.content.itemId) void exclude(client.prepareCaptureExclusion({ packageId: candidate.content.packageId, itemId: candidate.content.itemId }, !excluded));
        }} /> : null;
      const content = <View style={actions ? styles.action : styles.tile}>
        {!actions ? <><View style={styles.wordHeading}>
        {onInspect ? <LinguisticWord text={candidate.headword?.text ?? candidate.surface ?? candidate.content.phrase}
          presentation={candidate.headword ? candidate.headword.presentation : candidate.presentation} variant="listTitle" labelled
          activation={{ status: candidate.knowledgeStatus ?? 'pending', onActivate: anchor => onInspect(candidate, anchor) }} />
          : <Text selectable writing>{candidate.content.phrase}</Text>}
        <View style={styles.meaning}><Text variant="caption" muted align="right" numberOfLines={1}>{meaningLine(candidate.content.meaning)}</Text></View></View>
        {candidate.headword ? <Text variant="caption" muted>{text('capture.metAs', { word: candidate.content.phrase })}</Text> : null}
        {checking}
        <Pronunciation reading={candidate.content.sound} presentation={candidate.presentation} size="compact" labelsOnly /></> : null}
        <Row tight={actions}>
          {actions ? leading : exclusion}
          {actions && !item && (!status || status.state === 'excluded') ? <UnavailableSave
            reason={status ? text('capture.isExcluded') : availabilityError?.message ?? text('capture.checking')} /> : null}
          {/* In the footer an unsaved capture keeps its Save action in place; pressing it retries the same command. */}
          {status?.state === 'eligible' && (!item || actions && (!result || result.state === 'failed')) ? <Button label={text('material.save')}
            accessibilityLabel={text('material.saveWord', { word: candidate.content.phrase })} variant="pill" tone="info" icon="plusCircle"
            size={actionSize} disabled={disabled || pending} onPress={() => item ? void capture([item]) : begin([candidate])} /> : null}
          {/* A saved word shows where it is saved, instead of the action that would save it. */}
          {places.slice(inMenu.length).map(place => <SavedPill key={place.storage?.providerId ?? ''} place={place} size={actionSize} disabled={disabled}
            shown={onShowPlace ? samePlace(shownPlace ?? null, place) : undefined}
            name={onShowPlace || place.storage ? undefined : text('material.openSaved', { word: candidate.content.phrase })}
            onPress={onShowPlace ?? (saved => onOpenMaterial?.(saved.materialId))} />)}
          {!item && status?.state === 'existing' && !excluded && !actions ? <Button label={text('capture.again')}
            accessibilityLabel={text('capture.thisContext', { word: candidate.content.phrase })}
            icon="plusCircle" tone="info" size={actionSize} variant="pill" disabled={disabled || pending} onPress={() => void begin([candidate])} /> : null}
          {actions ? renderMenu ? renderMenu(menuActions.filter(action => action.id !== 'open-saved-material'))
            : status ? <Menu label={text('capture.options')} icon="more" disabled={disabled || pending} actions={menuActions} /> : null : null}
        </Row>
        {!actions && result?.state === 'saved' ? <Text accessibilityLiveRegion="polite" testID="capture-receipt">
          {result.reused ? text('capture.savedEarlier') : text('capture.saved')}</Text> : null}
        {item && (!result || result.state === 'failed') ? actions ? result?.state === 'failed' || error
          ? <FailureNotice {...result?.state === 'failed' ? explained(result.failure, text('capture.wordNotSaved')) : { message: text('capture.wordNotSaved'), detail: error?.detail ?? null }}>
            <Button label={text('action.retry')} accessibilityLabel={text('capture.retryWord', { word: candidate.content.phrase })} variant={primary} size="compact"
              disabled={disabled || pending} onPress={() => void capture([item])} /></FailureNotice> : null
          : <>{result?.state === 'failed' ? <FailureNotice {...explained(result.failure, text('capture.wordNotSaved'))} /> : null}
          <Button label={text('capture.retryWord', { word: candidate.content.phrase })} variant={primary} disabled={disabled || pending} onPress={() => void capture([item])} /></> : null}
        {result?.state === 'duplicate' ? <View style={styles.choice}>
          <Text>{text('capture.chooseExisting')}</Text>
          <View style={styles.choices}>
            {result.materialIds.map((id, index) => <Button key={id} size="compact"
              label={existingChoice(candidate.content.phrase, result.materialIds, index, existingContexts)}
              variant="secondary" disabled={disabled || pending} onPress={() => void reuse(candidate, id)} />)}
            <Button label={text('material.keepDistinct')} accessibilityLabel={text('material.keepDistinctWord', { word: candidate.content.phrase })} size="compact"
              variant={primary} disabled={disabled || pending} onPress={() => begin([candidate], true)} />
          </View>
        </View> : null}
      </View>;
      return <LanguageScope key={candidate.key} packageId={candidate.content.packageId}>{actions ? <View>{content}</View> : <Panel inset="compact" look="tile"
        onPress={onLocate ? () => onLocate(candidate) : undefined} accessibilityLabel={text('source.locateWord', { word: candidate.content.phrase })}>{content}</Panel>}</LanguageScope>;
    })}
    {/* A footer capture reports its failure beside the word's action above. */}
    {error && !(actions && failed.length) ? <FailureNotice message={error.message} detail={error.detail}>
      {exclusionRetry ? <Button label={text('capture.retryExclusion')} variant={primary} size={recovery} disabled={disabled || pending} onPress={() => void exclude(exclusionRetry)} /> : null}</FailureNotice> : null}
    {availabilityError ? <FailureNotice message={availabilityError.message} detail={availabilityError.detail}>
      <Button label={text('capture.retryAvailability')} variant={primary} size={recovery} disabled={disabled || pending} onPress={() => setReload(value => value + 1)} /></FailureNotice> : null}
  </View>;
}
const styles = StyleSheet.create(theme => ({
  action: { gap: theme.spacing.small },
  actionsList: { flexShrink: 1, maxWidth: '100%' },
  choice: { gap: theme.spacing.small, minWidth: 0, flexBasis: '100%' },
  choices: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small, minWidth: 0 },
  list: { gap: theme.spacing.compact, minWidth: 0 },
  batchActions: { alignSelf: 'flex-end' },
  // One header band: it continues the sidebar title's surface look above the darker list of tiles.
  header: (wide: boolean) => ({ gap: theme.spacing.compact,
    ...(wide ? surface(theme, 'bar', { edges: ['bottom'] }) : {}),
    paddingHorizontal: wide ? theme.spacing.medium : 0,
    paddingBottom: wide ? theme.spacing.medium : 0,
    paddingTop: wide ? theme.spacing.medium : 0,
    marginHorizontal: wide ? -theme.spacing.medium : 0,
    marginTop: wide ? -theme.spacing.medium : 0,
    marginBottom: wide ? theme.spacing.medium + theme.spacing.tiny : 0 }),
  tile: { gap: theme.spacing.small },
  wordHeading: { flexDirection: 'row', flexWrap: 'nowrap', alignItems: 'center', gap: theme.spacing.small },
  meaning: { flex: 1, minWidth: 0 },
}));
