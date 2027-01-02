// Specialist desktop media/input boundary. HTMLVideoElement owns playback;
// Rust owns saved position. Range inputs adapt desktop media controls, while
// ordinary actions use shared primitives. Native VideoView retains native input.
import { useRef, useEffect, useState, useCallback } from 'react';
import { text, type Phrase } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Button } from '@mlearn/ui/button';
import { Surface } from '@mlearn/ui/ground';
import { Text } from '@mlearn/ui/text';
import { useInteractionState, type InteractionState } from '@mlearn/ui/interaction-state';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { dialogSidebarBreakpoint } from '@mlearn/ui/dialog';
import type { MediaPlayerProps, PlaybackState } from './MediaPlayer.types';
import { interactionFeedback } from '@mlearn/ui/style-part';
function timeLabel(seconds: number) {
    const whole = Math.max(0, Math.floor(seconds));
    return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}
/** Keep the native range's keyboard and pointer semantics, with media-owned visuals. */
const thumbWidth = (compact: boolean) => compact ? 10 : 4;
function MediaRange({ label, value, maximum, onChange, valueText, compact = false, touch = false }: {
    readonly label: Phrase;
    readonly value: number;
    readonly maximum: number;
    readonly onChange: (value: number) => void;
    readonly valueText?: Phrase;
    readonly compact?: boolean;
    /** A narrow or touch layout: the slim track keeps a 44 px target around it. */
    readonly touch?: boolean;
}) {
    const read = useTexts();
    const interaction = useInteractionState(!maximum);
    const { state, handlers } = interaction;
    const active = state.hovered || state.pressed;
    const ratio = maximum ? Math.min(1, Math.max(0, value / maximum)) : 0;
    return <View style={[styles.range(compact, touch), styles.feedback(state)]}>
        <View style={styles.track(compact, active)}><View style={[styles.filledTrack(compact, active), { width: `${ratio * 100}%` }]} /></View>
        {/* The thumb travels inside its track: offset by its own width so 0 and 100% stay within the ends. */}
        <View pointerEvents="none" style={styles.thumbLane(compact)}>
            <View style={[styles.thumb(compact, active, state.pressed), { left: `${ratio * 100}%`, marginLeft: -ratio * thumbWidth(compact) }]} />
        </View>
        <input type="range" aria-label={read(label)} min={0} max={maximum} step="any"
            value={value} disabled={!maximum} aria-valuetext={read(valueText)}
            onFocus={handlers.onFocus} onBlur={handlers.onBlur}
            onPointerEnter={event => { if (event.pointerType !== 'touch') handlers.onHoverIn(); }} onPointerLeave={handlers.onHoverOut}
            onPointerDown={handlers.onPressIn} onPointerUp={handlers.onPressOut} onPointerCancel={handlers.onPressOut}
            onChange={event => onChange(Number(event.currentTarget.value))}
            style={{ position: 'absolute', inset: 0, width: '100%', height: '100%',
                margin: 0, opacity: 0, cursor: 'pointer' }} />
    </View>;
}
type AudioTrackList = { readonly length: number; readonly [index: number]: { enabled: boolean } };
/** The audio tracks this engine can switch; engines without the API report none. */
const audioTracks = (video: HTMLVideoElement) => (video as HTMLVideoElement & { audioTracks?: AudioTrackList }).audioTracks;
function applyAudioTrack(video: HTMLVideoElement, ordinal: number | null | undefined) {
    const list = audioTracks(video);
    if (ordinal == null || !list || ordinal >= list.length) return;
    for (let index = 0; index < list.length; index++) list[index].enabled = index === ordinal;
}

