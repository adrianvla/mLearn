import { useCallback, useEffect, useRef, useState } from 'react';
import { useFocusEffect } from 'expo-router';
import type {
  CollectionItemId, CollectionQuery, CollectionSelection, CollectionSelectionCreate,
} from '@mlearn/contracts';
import { failureOf, type RuntimeClient } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import { failure, type Failure } from '../failure';

/** Only as many selections are kept, so one of them has to go first. Every other failure keeps plain Retry. */
function full(cause: unknown): boolean {
  const why = failureOf(cause);
  return why?.kind === 'too_much' && why.what === 'selections';
}

function key(item: CollectionItemId): string {
  switch (item.kind) {
    case 'item': return item.itemId;
    case 'material': return item.id;
  }
}

/** View state for native frozen selections, shared by both real collection consumers. */
export function useCollectionSelection(
  client: RuntimeClient | null,
  query: CollectionQuery,
  items: readonly CollectionItemId[],
) {
  const [enabled, setEnabled] = useState(false);
  const [selection, setSelection] = useState<CollectionSelection | null>(null);
  const [retained, setRetained] = useState<CollectionSelection[]>([]);
  const [membership, setMembership] = useState<ReadonlySet<string> | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure & { readonly full?: boolean } | null>(null);
  const [attempt, setAttempt] = useState<CollectionSelectionCreate | null>(null);
  const [revision, setRevision] = useState(0);
  const owner = useRef<object | null>(null);
  const busy = useRef(false);
  const visibleKey = JSON.stringify(items);

  useFocusEffect(useCallback(() => {
    if (!client || !enabled) return;
    const scope = {}; owner.current = scope;
    busy.current = false; setPending(false);
    void client.collectionSelections().then(values => {
      if (owner.current !== scope) return;
      setRetained(values);
      setSelection(previous => values.find(value => value.id === previous?.id) ?? null);
      setRevision(value => value + 1);
    }).catch((cause: unknown) => {
      if (owner.current === scope) setError(failure(cause, text('selection.lost')));
    });
    return () => { if (owner.current === scope) owner.current = null; };
  }, [client, enabled]));

  useEffect(() => {
    setMembership(null);
    if (!client || !enabled || !selection) return;
    let active = true;
    void client.collectionSelectionMembership(selection.id, query, [...items]).then(rows => {
      if (active) setMembership(new Set(rows.filter(row => row.selected).map(row => key(row.item))));
    }).catch((cause: unknown) => {
      if (active) setError(failure(cause, text('selection.notChecked')));
    });
    return () => { active = false; };
  }, [client, enabled, selection?.id, query.packageId, query.list, visibleKey, revision]);

  async function submit(command: CollectionSelectionCreate) {
    if (!client || !owner.current || busy.current) return;
    const scope = owner.current;
    const previous = selection;
    busy.current = true; setPending(true); setError(null); setAttempt(command);
    try {
      const selected = await client.createCollectionSelection(command);
      if (owner.current === scope) { setSelection(selected); setAttempt(null); }
      // A bulk job owns its original snapshot until its recovery results clear.
      // Do not silently release pinned snapshots when a row is toggled.
      if (previous && previous.id !== selected.id) {
        const retained = await client.collectionSelections();
        if (retained.find(value => value.id === previous.id)?.inUse === false)
          await client.releaseCollectionSelection(previous.id);
      }
      const values = await client.collectionSelections();
      if (owner.current === scope) setRetained(values);
    } catch (cause) {
      if (owner.current === scope) setError(full(cause)
        ? { ...failure(cause, text('selection.full')), full: true }
        : failure(cause, text('selection.notChanged')));
    } finally {
      if (owner.current === scope) { busy.current = false; setPending(false); }
    }
  }

  async function refresh() {
    if (!client || !owner.current || busy.current) return;
    const scope = owner.current;
    busy.current = true; setPending(true); setError(null);
    try {
      const values = await client.collectionSelections();
      if (owner.current === scope) {
        setRetained(values);
        setSelection(previous => values.find(value => value.id === previous?.id) ?? null);
        setRevision(value => value + 1);
      }
    } catch (cause) {
      if (owner.current === scope) setError(failure(cause, text('selection.notReloaded')));
    } finally {
      if (owner.current === scope) { busy.current = false; setPending(false); }
    }
  }

  async function clear() {
    if (!client || !selection || !owner.current || busy.current) return;
    const scope = owner.current;
    busy.current = true; setPending(true); setError(null);
    try {
      await client.releaseCollectionSelection(selection.id);
      const values = await client.collectionSelections();
      if (owner.current === scope) { setSelection(null); setRetained(values); setMembership(null); }
    } catch (cause) {
      if (owner.current === scope) setError(failure(cause, text('selection.notCleared')));
    } finally {
      if (owner.current === scope) { busy.current = false; setPending(false); }
    }
  }

  const compatible = !selection || selection.itemCount === 0
    || query.list === 'knowledge' && selection.packageId === query.packageId;
  const blocked = pending || attempt !== null;
  return {
    enabled, setEnabled, selection, retained, pending, error, attempt,
    count: selection ? selection.itemCount + selection.materialCount : 0,
    /** Selected, but not in the list that is in view: a search or another page hides them. Null until that is known. */
    hidden: selection && membership ? selection.itemCount + selection.materialCount - membership.size : null,
    blocked,
    canToggle: !blocked && compatible && (!selection || membership !== null),
    selected: (item: CollectionItemId) => membership?.has(key(item)) ?? false,
    toggle(item: CollectionItemId) {
      if (!client || blocked || !compatible || selection && membership === null) return;
      const selected = membership?.has(key(item)) ?? false;
      void submit(client.prepareCollectionSelection(selection ? {
        kind: 'amend', selectionId: selection.id, query,
        add: selected ? [] : [item], remove: selected ? [item] : [],
      } : { kind: 'items', query, items: [item] }));
    },
    matching() {
      if (client && !blocked) void submit(client.prepareCollectionSelection({ kind: 'matching', query }));
    },
    choose(id: string) {
      // Choosing an existing scope is not another write. After a failed write,
      // this explicit change of intent must still allow saved-scope recovery.
      // The native receipt/handle survives; ordinary Retry keeps its command.
      if (!pending) {
        setSelection(retained.find(value => value.id === id) ?? null);
        setAttempt(null); setError(null);
      }
    },
    retry() { if (attempt) void submit(attempt); },
    refresh,
    clear,
  };
}
