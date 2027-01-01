import { useRef, type KeyboardEvent } from 'react';
import { Pressable, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import { compose, interactionFeedback, pressMotion, tooltipContent } from './primitives/StylePart';
import { useInteractionState, type InteractionState } from './primitives/InteractionState';
import { indicator, shape, surface, surfaceInteraction } from './primitives/Surface';
import { useGround } from './primitives/Ground';
import { useTooltip } from './primitives/Tooltip';

/** One setting that is on or off. The label beside it is the row's; `label` names it for assistive technology. */
export function Switch({ label, value, onValueChange, disabled = false, accessibilityHint, testID }: {
  readonly label: Said;
  readonly value: boolean;
  readonly onValueChange: (value: boolean) => void;
  readonly disabled?: boolean;
  /** Why the switch is unavailable, shown on hover and on touch. */
  readonly accessibilityHint?: Said;
  readonly testID?: string;
}) {
  const read = useTexts();
  const media = useGround() === 'media';
  const target = useRef<View>(null);
  const { state, handlers } = useInteractionState(disabled, target);
  const tip = tooltipContent(state, { name: label, iconOnly: false, ...(accessibilityHint ? { hint: accessibilityHint } : {}) });
  const hint = useTooltip(target, tip.title, tip.detail);
  const toggle = () => onValueChange(!value);
  // React Native Web presses only buttons with Space; a switch answers it too, without scrolling the page.
  const space = { onKeyDown: (event: KeyboardEvent) => {
    if (event.key !== ' ' || state.disabled) return;
    event.preventDefault();
    if (!event.repeat) toggle();
  } };
  return <View {...space}>
    <Pressable ref={target} testID={testID} accessibilityRole="switch" accessibilityLabel={read(label)}
      accessibilityHint={read(accessibilityHint)} accessibilityState={{ checked: value, disabled: state.disabled }}
      aria-checked={value} aria-disabled={state.disabled} disabled={state.disabled}
      {...hint.handlers} {...handlers} onPress={toggle} style={styles.target}>
      <View style={[styles.track(value, media), styles.interaction(state, value, media)]}><View style={styles.thumb} /></View>
    </Pressable>
    {hint.tooltip}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  // The hit area is taller than the track; the row it sits in keeps the height of its text.
  target: { minWidth: 44, minHeight: 44, marginVertical: -8, justifyContent: 'center',
    ...surface(theme, 'bare', { outline: false }), _web: { ...surface(theme, 'bare', { outline: false })._web, outlineStyle: 'none' } },
  track: (on: boolean, media: boolean) => ({ width: 50, height: 26, padding: 3, flexDirection: 'row', alignItems: 'center',
    justifyContent: on ? 'flex-end' : 'flex-start', ...surface(theme, 'control', { flat: true, media }), ...(on ? indicator(theme, 'positive') : {}) }),
  thumb: { width: 18, height: 18, ...surface(theme, 'control', { state: 'hover', flat: true }), ...shape(theme, 'keycap') },
  interaction: (state: InteractionState, on: boolean, media: boolean) => compose(
    surfaceInteraction(theme, state, on ? { filled: true } : { role: 'control', media }).style,
    pressMotion(state).style, interactionFeedback(theme, state).style),
}));
