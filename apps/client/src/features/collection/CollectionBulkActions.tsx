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
import type { MaterialBulkPhase } from '@mlearn/contracts';
import { text, type Phrase } from '@mlearn/texts';
import { explained } from '../failure';
import { bulkFields, bulkLabel, type CollectionBulkActions } from './useCollectionBulkActions';

const phases: Record<MaterialBulkPhase, Phrase> = {
  running: text('bulk.running'), completed: text('bulk.completed'), failed: text('bulk.failed'), cancelled: text('bulk.cancelled'), interrupted: text('bulk.interrupted'),
};

/** The bulk actions in the selection bar; `CollectionBulkConfirmation` is what they open. */
export function CollectionBulkBar({ bulk, list, retrying, additionalActions = [], menuRef }: {
  readonly bulk: CollectionBulkActions;
  readonly list: 'knowledge' | 'material';
  /** A failed selection change waits for its Retry: that stands in for the bulk action, which is off until then. */
  readonly retrying: boolean;
  readonly additionalActions?: ComponentProps<typeof Menu>['actions'];
  readonly menuRef?: Ref<View>;
}) {
  const { disabled, triggers } = bulk;
  return <>
    {retrying ? null : list === 'knowledge' ? <Button label={text('bulk.add')} accessibilityLabel={text('bulk.addSelected')} variant="secondary" size="compact" disabled={disabled}
      ref={node => { triggers.current.add = node; }} onPress={() => bulk.propose({ kind: 'add', distinct: bulk.distinct })} />
      : <Button label={text('bulk.editSelected')} variant="secondary" size="compact" disabled={disabled}
        ref={node => { triggers.current.edit = node; }}
        onPress={() => { bulk.setReplacement(''); bulk.propose({ kind: 'edit', patch: bulk.editPatch() }); }} />}
    <Menu label={text('selection.actions')} icon="more" variant="quiet"
      ref={node => {
        triggers.current.exclude = node; triggers.current.include = node; triggers.current.remove = node;
        if (typeof menuRef === 'function') menuRef(node);
        else if (menuRef) menuRef.current = node;
      }}
      actions={[
        ...(list === 'knowledge' ? [{
          id: 'distinct', label: text('bulk.onePerItem'), disabled, current: bulk.distinct, onPress: () => bulk.setDistinct(value => !value),
        }] : [
          { id: 'exclude', label: text('bulk.excludeSelected'), disabled, onPress: () => bulk.propose({ kind: 'exclude', excluded: true }) },
          { id: 'include', label: text('bulk.includeSelected'), disabled, onPress: () => bulk.propose({ kind: 'exclude', excluded: false }) },
          { id: 'remove', label: text('bulk.removeSelected'), disabled, onPress: () => bulk.propose({ kind: 'remove' }) },
        ]),
        { id: 'refresh', label: text('bulk.refresh'), disabled: bulk.loading, onPress: bulk.refresh },
        ...additionalActions,
      ]} />
  </>;
}

/** Confirms a proposed bulk change. */
export function CollectionBulkConfirmation({ bulk }: { readonly bulk: CollectionBulkActions }) {
  const { proposal } = bulk;
  const proposedCount = proposal ? proposal.selection.itemCount + proposal.selection.materialCount : 0;
  return <Dialog open={proposal !== null} onOpenChange={open => { if (!open) bulk.setProposal(null); }}
    title={proposal ? text('bulk.confirmTitle', { action: bulkLabel(proposal.action), count: proposedCount }) : text('bulk.title')}
    description={text('bulk.help')}
    focusTarget={() => bulk.confirmation.current}>
    {proposal?.action.kind === 'add' ? <Text>{text(proposal.action.distinct ? 'bulk.addHelpDistinct' : 'bulk.addHelp')}</Text> : null}
    {proposal?.action.kind === 'edit' ? <>
      <Select label={text('bulk.field')} value={bulk.field} options={bulkFields} onValueChange={value => {
        const selected = bulkFields.find(option => option.value === value);
        if (selected) { bulk.setField(selected.value); bulk.setReplacement(''); }
      }} />
      <TextField label={bulk.field === 'examples' ? text('bulk.newExamples') : text('bulk.newText')}
        multiline value={bulk.replacement} onChangeText={bulk.setReplacement}
        maxLength={bulk.field === 'phrase' || bulk.field === 'sound' ? 2048 : 32768} />
      <Text variant="caption">{text('bulk.editHelp')}</Text>
    </> : null}
    {proposal?.action.kind === 'exclude' ? <Text>{text('bulk.excludeHelp')}</Text> : null}
    {proposal?.action.kind === 'remove' ? <Text>{text('bulk.removeHelp')}</Text> : null}
    <Row><Button label={text('bulk.cancelChange')} variant="secondary" onPress={() => bulk.setProposal(null)} />
      <Button label={text('bulk.apply')} tone={proposal?.action.kind === 'remove' ? 'negative' : 'neutral'} onPress={bulk.apply} /></Row>
  </Dialog>;
}