export function MediaPlayer({ uri, initialPositionMs, playbackRate = 1, centred = false, controls, leading, audioTrack, onAudioTracks, onAudible, onProgress, onUserPlayback, onError, onController }: MediaPlayerProps) {
    const read = useTexts();
    const ref = useRef<HTMLVideoElement>(null);
    const pendingPositionMs = useRef(initialPositionMs);
    const [controlHeight, setControlHeight] = useState(64);
    // Touch: the bar floats as a capsule, clear of the screen edges. Loudness belongs to the device's own keys.
    const formFactor = useFormFactor();
    const capsule = formFactor !== 'desktop';
    const dock = capsule ? capsuleEdge : 0;
    // A narrow window or a touch screen: the position slider gets its own row beside the time, at a touch
    // target's height, and loudness stays with Mute and the device's keys, so the buttons keep one row.
    const { width } = useWindowDimensions();
    const stacked = capsule || width < dialogSidebarBreakpoint;
    const [fullscreen, setFullscreen] = useState(false);
    // Only where the platform's own player offers it.
    const [pictureInPicture, setPictureInPicture] = useState<'unavailable' | 'off' | 'on'>('unavailable');
    useEffect(() => {
        const video = ref.current;
        if (!video?.ownerDocument.pictureInPictureEnabled) return;
        const change = () => setPictureInPicture(video.ownerDocument.pictureInPictureElement === video ? 'on' : 'off');
        change();
        video.addEventListener('enterpictureinpicture', change);
        video.addEventListener('leavepictureinpicture', change);
        return () => {
            video.removeEventListener('enterpictureinpicture', change);
            video.removeEventListener('leavepictureinpicture', change);
        };
    }, []);
    const togglePictureInPicture = () => {
        const video = ref.current;
        if (!video) return;
        const request = pictureInPicture === 'on' ? video.ownerDocument.exitPictureInPicture() : video.requestPictureInPicture();
        void request.catch((error: unknown) => callbacks.current.onError(text('player.pictureNotStarted'), String(error)));
    };
    const [playback, setPlayback] = useState({
        position: initialPositionMs / 1000, duration: 0, playing: false, muted: false, volume: 1,
    });
    const seekTo = useCallback((positionMs: number) => {
        pendingPositionMs.current = Math.max(0, positionMs);
        const video = ref.current;
        if (video && video.readyState >= 1) {
            video.currentTime = Math.min(pendingPositionMs.current / 1000, video.duration);
            // Show the requested position now so repeated keyboard steps accumulate before `seeked`.
            setPlayback(previous => ({ ...previous, position: video.currentTime }));
        }
    }, []);
    const follow = useCallback(async ({ playing, positionMs }: PlaybackState) => {
        const video = ref.current;
        if (!video) return true;
        if (Math.abs(video.currentTime * 1000 - positionMs) > 250) seekTo(positionMs);
        if (!playing) { video.pause(); return true; }
        if (!video.paused) return true;
        return video.play().then(() => true, () => false);
    }, [seekTo]);
    useEffect(() => { onController({
        subtitleBottomInset: controlHeight + dock, seekTo, follow, pauseAndRead: () => { const v = ref.current; v?.pause(); return {
            positionMs: Math.round((v?.currentTime ?? 0) * 1000), durationMs: Math.round((v?.duration ?? 0) * 1000)
        }; }
    }); }, [controlHeight, dock, seekTo, follow]);
    const callbacks = useRef({
        onProgress, onError, onUserPlayback, onAudible
    });
    callbacks.current = {
        onProgress, onError, onUserPlayback, onAudible
    };
    const report = useCallback((playing: boolean) => {
        const video = ref.current;
        if (video) callbacks.current.onUserPlayback?.({ playing, positionMs: Math.round(video.currentTime * 1000) });
    }, []);
    const userSeek = useCallback((positionMs: number) => {
        seekTo(positionMs);
        const video = ref.current;
        if (video) report(!video.paused);
    }, [seekTo, report]);
    const togglePlayback = useCallback(() => {
        const video = ref.current;
        if (!video)
            return;
        if (video.paused)
            void video.play().then(() => report(true), error => callbacks.current.onError(text('player.notStarted'), String(error)));
        else {
            video.pause();
            report(false);
        }
    }, [report]);
    const toggleFullscreen = useCallback(() => {
        const doc = ref.current?.ownerDocument;
        if (!doc)
            return;
        // Include source controls, subtitles and portaled Inspector UI, not video alone.
        if (!doc.fullscreenEnabled || !doc.documentElement.requestFullscreen || !doc.exitFullscreen) {
            callbacks.current.onError(text('player.noFullscreen'));
            return;
        }
        const request = doc.fullscreenElement ? doc.exitFullscreen() : doc.documentElement.requestFullscreen();
        void request.catch(error => callbacks.current.onError(text('player.fullscreenNotStarted'), String(error)));
    }, []);
    useEffect(() => {
        const video = ref.current;
        if (!video)
            return;
        const doc = video.ownerDocument;
        let composing = false;
        const compositionStart = () => { composing = true; };
        const compositionEnd = () => { composing = false; };
        const fullscreenChange = () => setFullscreen(doc.fullscreenElement === doc.documentElement);
        const keydown = (event: KeyboardEvent) => {
            if (event.defaultPrevented || event.isComposing || composing || event.keyCode === 229 ||
                event.altKey || event.ctrlKey || event.metaKey || event.repeat ||
                !video.isConnected || !video.getClientRects().length)
                return;
            const target = event.target;
            if (target instanceof Element && (
                target.closest('input, textarea, select, button, [role="button"], [role="textbox"], [role="combobox"], [role="listbox"], dialog, [role="dialog"], [role="alertdialog"]') ||
                target instanceof HTMLElement && target.isContentEditable))
                return;
            if (Array.from(doc.querySelectorAll('dialog[open], [role="dialog"], [role="alertdialog"], [aria-modal="true"]'))
                .some(dialog => dialog.getClientRects().length > 0))
                return;
            if (event.shiftKey && event.key !== 'ArrowLeft' && event.key !== 'ArrowRight')
                return;
            switch (event.key) {
                case ' ':
                    togglePlayback();
                    break;
                case 'ArrowLeft':
                case 'ArrowRight':
                    userSeek(video.currentTime * 1000 + (event.key === 'ArrowLeft' ? -1 : 1) * (event.shiftKey ? 10000 : 5000));
                    break;
                case 'm':
                case 'M':
                    video.muted = !video.muted;
                    break;
                case 'f':
                case 'F':
                    toggleFullscreen();
                    break;
                default:
                    return;
            }
            event.preventDefault();
        };
        fullscreenChange();
        doc.addEventListener('keydown', keydown);
        doc.addEventListener('compositionstart', compositionStart);
        doc.addEventListener('compositionend', compositionEnd);
        doc.addEventListener('fullscreenchange', fullscreenChange);
        return () => {
            doc.removeEventListener('keydown', keydown);
            doc.removeEventListener('compositionstart', compositionStart);
            doc.removeEventListener('compositionend', compositionEnd);
            doc.removeEventListener('fullscreenchange', fullscreenChange);
        };
    }, [userSeek, togglePlayback, toggleFullscreen]);
    useEffect(() => {
        if (ref.current)
            ref.current.playbackRate = playbackRate;
    }, [playbackRate, uri]);
    useEffect(() => {
        if (ref.current) applyAudioTrack(ref.current, audioTrack);
    }, [audioTrack, uri]);
    useEffect(() => () => {
        const video = ref.current;
        if (video) {
            video.pause();
            callbacks.current.onProgress(video.currentTime * 1000, video.duration * 1000, true);
        }
    }, []);
    const progress = (checkpoint: boolean) => {
        const v = ref.current;
        if (v && Number.isFinite(v.duration)) {
            setPlayback({
                position: v.currentTime, duration: v.duration, playing: !v.paused,
                muted: v.muted, volume: v.volume,
            });
            callbacks.current.onAudible?.(!v.paused && !v.muted && v.volume > 0);
            callbacks.current.onProgress(Math.round(v.currentTime * 1000), Math.round(v.duration * 1000), checkpoint);
        }
    };
    const time = <Text variant="mediaTitle">{text('player.time', { at: timeLabel(playback.position), length: timeLabel(playback.duration) })}</Text>;
    return <Surface role="stage" style={styles.player}><View style={styles.picture}><video
    ref={ref}
    src={uri}
    playsInline
    preload="metadata"
    aria-label={read(text('player.video'))}
    style={{
        width: '100%', height: '100%', objectFit: 'contain', objectPosition: centred ? 'center' : 'top', background: 'transparent'
    }}
    onLoadedMetadata={() => {
            if (ref.current) {
                seekTo(pendingPositionMs.current);
                ref.current.playbackRate = playbackRate;
                applyAudioTrack(ref.current, audioTrack);
                onAudioTracks?.(audioTracks(ref.current)?.length ?? 0);
                progress(false);
            }
        }}
    onTimeUpdate={() => progress(false)}
    onPlay={() => progress(false)}
    onVolumeChange={() => progress(false)}
    onSeeked={() => progress(true)}
    onPause={() => progress(true)}
    onEnded={() => progress(true)}
    onError={() => callbacks.current.onError(text('player.cannotPlay'), `media-error-${ref.current?.error?.code ?? 'unknown'}`)}/></View>
    <Surface role={capsule ? 'overlay' : 'popover'} look={capsule ? { layer: 'container', capsule: true } : { fill: 'opaque', outline: false, flat: true }}
        testID="media-controls" style={[styles.controls(capsule), capsule && styles.capsule]} onLayout={event => setControlHeight(event.nativeEvent.layout.height)}>
        {capsule ? <Surface role="overlay" look={{ layer: 'backdrop', capsule: true }} pointerEvents="none" style={styles.capsuleMaterial} /> : null}
        <View style={stacked ? styles.scrub : null}>
            <View style={stacked ? styles.spacer : null}><MediaRange label={text('player.position')} value={playback.position} maximum={playback.duration}
                valueText={text('player.positionOf', { at: timeLabel(playback.position), length: timeLabel(playback.duration) })} touch={stacked}
                onChange={value => userSeek(value * 1000)} /></View>
            {stacked ? time : null}
        </View>
        <View style={styles.controlRow(stacked)}>
            {leading}
            <Button label={playback.playing ? text('player.pause') : text('player.play')} icon={playback.playing ? 'pause' : 'play'}
                iconOnly variant={capsule ? 'capsule' : 'quiet'} size="compact" disabled={!playback.duration} onPress={togglePlayback} />
            {capsule ? null : <>
                <Button label={playback.muted ? text('player.unmute') : text('player.mute')} icon={playback.muted ? 'volumeOff' : 'volume'}
                    iconOnly variant="quiet" size="compact"
                    onPress={() => { if (ref.current) ref.current.muted = !ref.current.muted; }} />
                {stacked ? null : <>
                    <MediaRange label={text('player.volume')} compact value={playback.volume} maximum={1}
                        onChange={value => { if (ref.current) ref.current.volume = value; }} />
                    {time}
                </>}
            </>}
            <View style={styles.spacer} />
            {controls}
            {pictureInPicture === 'unavailable' || width < roomForEveryControl ? null : <Button label={text('player.picture')} icon="pictureInPicture"
                iconOnly variant="quiet" size="compact" disabled={!playback.duration}
                accessibilityState={{ selected: pictureInPicture === 'on' }} onPress={togglePictureInPicture} />}
            {/* A phone is the whole screen already; turning it is how the picture grows. */}
            {formFactor === 'phone' ? null : <Button label={fullscreen ? text('player.leaveFullscreen') : text('player.fullscreen')} icon={fullscreen ? 'shrink' : 'expand'}
                iconOnly variant="quiet" size="compact" onPress={toggleFullscreen} />}
        </View>
    </Surface></Surface>;
}
const capsuleEdge = 12;
/** Below this width the row would break into two with every control in it. */
const roomForEveryControl = 380;
const styles = StyleSheet.create(theme => ({
    // Letterboxing shows the stage behind the video element.
    player: { flex: 1, minHeight: 0 },
    picture: { flex: 1, minHeight: 0 },
    capsule: { position: 'absolute', left: capsuleEdge, right: capsuleEdge, bottom: capsuleEdge, maxWidth: 560, marginHorizontal: 'auto',
        paddingTop: 8, paddingBottom: 5, paddingHorizontal: 5, gap: 2 },
    capsuleMaterial: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0 },
    scrub: { flexDirection: 'row', alignItems: 'center', gap: 8, paddingLeft: 14, paddingRight: 16 },
    controls: (capsule: boolean) => ({
        // Room below the buttons for the focus ring, which sits outside a pointer button's extended hit box.
        gap: 0, paddingBottom: 10, ...(capsule ? {} : { borderRadius: 0 }),
    }),
    controlRow: (stacked: boolean) => ({ flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center',
        gap: stacked ? 0 : 4, paddingHorizontal: stacked ? 0 : 8 }),
    spacer: { flex: 1 },
    range: (compact: boolean, touch: boolean) => ({ height: compact ? 32 : touch ? 44 : 12, width: compact ? 96 : undefined,
        // The position spans the window: its focus ring needs the edge free.
        justifyContent: 'center', marginLeft: compact ? 0 : 4, marginRight: compact ? 8 : 4 }),
    feedback: (state: InteractionState) => ({ borderRadius: theme.radius, ...interactionFeedback(theme, state).style }),
    // The volume fader (Watch golden): a recessed outlined well with a quiet inset level and a
    // slim thumb standing just proud of the well.
    track: (compact: boolean, active: boolean) => ({ height: compact ? 24 : 4, borderWidth: 1, borderColor: active ? theme.media.muted : theme.media.border,
        borderRadius: compact ? theme.radius : 0, overflow: 'hidden', padding: compact ? 2 : 0,
        backgroundColor: compact ? theme.media.footer : theme.media.badge }),
    filledTrack: (compact: boolean, active: boolean) => ({ height: '100%', borderRadius: compact ? theme.radius - 2 : 0,
        backgroundColor: compact ? active ? theme.media.metadata : theme.media.badge : active ? theme.media.text : theme.media.muted }),
    thumbLane: (compact: boolean) => ({ position: 'absolute', top: 0, bottom: 0, justifyContent: 'center', left: compact ? 2 : 0, right: compact ? 2 : 0 }),
    thumb: (compact: boolean, active: boolean, pressed: boolean) => ({ position: 'absolute', width: thumbWidth(compact), height: compact ? 28 : 6,
        borderWidth: 1, borderColor: active ? theme.media.text : theme.media.muted,
        backgroundColor: pressed ? theme.media.text : active ? theme.media.muted : compact ? theme.media.border : theme.media.badge,
        borderRadius: compact ? 3 : 1 }),
}));
