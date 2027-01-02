import { AppState } from 'react-native';
import { text } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { useEffect, useRef } from 'react';
import { VideoView, useVideoPlayer } from 'expo-video';
import type { MediaPlayerProps } from './MediaPlayer.types';
export function MediaPlayer({ uri, initialPositionMs, playbackRate = 1, audioTrack, onAudioTracks, onAudible, onProgress, onUserPlayback, onError, onController }: MediaPlayerProps) {
    const read = useTexts();
    const lastProgress = useRef({
        positionMs: initialPositionMs, durationMs: 0
    });
    const callbacks = useRef({
        onProgress, onError, onUserPlayback, onAudible
    });
    callbacks.current = {
        onProgress, onError, onUserPlayback, onAudible
    };
    // AVKit/ExoPlayer controls own learner input; a playing change that follow() did not request is the learner's.
    const followed = useRef<boolean | null>(null);
    const player = useVideoPlayer({
        uri
    }, p => { p.timeUpdateEventInterval = 0.25; p.currentTime = initialPositionMs / 1000; });
    const quietPause = () => {
        if (!player.playing) return;
        followed.current = false;
        player.pause();
    };
    useEffect(() => {
        // targets above both; the web renderer owns its smaller control inset separately.
        onController({
            subtitleBottomInset: 128,
            seekTo: positionMs => {
                player.currentTime = Math.max(0, Math.min(positionMs / 1000, player.duration > 0 ? player.duration : Infinity));
            },
            follow: async ({ playing, positionMs }) => {
                if (Math.abs(player.currentTime * 1000 - positionMs) > 250)
                    player.currentTime = Math.max(0, positionMs / 1000);
                if (player.playing !== playing) {
                    followed.current = playing;
                    if (playing) player.play(); else player.pause();
                }
                return true;
            },
            pauseAndRead: () => { quietPause(); lastProgress.current = {
                positionMs: Math.round(player.currentTime * 1000), durationMs: Math.round(player.duration * 1000)
            }; return lastProgress.current; }
        });
    }, [player]);
    useEffect(() => {
        const wasPlaying = player.playing;
        player.playbackRate = playbackRate;
        // Expo's iOS setter also assigns AVPlayer.rate, including on a paused
        // initial source. Changing speed must not start playback.
        if (!wasPlaying) player.pause();
    }, [player, playbackRate]);
    useEffect(() => {
        const apply = () => {
            const tracks = player.availableAudioTracks;
            onAudioTracks?.(tracks.length);
            if (audioTrack != null && audioTrack < tracks.length) player.audioTrack = tracks[audioTrack];
        };
        apply();
        const subscription = player.addListener('availableAudioTracksChange', apply);
        return () => subscription.remove();
    }, [player, audioTrack]);
    useEffect(() => {
        const listen = () => callbacks.current.onAudible?.(player.playing && !player.muted && player.volume > 0);
        const report = (checkpoint: boolean) => {
            listen();
            if (Number.isFinite(player.duration) && player.duration > 0) {
                lastProgress.current = {
                    positionMs: Math.round(player.currentTime * 1000), durationMs: Math.round(player.duration * 1000)
                };
                callbacks.current.onProgress(lastProgress.current.positionMs, lastProgress.current.durationMs, checkpoint);
            }
        };
        const appState = AppState.addEventListener('change', state => {
            if (state !== 'active') {
                quietPause();
                report(true);
            }
        });
        const time = player.addListener('timeUpdate', () => report(false));
        const playing = player.addListener('playingChange', ({ isPlaying }) => {
            if (followed.current === isPlaying) followed.current = null;
            else callbacks.current.onUserPlayback?.({ playing: isPlaying, positionMs: Math.round(player.currentTime * 1000) });
            listen();
            if (!isPlaying)
                report(true);
        });
        const muted = player.addListener('mutedChange', listen);
        const volume = player.addListener('volumeChange', listen);
        const status = player.addListener('statusChange', ({ status, error }) => {
            if (status === 'error')
                callbacks.current.onError(text('player.cannotPlay'), error?.message);
        });
        return () => {
            // Expo releases the shared player in its earlier hook cleanup. Never read it here.
            appState.remove();
            time.remove();
            playing.remove();
            muted.remove();
            volume.remove();
            status.remove();
            callbacks.current.onProgress(lastProgress.current.positionMs, lastProgress.current.durationMs, true);
        };
    }, [player]);
    return <VideoView
    player={player}
    nativeControls
    // iOS 27's AVVisualAnalysisView consumes the paused video's first tap.
    // Keep playback input with AVKit and language inspection with our captions.
    // Remove when the native Watch touch/skip flow passes with Live Text enabled.
    allowsVideoFrameAnalysis={false}
    contentFit="contain"
    style={{
        width: '100%', height: '100%'
    }}
    accessibilityLabel={read(text('player.video'))}/>;
}
