import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import type { MaterialCreate, SourceRecord } from '@mlearn/contracts';
import type { CaptureResult, RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Row } from '@mlearn/ui/layout';
import { captureSourcePage } from './captureSource';
import { meaningLine } from '../linguistic';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase } from '@mlearn/texts';
import { explained, failure, type Failure } from '../failure';

/** One reason stands for all of them: words of one video are refused for the same one. */
function notSaved(results: readonly CaptureResult[]): Failure {
  const first = results.find(result => result.state === 'failed');
  return first ? explained(first.failure, text('capture.someNotSaved')) : { message: text('capture.someNotSaved'), detail: null };
}

/** A source-scoped operation; only its current native page stays in memory. */
export function SourceCapture({ client, source, onChanged }: {
  readonly client: RuntimeClient;
  readonly source: SourceRecord;
  readonly onChanged?: () => void;
}) {
  const operation = useRef<AbortController | null>(null);
  const cursor = useRef<number | null>(null);
  const failures = useRef<readonly MaterialCreate[]>([]);
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState<Phrase | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [retry, setRetry] = useState(false);
  const [saved, setSaved] = useState(0);
  const identity = JSON.stringify([source.id, source.mediaRevision, source.subtitleRevision,
    source.packageId, source.packageVersion, source.subtitleOffsetMs, source.playbackRate]);
  const current = useRef(identity); current.current = identity;
  useEffect(() => {
    cursor.current = null; failures.current = [];
    setPending(false); setMessage(null); setError(null); setRetry(false); setSaved(0);
    return () => { operation.current?.abort(); operation.current = null; };
  }, [identity]);
  async function run() {
    if (operation.current) return;
    const controller = new AbortController();
    operation.current = controller;
    setPending(true); setError(null); setRetry(false);
    setMessage(text('capture.savingVideo'));
    const active = () => current.current === identity && operation.current === controller;
    try {
      if (failures.current.length) {
        const commands = failures.current;
        const results = await client.captureMaterials({ packageId: source.packageId, commands: [...commands] });
        if (!active()) return;
        setSaved(value => value + results.filter(result => result.state === 'saved').length);
        failures.current = commands.filter(command => results.some(result => result.commandId === command.commandId && result.state === 'failed'));
        if (failures.current.length) {
          setError(notSaved(results));
          setRetry(true); return;
        }
      }
      while (!controller.signal.aborted) {
        const page = await captureSourcePage({ ...client, meaningLine }, source, cursor.current, controller.signal,
          count => { if (active()) setSaved(value => value + count); });
        if (!active()) return;
        cursor.current = page.next;
        failures.current = page.failed;
        if (page.failed.length) {
          setError(notSaved(page.results));
          setRetry(true); return;
        }
        if (page.done) {
          cursor.current = null;
          setMessage(text('capture.videoDone'));
          return;
        }
      }
      if (active()) { setMessage(text('state.stopped')); setRetry(true); }
    } catch (cause) {
      if (active()) {
        setError(failure(cause, text('capture.videoNotDone')));
        setRetry(true);
      }
    } finally {
      if (active()) { operation.current = null; setPending(false); onChanged?.(); }
    }
  }
  return <View>
    <Row>
      <Button label={retry ? text('capture.continueVideo') : text('capture.saveVideo')}
        variant="secondary" size="compact" busy={pending} disabled={!source.subtitleRevision}
        onPress={() => void run()} />
      {pending ? <Button label={text('action.stop')} accessibilityLabel={text('capture.stopVideo')} variant="quiet" size="compact"
        onPress={() => operation.current?.abort()} /> : null}
    </Row>
    {message ? <Text variant="caption" accessibilityLiveRegion="polite">{text('capture.progress', { line: message, saved })}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
  </View>;
}
