import { createContext, useContext, useState, type PropsWithChildren } from 'react';

export type InteractionState = {
  readonly hovered: boolean;
  readonly pressed: boolean;
  readonly focused: boolean;
  readonly disabled: boolean;
};

const Forced = createContext<Partial<InteractionState> | null>(null);

/** Forces states on every interactive control below it, for inspection tools
 * such as the UI gallery. Product screens never render it. */
export function InteractionStateOverride({ state, children }: PropsWithChildren<{ readonly state: Partial<InteractionState> | null }>) {
  return <Forced.Provider value={state}>{children}</Forced.Provider>;
}

/** The one owner of hover, press and focus for interactive controls. Spread
 * `handlers` onto the Pressable (chaining any caller handlers) and style from `state`. */
export function useInteractionState(disabled = false) {
  const [hovered, setHovered] = useState(false);
  const [pressed, setPressed] = useState(false);
  const [focused, setFocused] = useState(false);
  // A press that disables its own control never receives the release.
  if (disabled && pressed) setPressed(false);
  const forced = useContext(Forced);
  const state: InteractionState = { hovered, pressed, focused, disabled, ...forced };
  return {
    state,
    handlers: {
      onHoverIn: () => setHovered(true),
      onHoverOut: () => setHovered(false),
      onPressIn: () => setPressed(true),
      onPressOut: () => setPressed(false),
      onFocus: () => setFocused(true),
      onBlur: () => setFocused(false),
    },
  };
}
