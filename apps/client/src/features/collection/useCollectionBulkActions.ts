import { useCallback, useRef, useState } from 'react';
import { useFocusEffect } from 'expo-router';
import type { View } from 'react-native';
import type {
  CollectionSelection, MaterialBulkAction, MaterialBulkPage, MaterialBulkPatch, MaterialBulkStart, MaterialBulkStatus,
} from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase } from '@mlearn/texts';
import { failure, type Failure } from '../failure';

export const bulkFields = [
  { value: 'phrase', label: text('material.phrase') }, { value: 'sound', label: text('card.reading') },
  { value: 'meaning', label: text('knowledge.meaning') }, { value: 'context', label: text('material.context') },
  { value: 'notes', label: text('material.notes') }, { value: 'examples', label: text('material.examples') },
] as const;
export type BulkField = typeof bulkFields[number]['value'];
type Trigger = MaterialBulkAction['kind'] | 'include';
type Proposal = { readonly selection: CollectionSelection; readonly action: MaterialBulkAction };
type Submission = { readonly command: MaterialBulkStart; readonly retry: boolean; readonly pending: boolean; readonly error: Failure | null };
export type CollectionBulkActions = ReturnType<typeof useCollectionBulkActions>;

export function bulkLabel(action: MaterialBulkAction): Phrase {
  switch (action.kind) {
    case 'add': return action.distinct ? text('bulk.addDistinct') : text('bulk.add');
    case 'edit': return text('material.editOne');
    case 'exclude': return action.excluded ? text('material.exclude') : text('material.include');
    case 'remove': return text('bulk.remove');
  }
}

/**
 * One owner for a screen's bulk Material changes: the selection bar proposes
 * them and the status below the bar reports their progress and results.
 */
