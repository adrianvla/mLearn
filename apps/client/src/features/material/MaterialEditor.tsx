import { forwardRef, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { AccessibilityInfo, Platform, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { AuthoredMediaId, Material, MaterialContent, MaterialCreate, MaterialEdit } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { MaterialMedia } from './MaterialMedia';
import { MaterialFields } from './MaterialFields';
import { useAwaitedMedia } from './useAwaitedMedia';
import { mediaImportOf, releaseStaged, type MaterialMediaHost, type StagedMedia } from './media';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { LanguageScope } from '../linguistic';
import { Text } from '@mlearn/ui/text';
import { Button } from '@mlearn/ui/button';
import { Panel, Row } from '@mlearn/ui/layout';
import { text, type Phrase } from '@mlearn/texts';

export type MaterialEditorHandle = {
  readonly requestLeave: (proceed: () => void) => void;
  readonly replace: (material: Material) => void;
};

export const MaterialEditor = forwardRef<MaterialEditorHandle, {
  readonly client: RuntimeClient;
  readonly authoredMedia: MaterialMediaHost | null;
  readonly initial: MaterialContent;
  readonly material?: Material;
  readonly onSaved?: (material: Material) => void;
  readonly onPropose?: (material: Material, trigger: View | null) => void;
  readonly onAuthor?: (material: Material) => void;
  readonly navigationPending?: boolean;
  readonly renderFrame?: (body: ReactNode, blocked: boolean) => ReactNode;
}>(function MaterialEditor({ client, authoredMedia, initial, material, onSaved, onPropose, onAuthor,
  navigationPending = false, renderFrame }, ref) {
  const [draft, setDraft] = useState(initial);
  const [base, setBase] = useState(material);
  const awaited = useAwaitedMedia(client, base);
  const [excluded, setExcluded] = useState(material?.excluded ?? false);
  const [pending, setPending] = useState(false);
  const [mediaPending, setMediaPending] = useState(false);
  const locked = useRef(false);
  const proposeTrigger = useRef<View>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [conflict, setConflict] = useState(false);
  const [receipt, setReceipt] = useState<Phrase | null>(null);
  const [retry, setRetry] = useState<MaterialCreate | MaterialEdit | null>(null);
  const [duplicates, setDuplicates] = useState<Material[]>([]);
  const [staged, setStaged] = useState<readonly StagedMedia[]>([]);
  const [boundStaged, setBoundStaged] = useState<readonly string[]>([]);
  const [departing, setDeparting] = useState(false);
  const leaveIntent = useRef<(() => void) | null>(null);
  const cancelDeparture = useRef<View>(null);
  const saveTrigger = useRef<View>(null);
  const focusedDeparture = useRef(false);
  const stagedRef = useRef<readonly StagedMedia[]>([]);
  stagedRef.current = staged;
  const inFlight = useRef<readonly StagedMedia[] | null>(null);
  const owner = useRef<object | null>({});
  const dirty = retry !== null || staged.length > 0 || excluded !== (base?.excluded ?? false)
    || JSON.stringify(draft) !== JSON.stringify(base?.content ?? initial);
  function cancelLeave() {
    leaveIntent.current = null;
    setDeparting(false);
    if (Platform.OS === 'web') saveTrigger.current?.focus();
    else if (saveTrigger.current) AccessibilityInfo.sendAccessibilityEvent(saveTrigger.current, 'focus');
  }
  useImperativeHandle(ref, () => ({
    replace: replaceDraft,
    requestLeave(proceed) {
      if (leaveIntent.current) { cancelLeave(); return; }
      if (locked.current || mediaPending || dirty) {
        leaveIntent.current = proceed;
        setDeparting(true);
      } else proceed();
    },
  }), [dirty, mediaPending]);
  useLayoutEffect(() => {
    focusedDeparture.current = false;
    if (departing && Platform.OS === 'web') cancelDeparture.current?.focus();
  }, [departing]);
  useEffect(() => {
    if (!departing || pending || locked.current || mediaPending || dirty || !leaveIntent.current) return;
    const proceed = leaveIntent.current;
    leaveIntent.current = null;
    setDeparting(false);
    proceed();
  }, [departing, pending, mediaPending, dirty]);
  useEffect(() => {
    const scope = {};
    owner.current = scope;
    return () => {
      if (owner.current === scope) owner.current = null;
      leaveIntent.current = null;
      // A durable save in flight keeps ownership of its imports and releases
      // them when it settles; everything else is abandoned temp work.
      for (const item of stagedRef.current) if (!inFlight.current?.includes(item)) releaseStaged(item);
    };
  }, []);
  function replaceDraft(item: Material, message: Phrase | null = null) {
    for (const staged of stagedRef.current) releaseStaged(staged);
    stagedRef.current = [];
    setStaged([]); setBoundStaged([]);
    setBase(item); setDraft(item.content); setExcluded(item.excluded);
    setRetry(null); setError(null); setConflict(false); setDuplicates([]);
    setReceipt(message);
  }
  function stage(item: StagedMedia) {
    const replaced = stagedRef.current.find(existing => existing.key === item.key);
    if (replaced) releaseStaged(replaced);
    stagedRef.current = [...stagedRef.current.filter(existing => existing.key !== item.key), item];
    setStaged(stagedRef.current);
    setBoundStaged(previous => previous.filter(key => key !== item.key));
    setReceipt(null);
  }
  function discardStaged(key: string) {
    const item = stagedRef.current.find(existing => existing.key === key);
    if (item) releaseStaged(item);
    stagedRef.current = stagedRef.current.filter(existing => existing.key !== key);
    setStaged(stagedRef.current);
    setBoundStaged(previous => previous.filter(value => value !== key));
  }
  function removeAttachment(mediaId: AuthoredMediaId) {
    setDraft(previous => ({ ...previous, attachments: previous.attachments.filter(item => item.mediaId !== mediaId) }));
    setReceipt(null);
  }
  async function save(command: MaterialCreate | MaterialEdit, imports: readonly StagedMedia[]) {
    if (locked.current) return;
    locked.current = true;
    const scope = owner.current;
    inFlight.current = imports;
    setPending(true); setError(null); setReceipt(null); setConflict(false); setDuplicates([]);
    try {
      const outcome = 'id' in command ? await client.updateMaterial(command) : await client.createMaterial(command);
      const accepted = outcome.status === 'saved' && !outcome.reused;
      // Saved imports are durable now; the host-owned temp copies are released
      // even when this editor unmounted while the write was in flight.
      if (accepted) for (const item of imports) releaseStaged(item);
      if (!scope || owner.current !== scope) {
        if (!accepted) for (const item of imports) releaseStaged(item);
        return;
      }
      setRetry(null);
      if (accepted) {
        setStaged(previous => previous.filter(item => !imports.includes(item)));
        setBoundStaged(previous => previous.filter(key => !imports.some(item => item.key === key)));
      }
      switch (outcome.status) {
        case 'duplicate': setDuplicates(outcome.items); break;
        case 'saved':
          if (outcome.reused) {
            // Quick capture reuses exact identity. This authoring editor keeps
            // its unsaved fields/imports until the user chooses that existing item.
            setDuplicates([outcome.material]);
            break;
          }
          setBase(outcome.material);
          setDraft(outcome.material.content);
          setExcluded(outcome.material.excluded);
          // Revision numbers are runtime bookkeeping; the learner needs to know the save landed.
          setReceipt(outcome.material.revision !== outcome.committedRevision
            ? text('material.savedChangedSince') : text('material.saved'));
          onSaved?.(outcome.material);
          break;
      }
    } catch (cause) {
      if (scope && owner.current === scope) {
        const conflicted = cause instanceof RuntimeError && cause.code === 'conflict';
        setError(failure(cause, conflicted ? text('material.changedElsewhere') : text('material.changesNotSaved')));
        setRetry(command);
        setConflict(conflicted);
      } else for (const item of imports) releaseStaged(item);
    } finally {
      inFlight.current = null;
      locked.current = false;
      if (scope && owner.current === scope) setPending(false);
    }
  }
  function submit(distinct = false) {
    if (mediaPending || navigationPending) return;
    try {
      const prepared = base ? client.prepareMaterialEdit(base, draft, excluded) : client.prepareMaterial(draft, distinct);
      const imports = stagedRef.current;
      const command = imports.length ? { ...prepared, mediaImports: imports.map(item => ({
        ...mediaImportOf(item),
        ...(boundStaged.includes(item.key) ? { audioBinding: {
          packageId: draft.packageId, targetId: draft.targetId, phrase: draft.phrase,
        } } : {}),
      })) } : prepared;
      void save(command, imports);
    } catch (cause) { setError(failure(cause, text('material.notPrepared'))); }
  }
  async function reload() {
    if (!base || locked.current) return;
    const scope = owner.current;
    locked.current = true; setPending(true);
    try {
      const latest = await client.material(base.id);
      if (scope && owner.current === scope) {
        // Reload the CAS base while preserving every unsaved authored field.
        setBase(latest); setRetry(null); setConflict(false); setError(null);
        setReceipt(text('material.latestLoaded'));
      }
    } catch (cause) {
      if (scope && owner.current === scope) setError(failure(cause, text('material.latestLost')));
    } finally { locked.current = false; if (scope && owner.current === scope) setPending(false); }
  }
  const retryActions = retry ? <>
    {conflict ? <Button label={text('material.reloadLatest')} disabled={pending} onPress={() => void reload()} />
      : <Button label={text('material.retrySave')} disabled={pending} onPress={() => void save(retry, stagedRef.current)} />}
    <Button label={text('material.continueEditing')} variant="secondary" disabled={pending} onPress={() => { setRetry(null); setError(null); }} />
  </> : null;
  const body = <LanguageScope packageId={draft.packageId}><View style={styles.editor}>
    {departing ? <Panel>
      <Text accessibilityRole="alert">{text('material.saveBeforeLeaving')}</Text>
      {pending ? <Text accessibilityLiveRegion="polite">{text('material.waitingForSave')}</Text> : null}
      <Row>
        <Button label={text('material.save')} disabled={pending || mediaPending || navigationPending}
          onPress={() => { if (retry) void save(retry, stagedRef.current); else submit(); }} />
        <Button label={text('action.discard')} variant="secondary" disabled={pending || mediaPending} onPress={() => {
          if (!leaveIntent.current || locked.current || mediaPending) return;
          const proceed = leaveIntent.current;
          leaveIntent.current = null; setDeparting(false);
          proceed();
        }} />
        <Button ref={cancelDeparture} label={text('action.cancel')} variant="quiet" onPress={cancelLeave}
          onLayout={() => {
            if (Platform.OS !== 'web' && !focusedDeparture.current && cancelDeparture.current) {
              focusedDeparture.current = true;
              AccessibilityInfo.sendAccessibilityEvent(cancelDeparture.current, 'focus');
            }
          }} />
      </Row>
    </Panel> : null}
    <View style={styles.save}>
      <Row><Button ref={saveTrigger} label={base ? text('action.saveChanges') : text('material.saveNew')} testID="material-save" busy={pending}
        disabled={!!retry || mediaPending || navigationPending || !!base && !dirty} onPress={() => submit()} />
        {dirty ? <Text variant="caption" muted>{text('material.unsaved')}</Text> : base ? <Text variant="caption" muted>{text('material.allSaved')}</Text> : null}
      </Row>
      {receipt ? <Text accessibilityLiveRegion="polite" testID="material-result">{receipt}</Text> : null}
      {error ? <FailureNotice testID="material-error" message={error.message} detail={error.detail}>{retryActions}</FailureNotice>
        : retryActions ? <Row>{retryActions}</Row> : null}
      {duplicates.length ? <View style={styles.reference} testID="material-duplicates">
        <Text variant="section">{text('material.existing')}</Text>
        {duplicates.map(item => <Button key={item.id} label={text('material.useExisting', { word: item.content.phrase })}
          detail={item.content.context || item.content.meaning} variant="secondary"
          disabled={pending || mediaPending || navigationPending} onPress={() => {
            // The abandoned draft's staged imports were never saved; release them.
            replaceDraft(item, text('material.existingSelected')); onSaved?.(item);
          }} />)}
        <Button label={text('material.keepDistinct')} disabled={pending} onPress={() => submit(true)} />
      </View> : null}
    </View>
    <MaterialFields value={draft} disabled={pending || !!retry || navigationPending} onChange={(update, key) => {
      setDraft(update);
      if (key === 'phrase') setBoundStaged([]);
      setReceipt(null);
    }} />
    {authoredMedia ? <MaterialMedia key={base?.id ?? 'new'} host={authoredMedia} source={draft.source} base={base} awaited={awaited}
      attachments={draft.attachments} staged={staged} disabled={pending || !!retry || navigationPending}
      canBindAudio={draft.phrase.trim().length > 0} boundStaged={boundStaged}
      onBindStaged={(key, bound) => {
        setBoundStaged(previous => bound ? [...previous.filter(value => value !== key), key] : previous.filter(value => value !== key));
        setReceipt(null);
      }}
      onBindAttachment={(mediaId, bound) => {
        setDraft(previous => ({ ...previous, attachments: previous.attachments.map(item => item.mediaId === mediaId
          ? { ...item, audioBinding: bound ? { packageId: previous.packageId, targetId: previous.targetId, phrase: previous.phrase } : null }
          : item) }));
        setReceipt(null);
      }}
      onBusyChange={setMediaPending}
      onStage={stage} onDiscardStaged={discardStaged} onRemoveAttachment={removeAttachment} /> : null}
    {base ? <Row><Button label={excluded ? text('material.include') : text('material.exclude')} variant="secondary"
      disabled={pending || !!retry || navigationPending} accessibilityState={{ selected: excluded }} onPress={() => setExcluded(value => !value)} />
      <Text variant="caption">{excluded ? text('material.isExcluded') : text('material.isIncluded')}</Text></Row> : null}
    {base && onPropose ? <Button ref={proposeTrigger} label={text('proposal.proposeChanges')} variant="secondary"
      disabled={pending || !!retry || mediaPending || navigationPending} onPress={() => onPropose(base, proposeTrigger.current)} /> : null}
    {base && onAuthor ? <Button label={text('material.createQuestions')} variant="secondary"
      disabled={dirty || pending || mediaPending || navigationPending || base.excluded}
      onPress={() => onAuthor(base)} /> : null}
  </View></LanguageScope>;
  return renderFrame ? renderFrame(body, pending || mediaPending || navigationPending || departing) : body;
});

const styles = StyleSheet.create(theme => ({
  editor: { gap: theme.spacing.compact, minWidth: 0 },
  save: { gap: theme.spacing.small, paddingBottom: theme.spacing.small },
  reference: { gap: theme.spacing.small, paddingVertical: theme.spacing.small },
}));
