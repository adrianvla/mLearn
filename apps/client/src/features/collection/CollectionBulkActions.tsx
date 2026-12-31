import type { ComponentProps, Ref } from 'react';
import { useRouter } from 'expo-router';
import type { View } from 'react-native';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Menu } from '@mlearn/ui/menu';
import { Row, Stack } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { TextField } from '@mlearn/ui/text-field';
import { bulkFields, bulkLabel, type CollectionBulkActions } from './useCollectionBulkActions';

/** The bulk actions in the selection bar; `CollectionBulkConfirmation` is what they open. */
export function CollectionBulkBar({ bulk, surface, retrying, additionalActions = [], menuRef }: {
  readonly bulk: CollectionBulkActions;
  readonly surface: 'knowledge' | 'material';
  /** A failed selection change waits for its Retry: that stands in for the bulk action, which is off until then. */
  readonly retrying: boolean;
  readonly additionalActions?: ComponentProps<typeof Menu>['actions'];
  readonly menuRef?: Ref<View>;
}) {
  const { disabled, triggers } = bulk;
  return <>
    {retrying ? null : surface === 'knowledge' ? <Button label="Add to Material" accessibilityLabel="Add selected to Material" variant="secondary" size="compact" disabled={disabled}
      ref={node => { triggers.current.add = node; }} onPress={() => bulk.propose({ kind: 'add', distinct: bulk.distinct })} />
      : <Button label="Edit selected" variant="secondary" size="compact" disabled={disabled}
        ref={node => { triggers.current.edit = node; }}
        onPress={() => { bulk.setReplacement(''); bulk.propose({ kind: 'edit', patch: bulk.editPatch() }); }} />}
    <Menu label="Selection actions" icon="more" variant="quiet"
      ref={node => {
        triggers.current.exclude = node; triggers.current.include = node; triggers.current.remove = node;
        if (typeof menuRef === 'function') menuRef(node);
        else if (menuRef) menuRef.current = node;
      }}
      actions={[
        ...(surface === 'knowledge' ? [{
          id: 'distinct', label: 'One Material per item', disabled, current: bulk.distinct, onPress: () => bulk.setDistinct(value => !value),
        }] : [
          { id: 'exclude', label: 'Exclude selected', disabled, onPress: () => bulk.propose({ kind: 'exclude', excluded: true }) },
          { id: 'include', label: 'Include selected', disabled, onPress: () => bulk.propose({ kind: 'exclude', excluded: false }) },
          { id: 'remove', label: 'Remove selected', disabled, onPress: () => bulk.propose({ kind: 'remove' }) },
        ]),
        { id: 'refresh', label: 'Refresh changes', disabled: bulk.loading, onPress: bulk.refresh },
        ...additionalActions,
      ]} />
  </>;
}

/** Confirms a proposed bulk change. */
export function CollectionBulkConfirmation({ bulk }: { readonly bulk: CollectionBulkActions }) {
  const { proposal } = bulk;
  const proposedCount = proposal ? proposal.selection.targetCount + proposal.selection.materialCount : 0;
  return <Dialog open={proposal !== null} onOpenChange={open => { if (!open) bulk.setProposal(null); }}
    title={proposal ? `${bulkLabel(proposal.action)}: ${proposedCount} items` : 'Bulk change'}
    description="Selected items only. Changed or unavailable items are reported."
    focusTarget={() => bulk.confirmation.current}>
    {proposal?.action.kind === 'add' ? <Text>
      The installed package supplies each target's default sense. These entries have no source association.
      {proposal.action.distinct ? ' A distinct copy is created even when Material already exists.' : ' Exact matches are reused; other matching entries are reported as duplicates.'}
    </Text> : null}
    {proposal?.action.kind === 'edit' ? <>
      <Select label="Replace field" value={bulk.field} options={bulkFields} onValueChange={value => {
        const selected = bulkFields.find(option => option.value === value);
        if (selected) { bulk.setField(selected.value); bulk.setReplacement(''); }
      }} />
      <TextField label={bulk.field === 'examples' ? 'Replacement examples (one per line)' : 'Replacement text'}
        multiline value={bulk.replacement} onChangeText={bulk.setReplacement}
        maxLength={bulk.field === 'phrase' || bulk.field === 'sound' ? 2048 : 32768} />
      <Text variant="caption">This replaces the chosen field on every selected item. Empty text clears that field.</Text>
    </> : null}
    {proposal?.action.kind === 'exclude' ? <Text>What you know and what you answered is kept.</Text> : null}
    {proposal?.action.kind === 'remove' ? <Text>You can undo this under Select items for 30 days, until you clear its results. Reviews that are open and what you answered are kept.</Text> : null}
    <Row><Button label="Cancel change" variant="secondary" onPress={() => bulk.setProposal(null)} />
      <Button label="Apply bulk change" tone={proposal?.action.kind === 'remove' ? 'negative' : 'neutral'} onPress={bulk.apply} /></Row>
  </Dialog>;
}

