import { useReducer, useRef, type PropsWithChildren } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';

/** Keeps showing what a finger is down on until its press has arrived. Text that changes by itself, such as a subtitle,
 * would otherwise take the pressed word away. */
export function StillWhilePressed({ children }: PropsWithChildren) {
    const isPressed = useRef(false);
    const shown = useRef(children);
    const [, draw] = useReducer((turn: number) => turn + 1, 0);
    if (!isPressed.current) shown.current = children;
    const release = () => setTimeout(() => { isPressed.current = false; draw(); }, 0);
    return <View pointerEvents="box-none" style={styles.whole} onTouchStart={() => { isPressed.current = true; }}
        onTouchEnd={release} onTouchCancel={release}>{shown.current}</View>;
}

const styles = StyleSheet.create({ whole: { position: 'absolute', top: 0, right: 0, bottom: 0, left: 0 } });