/** Progress, failures and results of bulk changes, shown with the collection below the selection bar. */
export function CollectionBulkStatus({ bulk }: { readonly bulk: CollectionBulkActions }) {
  const router = useRouter();
  const { submission, jobs, current, page, loading, error, controlling } = bulk;
  if (!submission && !jobs.length && !loading && !error) return null;
  return <Stack>
    {submission ? <Stack>
      <Text accessibilityLiveRegion="polite">{submission.pending ? text('bulk.submitting', { action: bulkLabel(submission.command.action) }) : text('bulk.notConfirmedYet')}</Text>
      {submission.error ? <FailureNotice message={submission.error.message} detail={submission.error.detail} /> : null}
      <Row>{submission.pending ? <Button label={text('bulk.cancel')} variant="secondary" size="compact"
        disabled={controlling} onPress={() => void bulk.control(submission.command.commandId, 'cancel')} />
        : <Button label={text('bulk.retry')} variant="secondary" size="compact"
          onPress={() => void bulk.run(submission.command, submission.retry)} />}</Row>
    </Stack> : null}
    {jobs.length ? <Select label={text('bulk.retained')} size="compact" value={bulk.currentId} disabled={loading}
      options={jobs.map((job, index) => ({
        value: job.command.commandId,
        label: text('bulk.job', { number: index + 1, action: bulkLabel(job.command.action), phase: phases[job.phase], done: job.processed, all: job.total }),
      }))} onValueChange={id => void bulk.load(id)} /> : null}
    {loading ? <Text accessibilityLiveRegion="polite">{text('bulk.loading')}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label={text('action.retry')} accessibilityLabel={text('bulk.retryResults')} variant="secondary" size="compact" disabled={loading}
        onPress={() => void bulk.load(bulk.currentId)} />
    </FailureNotice> : null}
    {current ? <Stack>
      <Text testID={`bulk-status-${current.command.commandId}`} accessibilityLiveRegion="polite">{text('bulk.status', { phase: phases[current.phase],
        done: current.processed, all: current.total, succeeded: current.succeeded, duplicates: current.duplicates, failed: current.failed })}</Text>
      {current.failure ? <FailureNotice {...explained(current.failure, text('bulk.stoppedEarly'))} /> : null}
      <Row>{current.phase === 'running' ? submission?.pending && submission.command.commandId === current.command.commandId
        ? null : <Button label={text('bulk.cancel')} variant="secondary" size="compact"
          disabled={controlling} onPress={() => void bulk.control(current.command.commandId, 'cancel')} /> : <>
        {current.command.action.kind === 'remove' && current.restored < current.succeeded ? <Button label={text('bulk.undoRemoval')} variant="secondary"
          size="compact" disabled={!!submission || controlling} onPress={() => void bulk.control(current.command.commandId, 'undo')} /> : null}
        {current.failed > 0 || current.processed < current.total ? <Button label={text('bulk.retryUnfinished')} variant="secondary"
          size="compact" disabled={!!submission || controlling} onPress={() => void bulk.run(current.command, true)} /> : null}
        <Button label={text('bulk.clearResults')} variant="quiet" size="compact" disabled={!!submission || controlling}
          onPress={() => void bulk.control(current.command.commandId, 'release')} />
      </>}</Row>
      {page?.items.map(item => <Stack key={item.entry.item.kind === 'material' ? item.entry.item.id : item.entry.item.itemId}>
        <Text>{item.label}</Text>
        {item.outcome === null ? <Text variant="caption" muted>{text('bulk.notProcessed')}</Text>
          : item.outcome.state === 'failed' ? <FailureNotice {...explained(item.outcome.failure, text('bulk.itemNotChanged'))} />
          : item.outcome.state === 'duplicate' ? <Text variant="caption">{text('bulk.existing', { materials: item.outcome.materialIds })}</Text>
          : item.outcome.state === 'removed' ? <Text variant="caption">{text('bulk.removedAt', { revision: item.outcome.committedRevision })}</Text>
          : <Row><Text variant="caption">{text(item.outcome.state === 'restored' ? 'bulk.restoredAt' : item.outcome.reused ? 'bulk.reusedAt' : 'bulk.savedAt', { revision: item.outcome.committedRevision })}</Text>
            <Button label={text('bulk.openMaterial')} variant="quiet" size="compact"
              onPress={() => {
                if (item.outcome?.state === 'saved' || item.outcome?.state === 'restored') router.push({ pathname: '../materials', params: { id: item.outcome.materialId } });
              }} /></Row>}
      </Stack>)}
      <Row><Button label={text('bulk.firstPage')} variant="secondary" size="compact"
        disabled={loading || bulk.after === null} onPress={() => void bulk.load(bulk.currentId)} />
        <Button label={text('bulk.nextPage')} variant="secondary" size="compact"
          disabled={loading || page?.next == null} onPress={() => void bulk.load(bulk.currentId, page?.next ?? null)} /></Row>
    </Stack> : null}
  </Stack>;
}