export function useCollectionBulkActions({ client, selection, blocked, onChanged }: {
  readonly client: RuntimeClient | null;
  readonly selection: CollectionSelection | null;
  readonly blocked: boolean;
  readonly onChanged: () => void;
}) {
  const [jobs, setJobs] = useState<MaterialBulkStatus[]>([]);
  const [currentId, setCurrentId] = useState('');
  const [page, setPage] = useState<MaterialBulkPage | null>(null);
  const [after, setAfter] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [controlling, setControlling] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [submission, setSubmission] = useState<Submission | null>(null);
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [field, setField] = useState<BulkField>('notes');
  const [replacement, setReplacement] = useState('');
  const [distinct, setDistinct] = useState(false);
  const owner = useRef<object | null>(null);
  const request = useRef(0);
  const active = useRef('');
  const submitting = useRef<{ readonly commandId: string } | null>(null);
  const confirmation = useRef<View>(null);
  const triggers = useRef<Record<Trigger, View | null>>({
    add: null, edit: null, exclude: null, include: null, remove: null,
  });
  const latestChanged = useRef(onChanged);
  latestChanged.current = onChanged;

  async function load(id = active.current, cursor: string | null = null) {
    const scope = owner.current;
    if (!scope || !client) return;
    const ticket = ++request.current;
    setLoading(true); setError(null);
    try {
      const values = await client.materialBulkJobs();
      const selected = values.find(value => value.command.commandId === id)
        ?? values.find(value => value.phase === 'running') ?? values[0];
      const selectedId = selected?.command.commandId ?? '';
      const selectedCursor = selectedId === id ? cursor : null;
      const result = selected ? await client.materialBulkResults(selectedId, selectedCursor) : null;
      if (owner.current !== scope || request.current !== ticket) return;
      active.current = selectedId;
      setJobs(values); setCurrentId(selectedId); setPage(result); setAfter(selectedCursor);
      setSubmission(previous => previous && !previous.pending
        && values.some(value => value.command.commandId === previous.command.commandId) ? null : previous);
    } catch (cause) {
      if (owner.current === scope && request.current === ticket)
        setError(failure(cause, text('bulk.resultsLost')));
    } finally {
      if (owner.current === scope && request.current === ticket) setLoading(false);
    }
  }

  useFocusEffect(useCallback(() => {
    if (!client) return;
    const scope = {}; owner.current = scope;
    submitting.current = null; setControlling(false);
    setSubmission(previous => previous ? { ...previous, pending: false } : null);
    void load();
    return () => { if (owner.current === scope) { owner.current = null; request.current++; } };
  }, [client]));

  async function run(command: MaterialBulkStart, retry: boolean) {
    const scope = owner.current;
    if (!scope || !client || submitting.current) return;
    const operation = { commandId: command.commandId }; submitting.current = operation;
    setSubmission({ command, retry, pending: true, error: null }); setError(null);
    try {
      const status = retry ? await client.retryMaterialBulk(command.commandId) : await client.startMaterialBulk(command);
      if (owner.current !== scope || submitting.current !== operation) return;
      setSubmission(null);
      latestChanged.current();
      if (status.resultsAvailable) await load(command.commandId);
      else {
        await load();
        if (owner.current === scope) setError({ message: text('bulk.alreadyCleared'), detail: null });
      }
    } catch (cause) {
      if (owner.current === scope && submitting.current === operation) {
        setSubmission({ command, retry, pending: false, error: failure(cause, text('bulk.notConfirmed')) });
        await load(command.commandId);
      }
    } finally { if (submitting.current === operation) submitting.current = null; }
  }

  async function control(commandId: string, kind: 'cancel' | 'release' | 'undo') {
    const scope = owner.current;
    if (!scope || !client || controlling) return;
    setControlling(true); setError(null);
    // Invalidate an older status read before admitting the change.
    request.current++;
    setLoading(false);
    try {
      switch (kind) {
        case 'cancel': await client.cancelMaterialBulk(commandId); break;
        case 'release': await client.releaseMaterialBulk(commandId); break;
        case 'undo': await client.undoMaterialBulk(commandId); break;
      }
      if (owner.current === scope) {
        if (kind === 'cancel') {
          if (submitting.current?.commandId === commandId) submitting.current = null;
          setSubmission(previous => previous?.command.commandId === commandId ? null : previous);
        }
        latestChanged.current();
        await load(kind === 'release' ? '' : commandId);
      }
    } catch (cause) {
      if (owner.current === scope) setError(failure(cause, kind === 'undo' ? text('bulk.notRestored')
        : text('bulk.notStopped')));
    } finally { if (owner.current === scope) setControlling(false); }
  }

  const running = submission?.pending || jobs.some(value => value.phase === 'running');
  const count = selection ? selection.targetCount + selection.materialCount : 0;
  const disabled = blocked || count === 0 || !!submission || running;
  function propose(action: MaterialBulkAction) {
    if (selection && !disabled) {
      confirmation.current = triggers.current[action.kind === 'exclude' && !action.excluded ? 'include' : action.kind];
      setError(null); setProposal({ selection, action });
    }
  }
  function editPatch(): MaterialBulkPatch {
    const patch: MaterialBulkPatch = { phrase: null, sound: null, meaning: null, context: null, notes: null, examples: null };
    switch (field) {
      case 'phrase': case 'sound': case 'meaning': case 'context': case 'notes':
        patch[field] = replacement; break;
      case 'examples': patch.examples = replacement === '' ? [] : replacement.split('\n'); break;
    }
    return patch;
  }
  function apply() {
    if (!proposal || !client) return;
    try {
      const action = proposal.action.kind === 'edit' ? { kind: 'edit' as const, patch: editPatch() } : proposal.action;
      const command = client.prepareMaterialBulk(proposal.selection.id, action);
      setProposal(null); void run(command, false);
    } catch (cause) { setError(failure(cause, text('bulk.notPrepared'))); setProposal(null); }
  }
  return {
    jobs, currentId, page, after, loading, controlling, error, submission, proposal, field, replacement, distinct,
    disabled, confirmation, triggers, current: jobs.find(value => value.command.commandId === currentId),
    load, run, control, propose, apply, editPatch, setProposal, setField, setReplacement, setDistinct,
    refresh: () => { latestChanged.current(); void load(); },
  };
}
