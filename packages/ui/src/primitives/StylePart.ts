import type { ResolvedTheme } from '@mlearn/theme';
import type { Said } from '@mlearn/texts';
import type { InteractionState } from './InteractionState';

export type InteractionFlag = keyof InteractionState;

/** A style that a part contributes. `_web` holds web-only keys, which Unistyles resolves per stylesheet entry. */
export type StyleFragment = { readonly [key: string]: unknown; readonly _web?: { readonly [key: string]: unknown } };

/** What a style part contributes for each interaction flag, `null` where the flag changes nothing it owns.
 * A full record: adding a flag to `InteractionState` fails to compile until every style part decides. */
export type PerFlag<Style extends StyleFragment> = { readonly [Flag in InteractionFlag]: Style | null };

/** A style part's output. `handlers` only where the style part owns the events. */
export type StylePart<Style extends StyleFragment, Handlers = undefined> = Handlers extends undefined
  ? { readonly style: Style } : { readonly style: Style; readonly handlers: Handlers };

/** Precedence of flags, lowest first: a later flag wins where two write the same key. */
const precedence: { readonly [Flag in InteractionFlag]: number } = { hovered: 0, pressed: 1, focused: 2, disabled: 3 };
export const interactionFlags = (Object.keys(precedence) as InteractionFlag[]).sort((a, b) => precedence[a] - precedence[b]);

/** The flags a control shows: a disabled control neither lights up under the pointer nor draws a focus ring.
 * Press passes through, since a forced inspection state may combine it with disabled. */
export function shownState(state: InteractionState): InteractionState {
  return { ...state, hovered: state.hovered && !state.disabled, focused: state.focused && !state.disabled };
}

type Intersect<Union> = (Union extends unknown ? (value: Union) => void : never) extends (value: infer All) => void ? All : never;

// Type-only evidence: even at rest the two style parts can both emit {}.
declare const interactive: unique symbol;
declare const surfaceRole: unique symbol;
type Interactive = { readonly [interactive]: true };
export type SurfaceLayer = { readonly [surfaceRole]: true };
type Fragment = StyleFragment | null | undefined;
type HasSurface<Parts extends readonly Fragment[]> =
  Parts extends readonly [infer First, ...infer Rest extends Fragment[]]
    ? [First] extends [SurfaceLayer] ? true : HasSurface<Rest>
    : false;

/** Interactive layers require a definite role somewhere in the tuple, in either order. */
export function compose<const Parts extends readonly Fragment[]>(
  ...parts: Parts & (Extract<Parts[number], Interactive> extends never ? unknown
    : HasSurface<Parts> extends true ? unknown : never)
): Intersect<NonNullable<Parts[number]>>;
export function compose(...parts: Fragment[]) {
  return layer(...parts);
}

/** Layers fragments in order: later keys win, `_web` merges one level deep as separate stylesheet entries would. */
function layer<const Fragments extends readonly Fragment[]>(
  ...fragments: Fragments
): Intersect<NonNullable<Fragments[number]>> {
  let web: { [key: string]: unknown } | undefined;
  const style: { [key: string]: unknown } = {};
  for (const fragment of fragments) {
    if (!fragment) continue;
    const { _web, ...rest } = fragment;
    Object.assign(style, rest);
    if (_web) web = { ...web, ..._web };
  }
  return (web ? { ...style, _web: web } : style) as Intersect<NonNullable<Fragments[number]>>;
}

export function byFlag<Style extends StyleFragment>(state: InteractionState, perFlag: PerFlag<Style>): Style {
  const shown = shownState(state);
  return layer(...interactionFlags.map(flag => shown[flag] ? perFlag[flag] : null)) as Style;
}

type Handler = ((event: never) => void) | null | undefined;
type EventOf<Caller extends Handler> = NonNullable<Caller> extends (event: infer Event) => void ? Event : never;
type Chained<Caller extends { readonly [name: string]: Handler }> = { [Name in keyof Caller]-?: (event: EventOf<Caller[Name]>) => void };

/** Runs each style part handler, then the caller's handler of the same name, both with the event. */
export function chainHandlers<Caller extends { readonly [name: string]: Handler }>(
  own: { readonly [Name in keyof Caller]-?: (event: never) => void }, caller: Caller,
): Chained<Caller> {
  const chained: { [name: string]: (event: never) => void } = {};
  for (const name of Object.keys(own) as (keyof Caller & string)[]) {
    chained[name] = (event: never) => { own[name](event); caller[name]?.(event); };
  }
  return chained as Chained<Caller>;
}

export type FeedbackStyle = { readonly opacity?: number; readonly _web?: {
  readonly outlineWidth: number; readonly outlineStyle: 'solid'; readonly outlineColor: string; readonly outlineOffset: number } };

/** Keyboard focus draws the accent ring outside the control's edge; a disabled control fades. */
export function interactionFeedback(theme: ResolvedTheme, state: InteractionState): StylePart<FeedbackStyle & Interactive>;
export function interactionFeedback(theme: ResolvedTheme, state: InteractionState): StylePart<FeedbackStyle> {
  return { style: byFlag<FeedbackStyle>(state, {
    hovered: null,
    pressed: null,
    focused: { _web: { outlineWidth: 2, outlineStyle: 'solid', outlineColor: theme.colors.accent, outlineOffset: 2 } },
    disabled: { opacity: 0.5 },
  }) };
}

export type MotionStyle = { readonly transform?: [{ scale: number }] };

/** A pressed control gives slightly under the finger or pointer. */
export function pressMotion(state: InteractionState, scale = 0.98): StylePart<MotionStyle> {
  return { style: byFlag<MotionStyle>(state, {
    hovered: null,
    pressed: { transform: [{ scale }] },
    focused: null,
    disabled: null,
  }) };
}

export type TooltipControl = {
  readonly name: Said;
  readonly tooltip?: Said;
  readonly iconOnly: boolean;
  /** Why the control is unavailable, from its accessibility hint. */
  readonly hint?: Said;
};

/** The hover hint a control shows: the caller's hint; else an icon-only control's name, or an unavailable
 * control's name with the reason. Rendering, timing and pointer events stay with `useTooltip`. */
export function tooltipContent(state: InteractionState, control: TooltipControl): { readonly title?: Said; readonly detail?: Said } {
  const reason = state.disabled ? control.hint : undefined;
  return { title: control.tooltip ?? (control.iconOnly || reason ? control.name : undefined), detail: reason };
}
