import { useEffect, useRef, useState, type ComponentProps, type ReactNode } from 'react';
import { Platform, View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { AnalyzedToken, CaptureExclusion, MaterialContent, MaterialCreate, MaterialCaptureResult, MaterialEligibility } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Panel, Row } from '@mlearn/ui/layout';
import { Badge } from '@mlearn/ui/badge';
import { Menu } from '@mlearn/ui/menu';
import { dialogSidebarBreakpoint } from '@mlearn/ui/dialog';
import { InlineWord, type TextAnchor } from '@mlearn/ui/inline-word';
import { LinguisticWord, Pronunciation, meaningLine } from '../linguistic';
import { sameCard, type SavedCard } from './CardPanel';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { divider, surface } from '@mlearn/ui/surface';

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
type Entry = { readonly candidate: CaptureCandidate; readonly command: MaterialCreate; readonly result?: MaterialCaptureResult };

/** Names a duplicate choice by its saved context, shortened, numbered when contexts alone cannot tell choices apart. */
function existingChoice(phrase: string, ids: readonly string[], index: number, contexts: ReadonlyMap<string, string>): string {
  const shorten = (text: string) => text.length > 40 ? `${text.slice(0, 39)}…` : text;
  const context = shorten(contexts.get(ids[index] ?? '') ?? '');
  const repeated = ids.filter(other => shorten(contexts.get(other) ?? '') === context).length > 1;
  return `Use existing: ${phrase}${context ? ` · ${context}` : ''}${ids.length > 1 && (!context || repeated) ? ` (${index + 1})` : ''}`;
}

/** A place that holds a card of the word, under its own name. It opens the card: in place where the caller shows
 * one, and otherwise as Material. */
function CardPill({ card, size, tone, disabled, shown, name, onPress }: {
  readonly card: SavedCard;
  readonly size: 'default' | 'compact';
  readonly tone: 'content' | 'media';
  readonly disabled: boolean;
  readonly shown?: boolean;
  readonly name?: string;
  readonly onPress: (card: SavedCard, opener: View | null) => void;
}) {
  const pill = useRef<View>(null);
  return <Button ref={pill} label={card.storage ? `In ${card.storage.label}` : 'mLearn card'} accessibilityLabel={name}
    icon={card.storage ? 'cards' : 'mlearn'} variant="pill" surface={tone} size={size} disabled={disabled}
    accessibilityState={shown === undefined ? undefined : { expanded: shown }} onPress={() => onPress(card, pill.current)} />;
}

/** The footer's Flashcard action while it cannot run: it keeps its place and says why on hover or touch. */
export function UnavailableFlashcard({ reason, tone }: { readonly reason: string; readonly tone: 'content' | 'media' }) {
  const { width } = useWindowDimensions();
  return <Button label="Flashcard" variant="pill" tone="info" surface={tone} icon="plusCircle"
    size={width >= 720 ? 'default' : 'compact'} disabled accessibilityHint={reason} />;
}

