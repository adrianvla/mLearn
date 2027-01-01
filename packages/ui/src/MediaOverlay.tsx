import type { ReactNode } from 'react';
import { AccessibilityInfo, Platform, View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Said } from '@mlearn/texts';
import { Button } from './Button';
import { useInteractionState } from './primitives/InteractionState';
import { OnSurface } from './primitives/Ground';
import { divider, surface } from './primitives/Surface';

/** Media controls share hover/focus disclosure; touch always retains a close target. */
export function MediaOverlay({ children, controls, onClose, closeLabel, variant, testID, backdrop = 'source', focusTarget }: {
    readonly children?: ReactNode;
    readonly onClose: () => void;
    readonly closeLabel: Said;
    readonly testID?: string;
    readonly backdrop?: 'source' | 'surface';
    readonly focusTarget?: () => View | null;
} & ({ readonly variant: 'words'; readonly controls?: never }
    | { readonly variant: 'synchronization'; readonly controls: ReactNode })) {
    const interaction = useInteractionState();
    const { hovered, focused, pressed } = interaction.state;
    const touchLayout = useWindowDimensions().width < 720 || Platform.OS !== 'web';
    const active = hovered || focused || pressed;
    const revealed = touchLayout || active;
    const words = variant === 'words';
    // Words rest on the source itself; their band appears behind them and lets the pointer through until then.
    const band = !words || active;
    const focus = Platform.OS === 'web' ? {
        // Disclosure follows any focus inside, not only keyboard focus.
        onFocus: () => interaction.handlers.onFocus(),
        onBlur: interaction.handlers.onBlur,
    } : {};
    const close = <View pointerEvents={revealed ? 'auto' : 'none'}
        aria-hidden={!revealed} style={[styles.close(revealed, touchLayout),
            words ? styles.wordsClose(touchLayout) : styles.syncHeader(revealed, touchLayout)]}>
        <Button label={closeLabel} icon="close" iconOnly variant="mediaClose" size="compact"
            disabled={!revealed} onPress={() => {
                onClose();
                const target = focusTarget?.();
                if (!target) return;
                if (Platform.OS === 'web') target.focus();
                else AccessibilityInfo.sendAccessibilityEvent(target, 'focus');
            }} />
    </View>;
    return <View {...focus} testID={testID} pointerEvents={band ? 'auto' : 'box-none'} style={styles.panel(words, band)}
        onPointerEnter={event => { if (event.nativeEvent.pointerType !== 'touch') interaction.handlers.onHoverIn(); }}
        onPointerLeave={() => { interaction.handlers.onHoverOut(); interaction.handlers.onPressOut(); }}
        onPointerDown={interaction.handlers.onPressIn} onPointerUp={interaction.handlers.onPressOut}
        onPointerCancel={interaction.handlers.onPressOut}>
        {Platform.OS === 'web' ? <View pointerEvents="none" style={styles.backdrop(band, backdrop, !words && revealed)} /> : null}
        <OnSurface role="overlay">{close}
        <View pointerEvents={band ? 'auto' : 'box-none'} style={styles.content(words)}>
            {!words ? <View style={styles.controls}>{controls}</View> : null}
            {children}
        </View></OnSurface>
    </View>;
}

const styles = StyleSheet.create(theme => ({
    panel: (words: boolean, band: boolean) => ({
        flexDirection: 'row', alignItems: words ? 'flex-end' : 'center', maxWidth: '100%',
        ...(band ? surface(theme, 'overlay', { layer: 'container', outline: false, flat: true }) : { backgroundColor: 'transparent' }),
    }),
    // In use, the synchronization capsule is as dense as a word preview under the pointer: its value reads on any frame.
    backdrop: (band: boolean, backdrop: 'source' | 'surface', dense: boolean) => ({
        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
        ...(band ? surface(theme, 'overlay', { layer: 'backdrop', ...(backdrop === 'surface' && theme.shell.light ? { fill: 'opaque' } : dense ? { state: 'hover' } : {}) })
            : { backgroundColor: 'transparent' }),
    }),
    content: (words: boolean) => ({
        flexGrow: words ? 1 : 0, flexShrink: 1, minWidth: 0,
        paddingVertical: words ? 0 : 5,
        paddingHorizontal: words ? 0 : theme.spacing.small + theme.spacing.tiny / 2,
    }),
    controls: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center',
        gap: theme.spacing.small + theme.spacing.tiny / 2 },
    close: (revealed: boolean, touchLayout: boolean) => ({
        width: revealed ? touchLayout ? 44 : 40 : 0, opacity: revealed ? 1 : 0, overflow: 'hidden',
    }),
    // The room for the close button is always there, so the words stand still when it appears.
    wordsClose: (touchLayout: boolean) => ({ width: touchLayout ? 44 : 40, flexShrink: 0, marginLeft: 5, marginBottom: 5 }),
    syncHeader: (revealed: boolean, touchLayout: boolean) => ({
        width: revealed ? touchLayout ? 54 : 50 : 1,
        ...divider(theme, 'right', 'media'), ...(revealed ? {} : { borderRightColor: 'transparent' }),
        paddingLeft: revealed ? 5 : 0, alignSelf: 'stretch',
        alignItems: 'flex-start', justifyContent: 'center',
    }),
}));
