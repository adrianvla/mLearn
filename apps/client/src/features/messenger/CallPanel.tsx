import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { useRouter } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import type { Character, Conversation, ConversationGeneration } from '@mlearn/contracts';
import { follow, RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { text, type Phrase } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import type { SpeechHost } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';
import { speakText } from '../inspector';
import { divider, indicator, surface } from '@mlearn/ui/surface';

type Phase = 'listening' | 'transcribing' | 'waiting' | 'speaking';
const phaseLabel: Record<Phase, Phrase> = {
  listening: text('call.listening'), transcribing: text('call.understanding'), waiting: text('conversation.replying'), speaking: text('call.speaking'),
};

const isWriting = ({ status }: ConversationGeneration) => status === 'pending' || status === 'streaming';

/** A spoken conversation in place of the composer. Each heard utterance becomes a normal
 * message; each reply is spoken and its actually heard portion is recorded. */
export function CallPanel({ client, speech, conversation, participants, nextSpeaker, say, refresh, onEnd }: {
  readonly client: RuntimeClient;
  readonly speech: SpeechHost | undefined;
  readonly conversation: Conversation;
  readonly participants: readonly Character[];
  readonly nextSpeaker: () => Promise<string | null>;
  readonly say: (participantId: string, text: string) => Promise<ConversationGeneration>;
  readonly refresh: () => Promise<void>;
  readonly onEnd: () => void;
}) {
  // The call loop outlives renders; it always uses the latest callbacks.
  const latest = useRef({ nextSpeaker, say, refresh, participants });
  latest.current = { nextSpeaker, say, refresh, participants };
  const read = useTexts();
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
        const participantId = await latest.current.nextSpeaker();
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
        if (generation.status !== 'complete') throw generation.failure ? new RuntimeError(generation.failure) : new RuntimeError('bug', `Reply ${generation.status}`);
        const page = await client.conversationMessages(conversation.id);
        const reply = page.items.find(message => message.id === generation.assistantMessageId);
        if (!reply || signal.aborted) return;
        const person = latest.current.participants.find(character => character.id === reply.participantId);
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
      setError(failure(cause, denied ? text('call.needsMicrophone') : text('call.stopped')));
    });
    return () => { call.abort(); playback.current?.(); };
  }, [client, speech, conversation.id, attempt]);
  if (!speech) return <View style={styles.panel} testID="call-panel">
    <FailureNotice message={text('call.unavailable')}>
      <Button label={text('call.end')} variant="secondary" onPress={onEnd} /></FailureNotice>
  </View>;
  return <View style={styles.panel} testID="call-panel">
    <Row>
      <View style={styles.grow}>
        <Text accessibilityLiveRegion="polite">{error ? text('call.paused') : phaseLabel[phase]}</Text>
        {heard ? <Text muted variant="caption" selectable>{text('call.youSaid', { words: heard })}</Text> : null}
      </View>
      {phase === 'listening' && !error ? <View accessibilityLabel={read(text('call.level', { level: Math.round(level * 100) }))}
        style={styles.meter}><View style={[styles.level, { width: `${Math.round(level * 100)}%` }]} /></View> : null}
      {phase === 'speaking' && !error ? <Button label={text('call.interrupt')} variant="secondary" size="compact"
        onPress={() => playback.current?.()} /> : null}
      <Button label={text('call.end')} icon="phone" variant="secondary" size="compact" onPress={onEnd} />
    </Row>
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      {error.why?.kind === 'needs_setup' && error.why.what === 'voice'
        ? <Button label={text('call.setUpVoice')} variant="secondary" size="compact" onPress={() => router.push('/settings?section=voice')} />
        : <Button label={text('action.retry')} accessibilityLabel={text('call.retry')} variant="secondary" size="compact"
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
