import type { ReactNode } from 'react';
import { AccessibilityInfo, Platform, View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Button } from './Button';
import { useInteractionState } from './primitives/InteractionState';
import { divider, surface } from './primitives/Surface';

/** Media controls share hover/focus disclosure; touch always retains a close target. */
export function MediaOverlay({ children, controls, onClose, closeLabel, variant, testID, backdrop = 'source', focusTarget }: {
    readonly children?: ReactNode;
    readonly onClose: () => void;
    readonly closeLabel: string;
    readonly testID?: string;
    readonly backdrop?: 'source' | 'surface';
    readonly focusTarget?: () => View | null;
} & ({ readonly variant: 'cards'; readonly controls?: never }
    | { readonly variant: 'synchronization'; readonly controls: ReactNode })) {
    const interaction = useInteractionState();
    const { hovered, focused, pressed } = interaction.state;
    const touchLayout = useWindowDimensions().width < 720 || Platform.OS !== 'web';
    const revealed = touchLayout || hovered || focused || pressed;
    const focus = Platform.OS === 'web' ? {
        // Disclosure follows any focus inside, not only keyboard focus.
        onFocus: () => interaction.handlers.onFocus(),
        onBlur: interaction.handlers.onBlur,
    } : {};
    const close = <View pointerEvents={revealed ? 'auto' : 'none'}
        aria-hidden={!revealed} style={[styles.close(revealed, variant, touchLayout),
            variant === 'synchronization' ? styles.syncHeader(revealed, touchLayout) : null]}>
        <Button label={closeLabel} icon="close" iconOnly
            variant={variant === 'synchronization' ? 'mediaClose' : 'media'} size="compact"
            disabled={!revealed} onPress={() => {
                onClose();
                const target = focusTarget?.();
                if (!target) return;
                if (Platform.OS === 'web') target.focus();
                else AccessibilityInfo.sendAccessibilityEvent(target, 'focus');
            }} />
    </View>;
    return <View {...focus} testID={testID} style={styles.panel(variant, revealed)}
        onPointerEnter={event => { if (event.nativeEvent.pointerType !== 'touch') interaction.handlers.onHoverIn(); }}
        onPointerLeave={() => { interaction.handlers.onHoverOut(); interaction.handlers.onPressOut(); }}
        onPointerDown={interaction.handlers.onPressIn} onPointerUp={interaction.handlers.onPressOut}
        onPointerCancel={interaction.handlers.onPressOut}>
        {Platform.OS === 'web' ? <View pointerEvents="none" style={styles.material(variant, revealed, backdrop)} /> : null}
        {close}
        <View style={styles.content(variant)}>
            {variant === 'synchronization' ? <View style={styles.controls}>{controls}</View> : null}
            {children}
        </View>
    </View>;
}

const styles = StyleSheet.create(theme => ({
    panel: (variant: 'cards' | 'synchronization', revealed: boolean) => ({
        flexDirection: 'row', alignItems: variant === 'cards' ? 'flex-end' : 'center', maxWidth: '100%',
        ...(variant === 'synchronization' || revealed
            ? surface(theme, 'overlay', { layer: 'container', outline: false, flat: true }) : { backgroundColor: 'transparent' }),
    }),
    material: (variant: 'cards' | 'synchronization', revealed: boolean, backdrop: 'source' | 'surface') => ({
        position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
        ...(variant === 'synchronization' || revealed
            ? surface(theme, 'overlay', { layer: 'backdrop', ...(backdrop === 'surface' && theme.shell.light ? { fill: 'opaque' } : {}) })
            : { backgroundColor: 'transparent' }),
    }),
    content: (variant: 'cards' | 'synchronization') => ({
        // Cards fill the band, so their measured width is the space available rather than their own size.
        flexGrow: variant === 'cards' ? 1 : 0, flexShrink: 1, minWidth: 0,
        paddingVertical: variant === 'synchronization' ? 5 : 0,
        paddingHorizontal: variant === 'synchronization' ? theme.spacing.small + theme.spacing.tiny / 2 : 0,
    }),
    controls: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center',
        gap: theme.spacing.small + theme.spacing.tiny / 2 },
    // The close button's hit box is taller than its surface; the clipped box keeps room for it without moving the surface.
    close: (revealed: boolean, variant: 'cards' | 'synchronization', touchLayout: boolean) => {
        const overhang = variant === 'cards' && !touchLayout ? (theme.controls.height.touch - theme.controls.height.compact) / 2 : 0;
        return {
            width: revealed ? touchLayout ? 44 : 40 : 0,
            opacity: revealed ? 1 : 0, overflow: 'hidden',
            paddingVertical: overhang, marginTop: -overhang,
            marginBottom: (variant === 'cards' ? 10 : 0) - overhang,
        };
    },
    syncHeader: (revealed: boolean, touchLayout: boolean) => ({
        width: revealed ? touchLayout ? 54 : 50 : 1,
        ...divider(theme, 'right', 'media'), ...(revealed ? {} : { borderRightColor: 'transparent' }),
        paddingLeft: revealed ? 5 : 0, alignSelf: 'stretch',
        alignItems: 'flex-start', justifyContent: 'center',
    }),
}));
