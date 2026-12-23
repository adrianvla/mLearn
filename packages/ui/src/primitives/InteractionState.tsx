import { createContext, useContext, useLayoutEffect, useRef, useState, type PropsWithChildren, type RefObject } from 'react';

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

/** The input that last moved focus on the web. Chromium still matches `:focus-visible` after a click on a
 * toggle and after a menu or select hands focus back by script, so the selector alone draws rings the
 * learner never asked for. Pointer input since the last key press means no ring. */
let pointerLast = false;
const page = (globalThis as { document?: {
  addEventListener: (type: string, listener: () => void, capture: boolean) => void;
  readonly activeElement: unknown; readonly body: unknown;
} }).document;
page?.addEventListener('pointerdown', () => { pointerLast = true; }, true);
page?.addEventListener('keydown', () => { pointerLast = false; }, true);

/** Whether a focus event is keyboard focus. On the web a click or tap also focuses a control, and a script
 * may return focus after one; neither draws a ring. A platform without `:focus-visible` keeps every focus. */
export function showsFocusRing(event: FocusEventLike | undefined): boolean {
  const target = (event?.target ?? event?.nativeEvent?.target) as { matches?: (selector: string) => boolean } | undefined;
  if (typeof target?.matches !== 'function') return true;
  return !pointerLast && target.matches(':focus-visible');
}

/** The one owner of hover, press and focus for interactive controls. Spread
 * `handlers` onto the Pressable (chaining any caller handlers) and style from `state`. On the web a control
 * that disables itself while it works loses the focus; given its `target`, it gets the focus back afterwards,
 * unless the learner has gone elsewhere meanwhile. */
export function useInteractionState(disabled = false, target?: RefObject<{ focus: () => void } | null>) {
  const [hovered, setHovered] = useState(false);
  const [pressed, setPressed] = useState(false);
  const [focused, setFocused] = useState(false);
  // A press that disables its own control never receives the release, nor the loss of focus.
  if (disabled && pressed) setPressed(false);
  if (disabled && focused) setFocused(false);
  const holdsFocus = useRef(false);
  useLayoutEffect(() => {
    if (disabled || !holdsFocus.current || !page || page.activeElement !== page.body) return;
    target?.current?.focus();
  }, [disabled, target]);
  const forced = useContext(Forced);
  const state: InteractionState = { hovered, pressed, focused, disabled, ...forced };
  return {
    state,
    handlers: {
      onHoverIn: () => setHovered(true),
      onHoverOut: () => setHovered(false),
      onPressIn: () => setPressed(true),
      onPressOut: () => setPressed(false),
      onFocus: (event?: FocusEventLike) => { holdsFocus.current = true; setFocused(showsFocusRing(event)); },
      onBlur: () => { holdsFocus.current = disabled; setFocused(false); },
    },
  };
}