/** Progress, failures and results of bulk changes, shown with the collection below the selection bar. */
export function CollectionBulkStatus({ bulk }: { readonly bulk: CollectionBulkActions }) {
  const router = useRouter();
  const { submission, jobs, current, page, loading, error, controlling } = bulk;
  if (!submission && !jobs.length && !loading && !error) return null;
  return <Stack>
    {submission ? <Stack>
      <Text accessibilityLiveRegion="polite">{submission.pending ? `Submitting ${bulkLabel(submission.command.action)}…` : 'Submission not confirmed.'}</Text>
      {submission.error ? <FailureNotice message={submission.error.message} detail={submission.error.detail} /> : null}
      <Row>{submission.pending ? <Button label="Cancel bulk operation" variant="secondary" size="compact"
        disabled={controlling} onPress={() => void bulk.control(submission.command.commandId, 'cancel')} />
        : <Button label="Retry bulk submission" variant="secondary" size="compact"
          onPress={() => void bulk.run(submission.command, submission.retry)} />}</Row>
    </Stack> : null}
    {jobs.length ? <Select label="Retained bulk operation" size="compact" value={bulk.currentId} disabled={loading}
      options={jobs.map((job, index) => ({
        value: job.command.commandId,
        label: `${index + 1}: ${bulkLabel(job.command.action)} · ${job.phase} · ${job.processed}/${job.total}`,
      }))} onValueChange={id => void bulk.load(id)} /> : null}
    {loading ? <Text accessibilityLiveRegion="polite">Loading bulk results…</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label="Retry" accessibilityLabel="Retry loading bulk results" variant="secondary" size="compact" disabled={loading}
        onPress={() => void bulk.load(bulk.currentId)} />
    </FailureNotice> : null}
    {current ? <Stack>
      <Text testID={`bulk-status-${current.command.commandId}`} accessibilityLiveRegion="polite">{current.phase} · {current.processed} of {current.total} processed
        {' · '}{current.succeeded} succeeded · {current.duplicates} duplicates · {current.failed} failed</Text>
      {current.message ? <Text accessibilityRole="alert">{current.message}</Text> : null}
      <Row>{current.phase === 'running' ? submission?.pending && submission.command.commandId === current.command.commandId
        ? null : <Button label="Cancel bulk operation" variant="secondary" size="compact"
          disabled={controlling} onPress={() => void bulk.control(current.command.commandId, 'cancel')} /> : <>
        {current.command.action.kind === 'remove' && current.restored < current.succeeded ? <Button label="Undo removal" variant="secondary"
          size="compact" disabled={!!submission || controlling} onPress={() => void bulk.control(current.command.commandId, 'undo')} /> : null}
        {current.failed > 0 || current.processed < current.total ? <Button label="Retry unfinished items" variant="secondary"
          size="compact" disabled={!!submission || controlling} onPress={() => void bulk.run(current.command, true)} /> : null}
        <Button label="Clear bulk results" variant="quiet" size="compact" disabled={!!submission || controlling}
          onPress={() => void bulk.control(current.command.commandId, 'release')} />
      </>}</Row>
      {page?.items.map(item => <Stack key={item.entry.item.kind === 'material' ? item.entry.item.id : item.entry.item.targetId}>
        <Text>{item.label}</Text>
        {item.outcome === null ? <Text variant="caption" muted>Not processed</Text>
          : item.outcome.state === 'failed' ? <FailureNotice message="This item wasn’t changed." detail={item.outcome.message} />
          : item.outcome.state === 'duplicate' ? <Text variant="caption">Existing Material: {item.outcome.materialIds.join(', ')}</Text>
          : item.outcome.state === 'removed' ? <Text variant="caption">Removed · revision {item.outcome.committedRevision}</Text>
          : <Row><Text variant="caption">{item.outcome.state === 'restored' ? 'Brought back' : item.outcome.reused ? 'Reused' : 'Saved'} · revision {item.outcome.committedRevision}</Text>
            <Button label="Open Material" variant="quiet" size="compact"
              onPress={() => {
                if (item.outcome?.state === 'saved' || item.outcome?.state === 'restored') router.push({ pathname: '../materials', params: { id: item.outcome.materialId } });
              }} /></Row>}
      </Stack>)}
      <Row><Button label="First bulk result page" variant="secondary" size="compact"
        disabled={loading || bulk.after === null} onPress={() => void bulk.load(bulk.currentId)} />
        <Button label="Next bulk result page" variant="secondary" size="compact"
          disabled={loading || page?.next == null} onPress={() => void bulk.load(bulk.currentId, page?.next ?? null)} /></Row>
    </Stack> : null}
  </Stack>;
}
