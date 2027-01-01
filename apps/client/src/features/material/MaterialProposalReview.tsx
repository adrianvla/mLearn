import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { useRouter } from 'expo-router';
import type {
  Material, MaterialContent, MaterialProposal, MaterialProposalDecision, MaterialProposalPage,
  MaterialProposalReceipt, MaterialProposalReview, MaterialSuggestion, SourceAnchor,
} from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { MaterialFields } from './MaterialFields';
import { MaterialGenerationControls } from './MaterialGenerationControls';
import { emptyMaterial } from './content';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import { LanguageScope } from '../linguistic';

const states: Record<MaterialProposal['state']['state'], Phrase> = {
  pending: text('proposal.pending'), accepted: text('proposal.accepted'), rejected: text('proposal.rejected'),
};

/** Unsubmitted fields live here; proposal identity, review and receipts stay native-owned. */
export function MaterialProposalReview({ client, open, onOpenChange, focusTarget, seed, source, onChanged, onOpenMaterial, onReturnToSource }: {
  readonly client: RuntimeClient;
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  readonly focusTarget: () => View | null;
  readonly seed: Material | null;
  readonly source?: SourceAnchor;
  readonly onChanged?: () => void;
  readonly onOpenMaterial: (id: string) => void;
  readonly onReturnToSource?: () => void;
}) {
  const router = useRouter();
  const [page, setPage] = useState<MaterialProposalPage | null>(null);
  const [after, setAfter] = useState<string | null>(null);
  const [pendingOnly, setPendingOnly] = useState(true);
  const [reload, setReload] = useState(0);
  const [loading, setLoading] = useState(false);
  const [listError, setListError] = useState<Failure | null>(null);
  const [proposal, setProposal] = useState<MaterialProposal | null>(null);
  const [draft, setDraft] = useState<MaterialContent | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [feedback, setFeedback] = useState<Phrase | null>(null);
  const [retry, setRetry] = useState<MaterialSuggestion | MaterialProposalReview | null>(null);
  const [conflict, setConflict] = useState(false);
  const [duplicates, setDuplicates] = useState<string[]>([]);
  const mounted = useRef(true);
  const locked = useRef(false);
  const selected = useRef<object | null>(null);
  const seedIdentity = seed ? `${seed.id}:${seed.revision}` : JSON.stringify(source);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; selected.current = null; };
  }, []);
  useEffect(() => {
    if (!seed && !source) return;
    selected.current = null;
    const content = seed ? { ...seed.content, attachments: [] } : source ? {
      ...emptyMaterial(source.packageId), source, context: source.text,
      phrase: new TextDecoder().decode(new TextEncoder().encode(source.text).subarray(
        source.locator.selectionStart, source.locator.selectionEnd)),
    } : null;
    setProposal(null); setDraft(content);
    setRetry(null); setError(null); setFeedback(null); setDuplicates([]); setConflict(false);
  }, [seedIdentity]);
  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true); setListError(null);
    void client.materialProposals({ after, packageId: null, pendingOnly }).then(value => {
      if (active) setPage(value);
    }).catch((cause: unknown) => {
      if (active) setListError(failure(cause, text('proposal.listLost')));
    }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [client, open, after, pendingOnly, reload]);
  const dirty = !!proposal && !!draft && JSON.stringify(draft) !== JSON.stringify(proposal.content);
  async function show(id: string, retainDraft = false) {
    if (locked.current) return;
    locked.current = true; setBusy(true); setError(null);
    const request = {}; selected.current = request;
    try {
      const item = await client.materialProposal(id);
      if (mounted.current && selected.current === request) {
        setProposal(item);
        if (!retainDraft) setDraft(item.content);
        setRetry(null); setConflict(false); setDuplicates([]); setFeedback(null);
      }
    } catch (cause) {
      if (mounted.current && selected.current === request)
        setError(failure(cause, text('proposal.notOpened')));
    } finally { locked.current = false; if (mounted.current) setBusy(false); }
  }
  function received(receipt: MaterialProposalReceipt) {
    setProposal(receipt.proposal); setDraft(receipt.proposal.content);
    setRetry(null); setConflict(false);
    setDuplicates(receipt.acceptance?.state === 'duplicate' ? receipt.acceptance.materialIds : []);
    if (receipt.acceptance?.state === 'saved') {
      setFeedback(receipt.acceptance.reused ? text('proposal.alreadySaved') : text('material.saved'));
      onChanged?.();
    } else if (receipt.acceptance?.state === 'duplicate') {
      setFeedback(text('proposal.existingFound'));
    } else {
      setFeedback(receipt.proposal.state.state === 'rejected' ? text('proposal.wasRejected') : text('proposal.savedForReview'));
    }
    setReload(value => value + 1);
  }
  async function save(command: MaterialSuggestion | MaterialProposalReview) {
    if (locked.current) return;
    locked.current = true; setBusy(true); setError(null); setFeedback(null);
    try {
      const receipt = 'content' in command ? await client.suggestMaterial(command) : await client.reviewMaterialProposal(command);
      if (mounted.current) received(receipt);
    } catch (cause) {
      if (mounted.current) {
        setRetry(command);
        const conflicted = cause instanceof RuntimeError && cause.code === 'conflict';
        setConflict(conflicted);
        setError(failure(cause, conflicted ? text('proposal.changedElsewhere') : text('proposal.decisionNotSaved')));
      }
    } finally { locked.current = false; if (mounted.current) setBusy(false); }
  }
  function review(decision: MaterialProposalDecision) {
    if (!proposal) return;
    void save(client.prepareMaterialProposalReview(proposal, decision));
  }
  function submit() {
    if (!draft) return;
    try {
      if (!proposal) {
        void save(client.prepareMaterialSuggestion(draft, seed ? { id: seed.id, revision: seed.revision } : null));
      } else if (dirty) review({ kind: 'edit', patch: {
        phrase: draft.phrase, sound: draft.sound, meaning: draft.meaning,
        context: draft.context, notes: draft.notes, examples: draft.examples,
      } });
      else review({ kind: 'accept', distinct: false });
    } catch (cause) { setError(failure(cause, text('proposal.notPrepared'))); }
  }
  async function returnSource() {
    if (!proposal || locked.current) return;
    locked.current = true; setBusy(true); setError(null);
    try {
      const result = await client.returnMaterialProposalSource(proposal.id);
      if (!mounted.current) return;
      onOpenChange(false);
      onReturnToSource?.();
      if (result.type === 'conversation_material_source') {
        router.push({ pathname: '../messenger', params: {
          id: result.conversation.id, messageId: result.message.id, messageSequence: String(result.message.sequence),
          proposalId: proposal.id,
        } });
      } else {
        router.push({ pathname: result.type === 'material_source' ? '/watch' : '../reader',
          params: { id: result.window.source.id, proposalId: proposal.id } });
      }
    } catch (cause) {
      if (mounted.current) setError(failure(cause, text('proposal.sourceNotOpened')));
    } finally { locked.current = false; if (mounted.current) setBusy(false); }
  }
  const editable = !proposal || proposal.state.state === 'pending';
  const retryAction = retry ? conflict && proposal ? <Button label={text('proposal.reload')} disabled={busy}
      onPress={() => { if (proposal) void show(proposal.id, true); }} />
    : <Button label={text('proposal.retryAction')} disabled={busy} onPress={() => void save(retry)} /> : null;
  return <LanguageScope packageId={seed?.content.packageId ?? source?.packageId}><Dialog open={open} onOpenChange={onOpenChange} focusTarget={focusTarget}
    title={text('proposal.title')} description={text('proposal.help')}>
    <MaterialGenerationControls client={client} open={open}
      basis={seed ? { kind: 'material', material: { id: seed.id, revision: seed.revision } }
        : source ? { kind: 'source', source } : null}
      onCollected={() => { setAfter(null); setReload(value => value + 1); }}
      onProposal={id => void show(id)} />
    {draft ? <View style={styles.stack}>
      <Row><Text variant="section">{proposal ? proposal.state.state === 'pending' ? text('proposal.review') : text(proposal.state.state === 'accepted' ? 'proposal.isAccepted' : 'proposal.isRejected') : text('proposal.propose')}</Text>
        <Button label={text('proposal.back')} variant="quiet" disabled={busy || !!retry} onPress={() => {
          selected.current = null; setProposal(null); setDraft(null); setError(null); setFeedback(null); setDuplicates([]);
        }} /></Row>
      {proposal?.replaces || !proposal && seed ? <Text variant="caption" muted>{text('proposal.replaces', { revision: proposal?.replaces?.revision ?? seed?.revision ?? 0 })}</Text> : null}
      <MaterialFields value={draft} disabled={!editable || busy || !!retry} onChange={update => {
        setDraft(current => current ? update(current) : current); setFeedback(null); setDuplicates([]);
      }} />
      {editable ? <Row>
        <Button label={!proposal ? text('proposal.save') : dirty ? text('proposal.saveEdits') : text('proposal.accept')}
          testID="material-proposal-submit" busy={busy} disabled={!!retry} onPress={submit} />
        {proposal ? <Button label={text('proposal.reject')} variant="secondary" disabled={busy || !!retry}
          onPress={() => review({ kind: 'reject' })} /> : null}
      </Row> : null}
      {proposal?.content.source ? <Button label={text('proposal.returnToSource')} variant="quiet" disabled={busy}
        onPress={() => void returnSource()} /> : null}
      {proposal?.state.state === 'accepted' ? <Button label={text('material.openSavedOne')} variant="secondary"
        onPress={() => {
          if (proposal.state.state === 'accepted') {
            onOpenChange(false);
            onOpenMaterial(proposal.state.materialId);
          }
        }} /> : null}
      {feedback ? <Text accessibilityLiveRegion="polite" testID="material-proposal-result">{feedback}</Text> : null}
      {error ? <FailureNotice message={error.message} detail={error.detail}>{retryAction}</FailureNotice>
        : retryAction ? <Row>{retryAction}</Row> : null}
      {duplicates.length ? <View style={styles.stack}>
        {duplicates.map(id => <Button key={id} label={text('material.openExisting')} detail={id} variant="secondary" disabled={busy}
          onPress={() => { onOpenChange(false); onOpenMaterial(id); }} />)}
        {!proposal?.replaces ? <Button label={text('proposal.keepDistinct')} disabled={busy || !!retry}
          onPress={() => review({ kind: 'accept', distinct: true })} /> : null}
      </View> : null}
    </View> : <View style={styles.stack}>
      <Row><Button label={text('proposal.pendingOnly')} variant="secondary" accessibilityState={{ selected: pendingOnly }}
        onPress={() => { setAfter(null); setPendingOnly(value => !value); }} />
        <Button label={text('proposal.refresh')} variant="quiet" disabled={loading} onPress={() => setReload(value => value + 1)} /></Row>
      {loading ? <Text accessibilityLiveRegion="polite">{text('proposal.loading')}</Text> : null}
      {listError ? <FailureNotice message={listError.message} detail={listError.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('proposal.retry')} variant="secondary" disabled={loading}
          onPress={() => setReload(value => value + 1)} />
      </FailureNotice> : null}
      {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
      {!loading && page?.items.length === 0 ? <Text>{text('proposal.none')}</Text> : null}
      {page?.items.map(item => <LanguageScope key={item.id} packageId={item.content.packageId}><Button label={item.content.phrase} detail={text('proposal.line', { state: states[item.state.state], meaning: item.content.meaning })}
        variant="secondary" disabled={busy || loading} onPress={() => void show(item.id)} /></LanguageScope>)}
      <Row><Button label={text('proposal.firstPage')} variant="secondary" disabled={loading || after === null} onPress={() => setAfter(null)} />
        <Button label={text('proposal.nextPage')} variant="secondary" disabled={loading || !page?.next}
          onPress={() => setAfter(page?.next ?? null)} /></Row>
    </View>}
  </Dialog></LanguageScope>;
}

const styles = StyleSheet.create(theme => ({
  stack: { gap: theme.spacing.compact, minWidth: 0 },
}));
