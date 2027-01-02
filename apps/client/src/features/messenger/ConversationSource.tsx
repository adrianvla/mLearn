import { useEffect, useRef, useState } from 'react';
import type { ConversationAnalysisBatch, Response } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Text } from '@mlearn/ui/text';
import { AnnotatedText } from '../annotated-text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { LanguageScope, useLanguageLook } from '../linguistic';
import { useDrawnWriting } from '@mlearn/ui/writing';
import { text } from '@mlearn/texts';
import { Inspector, type Inspection } from '../inspector';
import { around, lookUpMetText, reads, type MeetingRecorder } from '../meeting';
import { SourceActions } from '../explanation';
import { messageAnchor } from './messageFlow';
import { candidatesOf } from '@mlearn/runtime-client';

type Original = Extract<Response, { type: 'conversation_material_source' }>;
const readOnly = text('conversation.originalReadOnly');

/** A captured revision is distinct from the editable current conversation. */
export function ConversationSource({ client, meetings, materialId, proposalId, reviewSessionId, reviewEncounterId, onKnowledgeChanged }: {
  readonly client: RuntimeClient;
  readonly meetings: MeetingRecorder;
  readonly materialId?: string;
  readonly proposalId?: string;
  readonly reviewSessionId?: string;
  readonly reviewEncounterId?: string;
  readonly onKnowledgeChanged: () => void;
}) {
  const [open, setOpen] = useState(true);
  const originKey = JSON.stringify([materialId, proposalId, reviewSessionId, reviewEncounterId]);
  const [snapshot, setSnapshot] = useState<{ key: string; value: Original } | null>(null);
  const original = snapshot?.key === originKey ? snapshot.value : null;
  const writing = useDrawnWriting(useLanguageLook(original?.anchor.packageId).writing);
  const scope = useRef<object | null>(null);
  const [batch, setBatch] = useState<ConversationAnalysisBatch | null>(null);
  const [inspection, setInspection] = useState<Inspection | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let active = true;
    const owner = {};
    scope.current = owner;
    setOpen(true);
    setPending(true);
    setError(null);
    setBatch(null);
    setInspection(null);
    const read = async () => {
      const result = materialId ? await client.returnMaterialSource(materialId)
        : proposalId ? await client.returnMaterialProposalSource(proposalId)
        : reviewSessionId && reviewEncounterId ? await client.returnReviewSource(reviewSessionId, reviewEncounterId) : null;
      if (!result || result.type !== 'conversation_material_source')
        throw new Error('This saved source does not identify an original conversation message.');
      if (!active) return;
      setSnapshot({ key: originKey, value: result });
      const prepared = await client.analyzeConversationSource(result.anchor);
      if (active) setBatch(prepared);
    };
    void read().catch((cause: unknown) => {
      if (active) setError(failure(cause, text('conversation.originalLost')));
    }).finally(() => { if (active) setPending(false); });
    return () => { active = false; if (scope.current === owner) scope.current = null; };
  }, [client, materialId, proposalId, reviewSessionId, reviewEncounterId, reload]);
  const analyzed = original ? batch?.messages.find(message => message.messageId === original.message.id
    && message.messageRevision === original.message.revision
    && message.contentRevision === original.message.contentRevision) : null;
  const selected = original ? new TextDecoder().decode(new TextEncoder().encode(original.anchor.text).subarray(
    original.anchor.locator.selectionStart, original.anchor.locator.selectionEnd,
  )) : '';
  return <>
    <LanguageScope packageId={original?.anchor.packageId}><Dialog open={open} onOpenChange={value => { setOpen(value); if (!value) setInspection(null); }}
      title={text('conversation.capturedMessage')} description={original
        ? text('conversation.originalOf', { conversation: original.conversation.title, revision: original.message.revision })
        : text('conversation.restoringOriginal')}
      trigger={<Button label={text('conversation.capturedSource')} variant="quiet" size="compact" onPress={() => setOpen(true)} />}>
      {selected ? <Text variant="heading" selectable>{selected}</Text> : null}
      {original ? <>
        <AnnotatedText variant="body" rawText={original.message.text} analysis={analyzed ?? null}
          packageId={batch?.packageId}
          annotations={batch?.annotations.filter(value => value.messageId === original.message.id) ?? []}
          onInspect={(token, anchor) => {
            if (!batch || !analyzed) return;
            const word = { sourceForm: token.displayText ?? token.text, words: candidatesOf(token),
              sourceAnchor: messageAnchor(original.message, batch.packageId, batch.packageVersion, token),
              ...around({ sound: reads(token) }) };
            setInspection({
              ...word, context: original.message.text, openedAt: meetings.opened(lookUpMetText('messenger', batch.packageId, writing, word)),
              packageRevision: batch.packageRevision, anchor, showContext: true,
            });
          }} />
        <SourceActions client={client} source={original.anchor} explanation={null} explanationDisabledReason={readOnly} />
        {original.conversation.discarded ? <Text variant="caption" muted>
          {text('conversation.threadDiscarded')}
        </Text> : null}
      </> : null}
      {pending ? <Text accessibilityLiveRegion="polite">{text('conversation.preparingOriginal')}</Text> : null}
      {error ? <FailureNotice message={error.message} detail={error.detail}>
        <Button label={text('conversation.retryOriginal')} variant="secondary" onPress={() => setReload(value => value + 1)} /></FailureNotice> : null}
      <Button label={text('conversation.closeOriginal')} variant="secondary" onPress={() => { setOpen(false); setInspection(null); }} />
    </Dialog></LanguageScope>
    {inspection && original ? <Inspector inspection={inspection} packageId={original.anchor.packageId}
      client={client} readOnlySourceReason={readOnly} onClose={() => setInspection(null)}
      onChanged={async () => {
        const owner = scope.current;
        const refreshed = await client.analyzeConversationSource(original.anchor);
        if (owner && scope.current === owner) { setBatch(refreshed); onKnowledgeChanged(); }
      }} /> : null}
  </>;
}
