import { useEffect, useMemo, useRef, useState } from 'react';
import { View } from 'react-native';
import type { Conversation, ConversationGeneration, ConversationMessage } from '@mlearn/contracts';
import type { RuntimeClient, Why } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { messageAnchor } from './messageFlow';
import { messageStatusLabel } from './conversationPreview';
import { ActionFeedback } from './MessengerDialogs';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import type { TextAnchor } from '@mlearn/ui/inline-word';
import { text as say, type Phrase } from '@mlearn/texts';
import { ExplanationPanel, SourceActions, useExplanation } from '../explanation';
import { explained, type Failure } from '../failure';

type Actions = {
  readonly client: RuntimeClient; readonly busy: boolean; readonly error: Failure | null; readonly origin: string;
  readonly retry: { readonly origin: string; readonly run: () => Promise<void> } | null;
  readonly act: (action: { readonly origin: string; readonly run: () => Promise<void> }) => Promise<void>;
  readonly refreshCurrent: () => Promise<void>;
  readonly follow: (generation: ConversationGeneration) => void;
  readonly providerChanged: () => void;
};
type Reply = { readonly actions: Actions; readonly message: ConversationMessage; readonly conversation: Conversation };

/** Asks for a fresh response to the message this unfinished reply answered; one stable command per click. */
function retryResponse({ actions, message, conversation }: Reply) {
  const generationId = message.generationId;
  if (!generationId) return;
  let retry: ReturnType<RuntimeClient['prepareConversationRetry']> | null = null;
  let previous: ConversationGeneration | null = null;
  void actions.act({ origin: `message:${message.id}`, run: async () => {
    if (!retry) {
      const [generation, current] = await Promise.all([
        actions.client.conversationGeneration(generationId), actions.client.conversation(conversation.id),
      ]);
      previous = generation;
      retry = actions.client.prepareConversationRetry(generation, current);
    }
    if (!previous) return;
    actions.follow(await actions.client.retryConversationGeneration(retry, previous));
    await actions.refreshCurrent();
  } });
}

/** An unfinished reply says what happened and offers Retry beside it. */
export function ReplyRecovery({ actions, message, conversation, why }: Reply & { readonly why: Why | null }) {
  const retry = <Button label={say('conversation.retryReply')} variant="secondary" size="compact" disabled={actions.busy}
    onPress={() => retryResponse({ actions, message, conversation })} />;
  return message.status === 'failed'
    ? <FailureNotice {...why ? explained(why, say('conversation.replyFailed')) : { message: say('conversation.replyFailed'), detail: null }}>{retry}</FailureNotice> : retry;
}

