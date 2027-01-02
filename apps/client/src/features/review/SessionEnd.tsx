import { useEffect, useState } from 'react';
import type { ReviewSession } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Panel } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { text, type Phrase } from '@mlearn/texts';

type Sharing = { readonly title: string; readonly institution: string; readonly queued: boolean; readonly shared: boolean };

/** Why Review is over: the learner ended it, or there is nothing left to ask. Neither is a failure. */
function reason({ mode, state, end, completed }: ReviewSession): Phrase | null {
  if (mode.kind !== 'continuous' && mode.kind !== 'finite') return null;
  if (state === 'stopped') return text('review.over.ended');
  switch (end) {
    case 'missed_rests': return text('review.over.anotherDay');
    case 'missed_waits': return text('review.over.missedWaits');
    case 'nothing_helps': return completed ? text('review.over.nothingMore') : text('review.over.nothing');
    case undefined: return null;
  }
}

export function SessionEnd({ client, session, purpose, onDone }: {
  readonly client: RuntimeClient;
  readonly session: ReviewSession;
  readonly purpose: Phrase;
  readonly onDone: () => void;
}) {
  const sharing = useAssignment(client, session);
  const why = reason(session);
  const name = sharing?.title ?? purpose;
  return <Panel>
    <Text variant="listTitle">{why ?? (session.state === 'stopped' ? text('review.over.endedNamed', { name }) : text('review.over.completeNamed', { name }))}</Text>
    {sharing?.shared ? <Text variant="caption" muted testID="assignment-sharing">
      {sharing.queued ? text('review.over.sharedLater', { institution: sharing.institution }) : text('review.over.shared', { institution: sharing.institution })}
    </Text> : null}
    <Button label={text('action.done')} onPress={onDone} />
  </Panel>;
}

/** Practice of one assigned Material names its assignment; completion goes out through the managed delivery queue. */
function useAssignment(client: RuntimeClient, session: ReviewSession): Sharing | null {
  const [sharing, setSharing] = useState<Sharing | null>(null);
  const materialId = session.mode.kind === 'practice' && session.mode.items.length === 1 ? session.mode.items[0]?.materialId : null;
  const finished = session.state === 'complete';
  useEffect(() => {
    if (!materialId || !finished) return;
    let live = true;
    // Delivery is attempted first so "queued" means it could not leave, not that it had not been tried yet.
    void client.deliverManaged().catch(() => undefined).then(() => client.managed()).then(accounts => {
      const account = accounts.find(item => item.assignments.some(assignment => assignment.materialId === materialId));
      const assignment = account?.assignments.find(item => item.materialId === materialId);
      if (live && account && assignment) setSharing({ title: assignment.title, institution: account.institution,
        queued: account.pending > 0, shared: account.completion });
    }, () => undefined);
    return () => { live = false; };
  }, [client, materialId, finished]);
  return sharing;
}
