import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { useRouter } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import type { Contact, Conversation, ConversationGeneration } from '@mlearn/contracts';
import { follow, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import type { SpeechHost } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';
import { speakText } from '../inspector';
import { divider, indicator, surface } from '@mlearn/ui/surface';

type Phase = 'listening' | 'transcribing' | 'waiting' | 'speaking';
const phaseLabel: Record<Phase, string> = {
  listening: 'Listening…', transcribing: 'Understanding…', waiting: 'Replying…', speaking: 'Speaking',
};

const isWriting = ({ status }: ConversationGeneration) => status === 'pending' || status === 'streaming';

/** A spoken conversation in place of the composer. Each heard utterance becomes a normal
 * message; each reply is spoken and its actually heard portion is recorded. */
export function CallPanel({ client, speech, conversation, participants, speaker, say, refresh, onEnd }: {
  readonly client: RuntimeClient;
  readonly speech: SpeechHost | undefined;
  readonly conversation: Conversation;
  readonly participants: readonly Contact[];
  readonly speaker: () => Promise<string | null>;
  readonly say: (participantId: string, text: string) => Promise<ConversationGeneration>;
  readonly refresh: () => Promise<void>;
  readonly onEnd: () => void;
}) {
  // The call loop outlives renders; it always uses the latest callbacks.
  const latest = useRef({ speaker, say, refresh, participants });
  latest.current = { speaker, say, refresh, participants };
  const router = useRouter();
  const [phase, setPhase] = useState<Phase>('listening');
  const [level, setLevel] = useState(0);
  const [error, setError] = useState<Failure | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [heard, setHeard] = useState('');
  const playback = useRef<(() => void) | null>(null);
  useEffect(() => {
    if (!speech) return;
    const call = new AbortController();
    const { signal } = call;
    (async () => {
      while (!signal.aborted) {
        setPhase('listening'); setLevel(0);
        const utterance = await speech.listen({ signal, onLevel: setLevel });
        if (!utterance || signal.aborted) return;
        setPhase('transcribing');
        const transcript = await client.transcribe(utterance.audio, utterance.mime);
        if (signal.aborted) return;
        if (!transcript.text) continue;
        setHeard(transcript.text);
        const participantId = await latest.current.speaker();
        if (!participantId) throw new Error('Nobody in this conversation is present to answer.');
        setPhase('waiting');
        let generation = await latest.current.say(participantId, transcript.text);
        let problem: unknown;
        await follow(client, 'answers', () => client.conversationGeneration(generation.id), {
          signal,
          told: current => { generation = current; return isWriting(current) ? undefined : 'done'; },
          failed: cause => { problem = cause; },
        });
        if (signal.aborted) return;
        if (isWriting(generation)) throw problem;
        if (generation.status !== 'complete') throw new Error(generation.error ?? `Reply ${generation.status}`);
        const page = await client.conversationMessages(conversation.id);
        const reply = page.items.find(message => message.id === generation.assistantMessageId);
        if (!reply || signal.aborted) return;
        const person = latest.current.participants.find(contact => contact.id === reply.participantId);
        const speaking = new AbortController();
        const stop = () => speaking.abort();
        signal.addEventListener('abort', stop, { once: true });
        const said = await speakText({ client, speech, text: reply.text, voice: person?.voice || null, signal: speaking.signal,
          onPlaying: () => {
            setPhase('speaking');
            playback.current = stop;
            void speech.watchForSpeech(speaking.signal, stop).catch(() => {});
          } });
        stop(); playback.current = null;
        if (said.heard !== null) {
          await client.recordSpeechDelivery(reply, { deliveredChars: said.heard, interrupted: !said.completed });
          await latest.current.refresh();
        }
        if (said.cause) throw said.cause;
      }
    })().catch(cause => {
      if (signal.aborted) return;
      const denied = cause instanceof DOMException && (cause.name === 'NotAllowedError' || cause.name === 'SecurityError');
      setError(failure(cause, denied ? 'Allow microphone access to talk.' : 'The call stopped.'));
    });
    return () => { call.abort(); playback.current?.(); };
  }, [client, speech, conversation.id, attempt]);
  if (!speech) return <View style={styles.panel} testID="call-panel">
    <FailureNotice message="Voice calls aren’t available on this device.">
      <Button label="End call" variant="secondary" onPress={onEnd} /></FailureNotice>
  </View>;
  return <View style={styles.panel} testID="call-panel">
    <Row>
      <View style={styles.grow}>
        <Text accessibilityLiveRegion="polite">{error ? 'Call paused' : phaseLabel[phase]}</Text>
        {heard ? <Text muted variant="caption" selectable>You said: {heard}</Text> : null}
      </View>
      {phase === 'listening' && !error ? <View accessibilityLabel={`Microphone level ${Math.round(level * 100)} percent`}
        style={styles.meter}><View style={[styles.level, { width: `${Math.round(level * 100)}%` }]} /></View> : null}
      {phase === 'speaking' && !error ? <Button label="Interrupt" variant="secondary" size="compact"
        onPress={() => playback.current?.()} /> : null}
      <Button label="End call" icon="phone" variant="secondary" size="compact" onPress={onEnd} />
    </Row>
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      {error.detail?.includes('speech_unavailable')
        ? <Button label="Set up voice" variant="secondary" size="compact" onPress={() => router.push('/settings?section=voice')} />
        : <Button label="Retry" accessibilityLabel="Retry call" variant="secondary" size="compact"
          onPress={() => { setError(null); setAttempt(value => value + 1); }} />}
    </FailureNotice> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  panel: { gap: theme.spacing.small, padding: theme.spacing.comfortable, ...divider(theme, 'top') },
  grow: { flex: 1, minWidth: 0 },
  meter: { width: 96, height: 6, overflow: 'hidden', ...surface(theme, 'control', { capsule: true, outline: false }) },
  level: { height: 6, ...indicator(theme) },
}));