export function MessageActions({ actions, message, conversation, packageVersion, retryable, row, keepFree, sourceHeader, onReply, onTrace }: Reply & {
  /** The message on screen, which its explanation leaves uncovered. */
  readonly row: () => View | null;
  /** What it leaves free as well: the field below the messages. */
  readonly keepFree: () => View | null;
  readonly sourceHeader: () => View | null;
  readonly packageVersion: string | null; readonly retryable: boolean;
  readonly onReply: () => void; readonly onTrace?: () => void;
}) {
  const host = useRuntime();
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(message.text);
  const [feedback, setFeedback] = useState<Phrase | null>(null);
  const [copyFailed, setCopyFailed] = useState(false);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  const origin = `message:${message.id}`;
  const mutable = !['pending', 'partial', 'deleted'].includes(message.status);
  function edit(remove: boolean) {
    const command = remove ? actions.client.prepareConversationMessageDelete(message)
      : actions.client.prepareConversationMessageEdit(message, text);
    void actions.act({ origin, run: async () => {
      await actions.client.changeConversationMessage(command);
      if (alive.current) { setFeedback(remove ? say('conversation.wasDeleted') : say('conversation.wasUpdated')); setEditing(false); }
      await actions.refreshCurrent();
    } });
  }
  const source = packageVersion && message.status === 'complete' && message.text
    ? messageAnchor(message, conversation.packageId, packageVersion, { start: 0, end: new TextEncoder().encode(message.text).length })
    : null;
  const trigger = useRef<View>(null);
  const place = useRef({ row, keepFree, sourceHeader });
  place.current = { row, keepFree, sourceHeader };
  const anchor = useMemo<TextAnchor>(() => ({ x: 0, y: 0, width: 0, height: 0,
    measure: publish => place.current.row()?.measureInWindow((x, y, width, height) => publish({ x, y, width, height })),
    keepFree: () => place.current.keepFree(),
    sourceHeader: () => place.current.sourceHeader(),
    restoreFocus: () => trigger.current?.focus() }), []);
  const explanation = useExplanation({ client: actions.client, source, onOpen: () => setOpen(false) });
  const main = <>
    <Button label={say('conversation.reply')} variant="secondary" disabled={actions.busy || message.status === 'deleted'}
      onPress={() => { onReply(); setOpen(false); }} />
    {/* Copying changes nothing to retry: a refused clipboard stays refused, so the
        failure stays in this dialog and points to the selectable text above. */}
    {message.text ? <Button label={say('conversation.copyMessage')} variant="secondary" disabled={actions.busy} onPress={() => {
      setCopyFailed(false); setFeedback(null);
      (host.available ? host.copyText(message.text) : Promise.reject(new Error('The host is not available.'))).then(
        () => { if (alive.current) setFeedback(say('state.copied')); },
        () => { if (alive.current) setCopyFailed(true); });
    }} /> : null}
    {mutable ? <Button label={say('conversation.editMessage')} variant="secondary" disabled={actions.busy} onPress={() => setEditing(true)} /> : null}
  </>;
  const remove = mutable ? <Button label={say('conversation.deleteMessage')} variant="quiet" tone="negative" size="compact" disabled={actions.busy} onPress={() => edit(true)} /> : null;
  return <View>
    {explanation.open && source ? <ExplanationPanel client={actions.client} explanation={explanation} source={source} anchor={anchor} /> : null}
    <Dialog open={open} onOpenChange={value => { setOpen(value); setCopyFailed(false); setFeedback(null); }}
      title={message.role === 'user' ? say('conversation.yourMessage') : say('conversation.message')}
      description={messageStatusLabel(message.status) ?? undefined}
      focusTarget={() => explanation.isOpen() ? null : trigger.current}
      trigger={<Button ref={trigger} label={say('conversation.messageActions')} icon="more" iconOnly variant="quiet" size="compact" recessive disabled={actions.busy} />}>
      {message.text ? <Text selectable>{message.text}</Text> : null}
      {source ? <SourceActions client={actions.client} source={source} explanation={explanation} copied={message.text} last={remove}
        onProviderChanged={actions.providerChanged}>{main}</SourceActions> : <><Row>{main}</Row>{remove ? <Row>{remove}</Row> : null}</>}
      {editing ? <>
        <TextField label={say('conversation.messageText')} value={text} onChangeText={setText} multiline editable={!actions.busy} maxLength={8192} />
        <Row><Button label={say('conversation.saveMessage')} disabled={actions.busy || !text.trim()} onPress={() => edit(false)} />
          <Button label={say('conversation.cancelEdit')} variant="quiet" disabled={actions.busy} onPress={() => { setEditing(false); setText(message.text); }} /></Row>
      </> : null}
      {message.generationId && onTrace ? <Button label={say('trace.open')} variant="secondary" onPress={() => { onTrace(); setOpen(false); }} /> : null}
      {retryable ? <Button label={say('conversation.retryReply')} disabled={actions.busy}
        onPress={() => retryResponse({ actions, message, conversation })} /> : null}
      {!source && message.status === 'complete' ? <Text muted variant="caption">{say('conversation.needsAnalysis')}</Text> : null}
      <ActionFeedback actions={actions} origin={origin} />
      {copyFailed ? <FailureNotice message={say('conversation.notCopied')} /> : null}
      {feedback ? <Text variant="caption" muted accessibilityLiveRegion="polite">{feedback}</Text> : null}
    </Dialog>
  </View>;
}
