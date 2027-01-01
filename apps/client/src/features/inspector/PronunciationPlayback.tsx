import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { text as say } from '@mlearn/texts';
import type { SpeechHost } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';
import type { Said } from '@mlearn/texts';
import { speakText } from './speakText';

type State =
    | { readonly kind: 'idle' }
    | { readonly kind: 'preparing' }
    | { readonly kind: 'playing' }
    | { readonly kind: 'no_voice' }
    | { readonly kind: 'no_playback' }
    | { readonly kind: 'failed'; readonly failure: Failure };

const pronunciation = { play: say('pronunciation.play'), stop: say('pronunciation.stop'), preparing: say('pronunciation.preparing') };

export function PronunciationPlayback({ client, speech, text, disabled = false, labels = pronunciation, tone = 'media', recessive = false, onOpenVoiceSettings }: {
    readonly client: RuntimeClient;
    /** The surface it sits on: the Inspector's media panel, or a content page such as Review or a message. */
    readonly tone?: 'content' | 'media';
    readonly labels?: { readonly play: Said; readonly stop: Said; readonly preparing: Said };
    readonly speech: SpeechHost | undefined;
    readonly text: string;
    readonly disabled?: boolean;
    /** Muted until the pointer reaches it, where other actions lead. */
    readonly recessive?: boolean;
    readonly onOpenVoiceSettings: () => void;
}) {
    const [state, setState] = useState<State>({ kind: 'idle' });
    const speaking = useRef<AbortController | null>(null);
    useEffect(() => () => speaking.current?.abort(), []);
    async function play() {
        if (!speech) { setState({ kind: 'no_playback' }); return; }
        const { signal } = speaking.current = new AbortController();
        setState({ kind: 'preparing' });
        const { heard, cause } = await speakText({ client, speech, text, voice: null, signal,
            onPlaying: () => setState({ kind: 'playing' }) });
        if (signal.aborted) return;
        if (cause) setState(cause instanceof RuntimeError && cause.code === 'speech_unavailable'
            ? { kind: 'no_voice' }
            : { kind: 'failed', failure: failure(cause, say('pronunciation.notPlayed')) });
        // A rejected or broken element never reached the speaker; do not imply it did.
        else setState(heard ? { kind: 'idle' }
            : { kind: 'failed', failure: { message: say('pronunciation.notPlayed'), detail: null } });
    }
    function stop() {
        speaking.current?.abort();
        setState({ kind: 'idle' });
    }
    const playing = state.kind === 'playing';
    const action = tone === 'media' ? 'media' : 'secondary';
    return <>
        <Button label={playing ? labels.stop : labels.play} icon={playing ? 'volumeOff' : 'volume'}
            iconOnly size="compact" variant={tone === 'media' ? 'mediaSelect' : 'quiet'} busy={state.kind === 'preparing'} recessive={recessive}
            disabled={disabled || state.kind === 'preparing'}
            onPress={() => playing ? stop() : void play()} />
        {state.kind === 'preparing' ? <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">{labels.preparing}</Text> : null}
        {state.kind === 'no_voice' ? <View style={styles.notice} testID="pronunciation-no-voice">
            <Text tone={tone} variant="caption">{say('pronunciation.needsVoice')}</Text>
            <Button label={say('settings.voice')} size="compact" variant={action} onPress={onOpenVoiceSettings} />
        </View> : null}
        {state.kind === 'no_playback' ? <Text tone={tone} variant="caption" testID="pronunciation-no-playback">{say('pronunciation.noPlayback')}</Text> : null}
        {state.kind === 'failed' ? <FailureNotice tone={tone} message={state.failure.message} detail={state.failure.detail}>
            <Button label={say('pronunciation.retry')} size="compact" variant={action} onPress={() => void play()} />
        </FailureNotice> : null}
    </>;
}

const styles = StyleSheet.create(theme => ({
    notice: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small },
}));
