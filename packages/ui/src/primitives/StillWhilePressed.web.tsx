import { useEffect, useReducer, useRef, type PropsWithChildren } from 'react';
import { View, type PointerEvent } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';

/** A tap can wait this long for its click, because a second tap would make it a double tap. */
const CLICK_MS = 350;
const LAST = ['click', 'pointercancel', 'contextmenu'];

/** Keeps showing what a pointer is down on until its click has arrived. Text that changes by itself, such as a subtitle,
 * would otherwise take the pressed word away, and the browser makes no click where press and release differ. */
export function StillWhilePressed({ children }: PropsWithChildren) {
    const isPressed = useRef(false);
    const shown = useRef(children);
    const release = useRef<(() => void) | null>(null);
    const [, draw] = useReducer((turn: number) => turn + 1, 0);
    useEffect(() => () => release.current?.(), []);
    if (!isPressed.current) shown.current = children;
    function press(event: PointerEvent) {
        const target: unknown = event.target;
        if (event.nativeEvent.button !== 0 || !(target instanceof Element)) return;
        release.current?.();
        isPressed.current = true;
        const pressed = target.closest('button') ?? target;
        let noClick: ReturnType<typeof setTimeout> | undefined;
        const lift = (up: Event) => {
            if (up.target instanceof Node && pressed.contains(up.target)) noClick = setTimeout(end, CLICK_MS);
            else end();
        };
        function end() {
            clearTimeout(noClick);
            document.removeEventListener('pointerup', lift);
            for (const last of LAST) document.removeEventListener(last, end);
            window.removeEventListener('blur', end);
            release.current = null;
            // The click measures where its word stands before anything else is drawn.
            setTimeout(() => { if (!release.current) { isPressed.current = false; draw(); } }, 0);
        }
        document.addEventListener('pointerup', lift);
        for (const last of LAST) document.addEventListener(last, end);
        window.addEventListener('blur', end);
        release.current = end;
    }
    return <View style={styles.around} onPointerDown={press}>{shown.current}</View>;
}

const styles = StyleSheet.create({ around: { display: 'contents' } });
