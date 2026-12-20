import { useEffect, useState } from 'react';
import type { AssessmentResult, ReviewSession } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';

const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;

/** The runtime owns the assessment clock; this only counts down between its readings. */
export function AssessmentStatus({ client, session, onResults }: {
  readonly client: RuntimeClient;
  readonly session: ReviewSession;
  readonly onResults: () => void;
}) {
  const [reading, setReading] = useState<{ result: AssessmentResult; at: number } | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [unreadable, setUnreadable] = useState(false);
  useEffect(() => {
    let live = true;
    client.assessmentResult(session.id).then(result => {
      if (live) { setReading({ result, at: Date.now() }); setUnreadable(false); }
    }, () => { if (live) setUnreadable(true); });
    return () => { live = false; };
  }, [client, session.id, session.revision]);
  const limit = reading?.result.timeLimitSeconds ?? null;
  const running = session.state === 'active' && limit !== null;
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [running]);
  const finished = session.state === 'complete' || session.state === 'stopped';
  if (finished) return <Button label="Show results" onPress={onResults} />;
  if (unreadable) return <Text variant="caption">The time left couldn’t be read; your answers are still saved.</Text>;
  if (!reading || limit === null) return <Text variant="caption" muted>Untimed · closed book</Text>;
  const elapsed = reading.result.elapsedSeconds + (running ? Math.max(0, Math.floor((now - reading.at) / 1000)) : 0);
  const left = limit - elapsed;
  return <Row>
    <Text accessibilityLiveRegion={left <= 0 ? 'polite' : 'none'} testID="assessment-clock">
      {left > 0 ? `Time left ${clock(left)}` : 'Time is up · later answers aren’t scored'}
    </Text>
    <Text variant="caption" muted>Closed book · pausing stops the clock</Text>
  </Row>;
}
