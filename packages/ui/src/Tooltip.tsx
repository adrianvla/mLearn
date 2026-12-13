import { useEffect, useId, useRef, useState, type RefObject } from 'react';
import { Platform, View, useWindowDimensions, type PointerEvent } from 'react-native';
import { Portal } from '@rn-primitives/portal';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { Icon } from './Icon';
import { Text } from './Text';

type Bounds = { readonly x: number; readonly y: number; readonly width: number; readonly height: number };
// Long enough that passing over a toolbar does not flash hints; the delay is the behavior.
const hoverDelay = 500;

/** The one hover hint owner: names a control under a mouse pointer and, when the
 * control is unavailable, says why. Touch and keyboard users get the same text
 * through the control's accessibility label and hint, so native renders nothing.
 */
export function useTooltip(target: RefObject<View | null>, title: string | undefined, detail?: string) {
  const id = useId();
  const [anchor, setAnchor] = useState<Bounds | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const hide = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    setAnchor(null);
  };
  useEffect(() => () => { if (timer.current) clearTimeout(timer.current); }, []);
  useEffect(() => { if (!title) hide(); }, [title]);
  if (Platform.OS !== 'web' || !title) return { handlers: {}, tooltip: null };
  return {
    handlers: {
      onPointerEnter: (event: PointerEvent) => {
        if (event.nativeEvent.pointerType !== 'mouse') return;
        if (timer.current) clearTimeout(timer.current);
        timer.current = setTimeout(() => {
          timer.current = null;
          target.current?.measureInWindow((x, y, width, height) => setAnchor({ x, y, width, height }));
        }, hoverDelay);
      },
      onPointerLeave: hide,
      onPointerDown: hide,
    },
    tooltip: anchor ? <Portal name={`tooltip${id}`}><Bubble title={title} detail={detail} anchor={anchor} /></Portal> : null,
  };
}

/** A constraint stated beside the controls it limits: an icon that explains on hover
 * and is read in full by assistive technology. */
export function InfoHint({ text, testID }: { readonly text: string; readonly testID?: string }) {
  const { theme } = useUnistyles();
  const target = useRef<View>(null);
  const hint = useTooltip(target, text);
  return <>
    <View ref={target} {...hint.handlers} accessible accessibilityRole="text" accessibilityLabel={text} testID={testID}
      style={styles.hint}>
      <Icon name="info" size={18} color={theme.colors.muted} />
    </View>
    {hint.tooltip}
  </>;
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
  hint: { width: 32, height: 32, alignItems: 'center', justifyContent: 'center', _web: { cursor: 'help' } },
  bubble: {
    position: 'absolute', maxWidth: 280, gap: 2,
    paddingHorizontal: theme.spacing.small, paddingVertical: theme.spacing.tiny + 1,
    borderRadius: theme.radius - 2, borderWidth: 1, borderColor: theme.media.border,
    backgroundColor: theme.media.chrome,
    _web: { position: 'fixed', zIndex: 1200, userSelect: 'none', backdropFilter: theme.media.backdrop,
      boxShadow: '0 6px 18px #00000059' },
  },
}));
