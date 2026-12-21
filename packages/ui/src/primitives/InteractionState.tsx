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

type FocusEventLike = { readonly target?: unknown; readonly nativeEvent?: { readonly target?: unknown } };

/** Whether a focus event is keyboard focus. On the web a click or tap also focuses a control but is not
 * `:focus-visible`, so it draws no ring; a platform without that query keeps every focus. */
export function showsFocusRing(event: FocusEventLike | undefined): boolean {
  const target = (event?.target ?? event?.nativeEvent?.target) as { matches?: (selector: string) => boolean } | undefined;
  return typeof target?.matches !== 'function' || target.matches(':focus-visible');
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
      onFocus: (event?: FocusEventLike) => setFocused(showsFocusRing(event)),
      onBlur: () => setFocused(false),
    },
  };
}
