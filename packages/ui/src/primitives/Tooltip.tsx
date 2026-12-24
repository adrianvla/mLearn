import { createContext, useContext, useEffect, useId, useRef, useState, type PropsWithChildren, type RefObject } from 'react';
import { View, useWindowDimensions, type PointerEvent } from 'react-native';
import { Portal, PortalHost } from '@rn-primitives/portal';
import { StyleSheet } from 'react-native-unistyles';
import { surface } from './Surface';
import { Text } from './Text';

type Bounds = { readonly x: number; readonly y: number; readonly width: number; readonly height: number };
// Long enough that passing over a toolbar does not flash hints; the delay is the behavior.
const hoverDelay = 500;
// A touch has no pointer to leave the control: its reason stays long enough to read, then goes.
const touchDuration = 4000;
// One hint shows at a time: opening another closes it, since a touch elsewhere never leaves the first control.
let closeShown = () => {};

const HintHost = createContext<string | undefined>(undefined);

/** A dialog or the Inspector mounts above the app root, where hints are drawn otherwise: it wraps its content in
 * this layer, inside its full-window overlay, so hints of the controls in it show over it. */
export function HintLayer({ children }: PropsWithChildren) {
  const host = useId();
  return <HintHost.Provider value={host}>{children}<PortalHost name={host} /></HintHost.Provider>;
}

/** The one hint owner: names a control under a mouse pointer and, when the control is
 * unavailable, says why, to a touch as well. Screen readers get the same text through the
 * control's accessibility label and hint.
 */
export function useTooltip(target: RefObject<View | null>, title: string | undefined, detail?: string) {
  const id = useId();
  const host = useContext(HintHost);
  const [anchor, setAnchor] = useState<Bounds | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const hide = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    setAnchor(null);
  };
  useEffect(() => () => { if (timer.current) clearTimeout(timer.current); }, []);
  useEffect(() => { if (!title) hide(); }, [title]);
  if (!title) return { handlers: {}, tooltip: null };
  const show = () => {
    closeShown();
    closeShown = hide;
    target.current?.measureInWindow((x, y, width, height) => setAnchor({ x, y, width, height }));
  };
  return {
    handlers: {
      onPointerEnter: (event: PointerEvent) => {
        if (event.nativeEvent.pointerType !== 'mouse') return;
        if (timer.current) clearTimeout(timer.current);
        timer.current = setTimeout(() => {
          timer.current = null;
          show();
        }, hoverDelay);
      },
      onPointerLeave: (event: PointerEvent) => { if (event.nativeEvent.pointerType === 'mouse') hide(); },
      onPointerDown: hide,
      onTouchStart: () => {
        if (!detail) return;
        show();
        timer.current = setTimeout(hide, touchDuration);
      },
    },
    tooltip: anchor ? <Portal name={`tooltip${id}`} hostName={host}><Bubble title={title} detail={detail} anchor={anchor} /></Portal> : null,
  };
}

function Bubble({ title, detail, anchor }: { readonly title: string; readonly detail?: string; readonly anchor: Bounds }) {
  const window = useWindowDimensions();
  const [size, setSize] = useState<{ width: number; height: number } | null>(null);
  const gap = 6;
  const margin = 8;
  const left = size ? Math.max(margin, Math.min(window.width - size.width - margin, anchor.x + anchor.width / 2 - size.width / 2)) : anchor.x;
  const below = anchor.y + anchor.height + gap;
  const top = size && below + size.height > window.height - margin ? Math.max(margin, anchor.y - gap - size.height) : below;
  return <View pointerEvents="none" aria-hidden testID="tooltip" style={[styles.bubble, { left, top, opacity: size ? 1 : 0 }]}
    onLayout={event => {
      const { width, height } = event.nativeEvent.layout;
      setSize(current => current?.width === width && current.height === height ? current : { width, height });
    }}>
    <Text variant="detail" tone="media">{title}</Text>
    {detail ? <Text variant="detail" tone="media" muted>{detail}</Text> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  bubble: {
    position: 'absolute', maxWidth: 280, gap: 2,
    paddingHorizontal: theme.spacing.small, paddingVertical: theme.spacing.tiny + 1,
    // Dense: over a light page the thin popover fill lets the page lift it until the reason line no longer reads.
    ...surface(theme, 'popover', { fill: 'dense', web: { position: 'fixed', zIndex: 1200, userSelect: 'none' } }),
  },
}));