/** One bounded availability read and one capture owner for every source surface. */
export function CaptureList({ client, candidates, onOpenMaterial, refreshKey = 0, tone = 'content', onInspect, onLocate, presentation = 'rows', header, disabled = false, renderMenu, leading, shownCard, onShowCard, captureAllLabel = 'Save all for review' }: {
  readonly client: RuntimeClient;
  readonly candidates: readonly CaptureCandidate[];
  readonly onOpenMaterial?: (id: string) => void;
  readonly refreshKey?: number;
  readonly tone?: 'content' | 'media';
  readonly onInspect?: (candidate: CaptureCandidate, anchor: TextAnchor) => void;
  readonly onLocate?: (candidate: CaptureCandidate) => void;
  readonly presentation?: 'rows' | 'cards' | 'actions';
  readonly header?: ReactNode;
  readonly disabled?: boolean;
  readonly renderMenu?: (actions: ComponentProps<typeof Menu>['actions']) => ReactNode;
  /** Actions the caller owns, shown ahead of the capture action in the `actions` presentation. */
  readonly leading?: ReactNode;
  /** The card the caller shows beside the actions, and how a pill asks for one. */
  readonly shownCard?: SavedCard | null;
  readonly onShowCard?: (card: SavedCard, opener: View | null) => void;
  readonly captureAllLabel?: string;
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
    const targets = candidates.flatMap(({ content }) => content.targetId ? [{ packageId: content.packageId, targetId: content.targetId }] : []);
    if (!targets.length) { setAvailability([]); return () => { active = false; }; }
    void client.materialEligibility(targets).then(items => {
      if (active && scope && owner.current === scope && current.current === identity) setAvailability(items);
    }).catch((cause: unknown) => {
      if (active && scope && owner.current === scope && current.current === identity) setAvailabilityError(failure(cause, 'Saved words couldn’t be checked.'));
    });
    return () => { active = false; };
  }, [client, identity, reload, refreshKey]);
  function eligibility(candidate: CaptureCandidate) {
    return availability.find(item => item.target.packageId === candidate.content.packageId && item.target.targetId === candidate.content.targetId);
  }
  function available(candidate: CaptureCandidate) {
    return eligibility(candidate)?.availability;
  }
  const unsaved = candidates.length === 1 ? 'This word wasn’t saved.' : 'These words weren’t saved.';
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
      const targets = candidates.flatMap(({ content }) => content.targetId ? [{ packageId: content.packageId, targetId: content.targetId }] : []);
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
        setAvailability(previous => [...previous.filter(value => value.target.targetId !== item.target.targetId || value.target.packageId !== item.target.packageId), item]);
        setExclusionRetry(null);
      }
    } catch (cause) {
      if (scope && owner.current === scope && current.current === identity) {
        setError(failure(cause, 'This word’s capture setting wasn’t saved.')); setExclusionRetry(command);
      }
    } finally { if (owner.current === scope) { lock.current = false; setPending(false); } }
  }
  const eligible = candidates.filter(candidate => available(candidate)?.state === 'eligible' && !entries.some(item => item.candidate.key === candidate.key));
  const failed = entries.filter(item => !item.result || item.result.state === 'failed');
  const primary = tone === 'media' ? 'media' : 'primary';
  const secondary = tone === 'media' ? 'media' : 'secondary';
  const quiet = tone === 'media' ? 'media' : 'quiet';
  const cards = presentation === 'cards';
  const actions = presentation === 'actions';
  const compact = cards || actions;
  const batchActions = <Row><Button label={cards ? captureAllLabel : 'Capture all eligible in this view'} accessibilityLabel="Capture all eligible in this view"
      variant={secondary} size="compact" disabled={disabled || pending || !eligible.length} onPress={() => begin(eligible)} />
      {failed.length ? <Button label={`Retry failed captures (${failed.length})`} variant={primary} size="compact" disabled={disabled || pending} onPress={() => void capture(failed)} /> : null}</Row>;
  return <View style={[styles.list, actions && styles.actionsList]}>
    {cards ? <View style={styles.cardHeader(Platform.OS === 'web' && width >= dialogSidebarBreakpoint)}>
      {header}<View style={styles.batchActions}>{batchActions}</View>
    </View> : !actions ? <View>{batchActions}</View> : null}
    {candidates.map(candidate => {
      const item = entries.find(entry => entry.candidate.key === candidate.key);
      const result = item?.result;
      const status = available(candidate);
      const savedId = result?.state === 'saved' ? result.materialId : status?.state === 'existing' ? status.materialId : null;
      const known = eligibility(candidate);
      const places: readonly SavedCard[] = savedId === null || !compact ? [] : [{ materialId: savedId, schedule: known?.schedule, storage: null },
        ...(known?.externalStorage ?? []).map(storage => ({ materialId: savedId, storage }))];
      const excluded = status?.state === 'excluded' || status?.state === 'existing' && status.excluded;
      const menuActions: ComponentProps<typeof Menu>['actions'] = [
        ...(status?.state === 'existing' && result?.state !== 'saved' ? [{
          id: 'open-saved-material', label: `Open saved ${candidate.content.phrase}`,
          disabled: disabled || pending, onPress: () => onOpenMaterial?.(status.materialId),
        }] : []),
        // A further context for a saved word: its card already has a pill.
        ...(actions && !item && status?.state === 'existing' && !excluded ? [{
          id: 'recapture', label: 'Recapture', disabled: disabled || pending, onPress: () => void begin([candidate]),
        }] : []),
        ...(status && candidate.content.targetId ? [{
          id: 'capture-exclusion',
          label: excluded ? `Allow capture ${candidate.content.phrase}` : `Exclude capture ${candidate.content.phrase}`,
          disabled: disabled || pending, onPress: () => {
            if (candidate.content.targetId) void exclude(client.prepareCaptureExclusion({
              packageId: candidate.content.packageId, targetId: candidate.content.targetId,
            }, !excluded));
          },
        }] : []),
      ];
      const actionSize = actions && width >= 720 ? 'default' : 'compact';
      const checking = !status ? <Text tone={tone} muted variant="caption">Checking capture availability…</Text> : null;
      const exclusion = status && candidate.content.targetId ? <Button label={cards ? excluded ? 'Include in study' : 'Exclude from study'
        : excluded ? `Allow capture ${candidate.content.phrase}` : `Exclude capture ${candidate.content.phrase}`}
        accessibilityLabel={excluded ? `Allow capture ${candidate.content.phrase}` : `Exclude capture ${candidate.content.phrase}`}
        variant={cards ? 'pill' : quiet} surface={tone} size="compact"
        disabled={disabled || pending} onPress={() => {
          if (candidate.content.targetId) void exclude(client.prepareCaptureExclusion({ packageId: candidate.content.packageId, targetId: candidate.content.targetId }, !excluded));
        }} /> : null;
      const content = <View style={actions ? styles.action : cards ? styles.card : styles.item(tone === 'media')}>
        {!actions ? <View style={styles.wordHeading(cards)}>
        {onInspect && cards ? <LinguisticWord text={candidate.headword?.text ?? candidate.surface ?? candidate.content.phrase}
          presentation={candidate.headword ? candidate.headword.presentation : candidate.presentation} variant="listTitle" labelled
          activation={{ status: candidate.knowledgeStatus ?? 'pending', onActivate: anchor => onInspect(candidate, anchor) }} />
          : onInspect ? <InlineWord text={candidate.content.phrase} status={candidate.knowledgeStatus ?? 'pending'}
          variant="body" onActivate={anchor => onInspect(candidate, anchor)} />
          : <Text tone={tone} selectable>{candidate.content.phrase}</Text>}
        {cards ? <View style={styles.meaning}><Text variant="caption" muted align="right" numberOfLines={1}>{meaningLine(candidate.content.meaning)}</Text></View> : null}
        {!cards && status ? <Badge label={excluded ? 'Capture excluded' : status.state === 'existing' ? 'Existing Material' : 'Eligible'}
          state={excluded ? 'warning' : status.state === 'existing' ? 'info' : 'neutral'} /> : null}
        {!cards ? checking : null}</View> : null}
        {cards && candidate.headword ? <Text variant="caption" muted>Encountered as {candidate.content.phrase}</Text> : null}
        {cards ? checking : null}
        {cards ? <Pronunciation reading={candidate.content.sound} presentation={candidate.presentation} size="compact" tone={tone} labelsOnly /> : null}
        <Row tight={actions}>
          {actions ? leading : null}
          {onLocate && !cards ? <Button label={`Locate ${candidate.content.phrase}`} icon="locate" variant={quiet} size="compact"
            onPress={() => onLocate(candidate)} /> : null}
          {cards ? exclusion : null}
          {actions && !item && (!status || status.state === 'excluded') ? <UnavailableFlashcard tone={tone}
            reason={status ? 'This word is excluded from capture.' : availabilityError?.message ?? 'Checking capture availability…'} /> : null}
          {/* In the footer an unsaved capture keeps its Flashcard action in place; pressing it retries the same command. */}
          {status?.state === 'eligible' && (!item || actions && (!result || result.state === 'failed')) ? <Button label={compact ? 'Flashcard' : `Capture ${candidate.content.phrase}`}
            accessibilityLabel={`Capture ${candidate.content.phrase}`} variant={compact ? 'pill' : secondary}
            tone={compact ? 'info' : 'neutral'} surface={tone} icon={compact ? 'plusCircle' : undefined}
            size={actionSize} disabled={disabled || pending} onPress={() => item ? void capture([item]) : begin([candidate])} /> : null}
          {!compact && status?.state === 'existing' && result?.state !== 'saved' ? <Button label={`Open saved ${candidate.content.phrase}`}
            variant={secondary} surface={tone} size={actionSize} disabled={disabled} onPress={() => onOpenMaterial?.(status.materialId)} /> : null}
          {/* A saved word shows where its cards are, in place of the action that would make one. */}
          {places.map(place => <CardPill key={place.storage?.providerId ?? ''} card={place} size={actionSize} tone={tone} disabled={disabled}
            shown={onShowCard ? sameCard(shownCard ?? null, place) : undefined}
            name={onShowCard || place.storage ? undefined : `Open saved ${candidate.content.phrase}`}
            onPress={onShowCard ?? (card => onOpenMaterial?.(card.materialId))} />)}
          {!item && status?.state === 'existing' && !excluded && !actions ? <Button label={compact ? 'Flashcard' : `Capture this context: ${candidate.content.phrase}`}
            accessibilityLabel={`Capture this context: ${candidate.content.phrase}`}
            icon={compact ? 'plusCircle' : undefined} tone={compact ? 'info' : undefined} surface={tone}
            size={actionSize} variant={compact ? 'pill' : secondary} disabled={disabled || pending} onPress={() => void begin([candidate])} /> : null}
          {actions ? renderMenu ? renderMenu(menuActions.filter(action => action.id !== 'open-saved-material'))
            : status ? <Menu label="Capture options" icon="more" disabled={disabled || pending} actions={menuActions} /> : null : null}
          {!compact ? exclusion : null}
        </Row>
        {!actions && result?.state === 'saved' ? <Text tone={tone} accessibilityLiveRegion="polite" testID="capture-receipt">
          {result.reused ? 'Saved earlier' : 'Saved for review'}</Text> : null}
        {item && (!result || result.state === 'failed') ? actions ? result?.state === 'failed' || error
          ? <FailureNotice tone={tone} message="This word wasn’t saved." detail={result?.state === 'failed' ? result.message : error?.detail ?? null}>
            <Button label="Retry" accessibilityLabel={`Retry capture ${candidate.content.phrase}`} variant={primary} size="compact"
              disabled={disabled || pending} onPress={() => void capture([item])} /></FailureNotice> : null
          : <>{result?.state === 'failed' ? <FailureNotice tone={tone} message="This word wasn’t saved." detail={result.message} /> : null}
          <Button label={`Retry capture ${candidate.content.phrase}`} variant={primary} disabled={disabled || pending} onPress={() => void capture([item])} /></> : null}
        {result?.state === 'duplicate' ? <View style={styles.choice}>
          <Text tone={tone}>Choose existing Material or keep this context distinct.</Text>
          <View style={styles.choices}>
            {result.materialIds.map((id, index) => <Button key={id} size="compact" surface={tone}
              label={existingChoice(candidate.content.phrase, result.materialIds, index, existingContexts)}
              variant={secondary} disabled={disabled || pending} onPress={() => void reuse(candidate, id)} />)}
            <Button label="Keep distinct" accessibilityLabel={`Keep distinct ${candidate.content.phrase}`} size="compact" surface={tone}
              variant={primary} disabled={disabled || pending} onPress={() => begin([candidate], true)} />
          </View>
        </View> : null}
      </View>;
      return cards ? <Panel key={candidate.key} inset="compact" material="card"
        onPress={onLocate ? () => onLocate(candidate) : undefined} accessibilityLabel={`Locate ${candidate.content.phrase}`}>{content}</Panel>
        : <View key={candidate.key}>{content}</View>;
    })}
    {/* A footer capture reports its failure beside the word's action above. */}
    {error && !(actions && failed.length) ? <FailureNotice tone={tone} message={error.message} detail={error.detail}>
      {exclusionRetry ? <Button label="Retry capture exclusion" variant={primary} disabled={disabled || pending} onPress={() => void exclude(exclusionRetry)} /> : null}</FailureNotice> : null}
    {availabilityError ? <FailureNotice tone={tone} message={availabilityError.message} detail={availabilityError.detail}>
      <Button label="Retry availability" variant={primary} disabled={disabled || pending} onPress={() => setReload(value => value + 1)} /></FailureNotice> : null}
  </View>;
}
const styles = StyleSheet.create(theme => ({
  action: { gap: theme.spacing.small },
  actionsList: { flexShrink: 1, maxWidth: '100%' },
  choice: { gap: theme.spacing.small, minWidth: 0, flexBasis: '100%' },
  choices: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small, minWidth: 0 },
  list: { gap: theme.spacing.compact, minWidth: 0 },
  batchActions: { alignSelf: 'flex-end' },
  // One header band: it continues the sidebar title's surface material above the darker card list.
  cardHeader: (wide: boolean) => ({ gap: theme.spacing.compact,
    ...(wide ? surface(theme, 'bar', { edges: ['bottom'] }) : {}),
    paddingHorizontal: wide ? theme.spacing.medium : 0,
    paddingBottom: wide ? theme.spacing.medium : 0,
    paddingTop: wide ? theme.spacing.medium : 0,
    marginHorizontal: wide ? -theme.spacing.medium : 0,
    marginTop: wide ? -theme.spacing.medium : 0,
    marginBottom: wide ? theme.spacing.medium + theme.spacing.tiny : 0 }),
  card: { gap: theme.spacing.small },
  wordHeading: (cards: boolean) => ({ flexDirection: 'row', flexWrap: cards ? 'nowrap' : 'wrap',
    alignItems: 'center', gap: cards ? theme.spacing.small : theme.spacing.compact }),
  meaning: { flex: 1, minWidth: 0 },
  item: (media: boolean) => ({ gap: theme.spacing.small, paddingVertical: theme.spacing.small,
    ...divider(theme, 'bottom', media ? 'media' : 'content') }),
}));
