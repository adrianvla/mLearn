import { useEffect, useState } from 'react';
import type { ReviewSession } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Panel } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';

type Sharing = { readonly title: string; readonly institution: string; readonly queued: boolean; readonly shared: boolean };

/** A Review with nothing admitted ended because nothing was due; that is not a failure. */
export function nothingDue(session: ReviewSession): boolean {
  return session.mode.kind === 'continuous' && session.state === 'complete' && session.completed === 0;
}

export function SessionEnd({ client, session, purpose, onDone, onPractice }: {
  readonly client: RuntimeClient;
  readonly session: ReviewSession;
  readonly purpose: string;
  readonly onDone: () => void;
  readonly onPractice: () => void;
}) {
  const sharing = useAssignment(client, session);
  if (nothingDue(session)) return <Panel>
    <Text>Nothing is due now.</Text>
    <Button label="Word Practice" onPress={onPractice} />
  </Panel>;
  const done = `${session.completed} ${session.completed === 1 ? 'item' : 'items'} done`;
  const ended = session.state === 'stopped' ? 'ended' : 'complete';
  return <Panel>
    <Text variant="listTitle">{sharing ? `${sharing.title} ${ended}` : `${purpose} ${ended}`}</Text>
    <Text variant="caption" muted>{done}</Text>
    {sharing?.shared ? <Text variant="caption" muted testID="assignment-sharing">
      {sharing.queued ? `${sharing.institution} gets this when you’re back online.` : `Shared with ${sharing.institution}.`}
    </Text> : null}
    <Button label="Done" onPress={onDone} />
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
