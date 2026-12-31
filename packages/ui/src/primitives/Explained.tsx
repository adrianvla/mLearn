import { useEffect, useRef, type PropsWithChildren } from 'react';
import { Pressable, type View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import { useInteractionState, type InteractionState } from './InteractionState';
import { interactionFeedback } from './StylePart';
import { shape, surface } from './Surface';
import { useTooltip } from './Tooltip';

/** A label that says more when it is pointed at, tapped or reached with the keyboard. It stays a label: only the focus
 * ring shows that it answers. `onAsk` comes first, so that what it says can be read then. */
export function Explained({ name, why, onAsk, children }: PropsWithChildren<{
  /** What a screen reader calls it. A control beside it may have the same word. */
  readonly name: Said;
  readonly why: Said;
  readonly onAsk?: () => void;
}>) {
  const read = useTexts();
  const target = useRef<View>(null);
  const { state, handlers } = useInteractionState();
  const { handlers: pointed, tooltip, open, hide } = useTooltip(target, why, undefined, false, true);
  // The press itself takes the hint away first; a second tap leaves it away.
  const wasOpen = useRef(false);
  const ask = () => { onAsk?.(); open(); };
  useEffect(() => { if (state.focused) ask(); }, [state.focused]);
  return <>
    <Pressable ref={target} accessibilityRole="button" accessibilityLabel={read(name)} {...pointed} {...handlers}
      onHoverIn={() => { handlers.onHoverIn(); onAsk?.(); }}
      onBlur={() => { handlers.onBlur(); hide(); }}
      onPointerDown={() => { wasOpen.current = tooltip !== null; hide(); }}
      onPress={() => { if (!wasOpen.current) ask(); wasOpen.current = false; }}
      style={[styles.label, styles.ring(state)]}>{children}</Pressable>
    {tooltip}
  </>;
}

const styles = StyleSheet.create(theme => ({
  // Large enough for a thumb without moving what stands around it.
  label: { paddingVertical: 6, marginVertical: -6, paddingHorizontal: theme.spacing.tiny, marginHorizontal: -theme.spacing.tiny,
    ...surface(theme, 'bare'), ...shape(theme, 'control') },
  ring: (state: InteractionState) => interactionFeedback(theme, state).style,
}));
