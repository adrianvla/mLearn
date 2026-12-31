import type { ResolvedTheme, SurfaceLook, SurfaceRole } from '@mlearn/theme';
import { webRole, type WordLook } from './DocumentSurface';
import { byFlag, interactionFeedback, type StylePart, type SurfaceLayer } from './StylePart';
import type { InteractionState } from './InteractionState';
import { black, contrast, css, layer, legibleOn, mix, parseHex, white } from './Contrast';

export type SurfaceEdge = 'top' | 'bottom' | 'left' | 'right';

export interface SurfaceOptions {
  readonly media?: boolean;
  /** Edges that carry the outline of a docked role (pane, bar). Other roles are outlined all round. */
  readonly edges?: readonly SurfaceEdge[];
  readonly state?: 'hover' | 'selected';
  readonly capsule?: boolean;
  /** A message's tail: the bottom corner on that side is tightened toward the sender. */
  readonly tail?: 'start' | 'end';
  /** A docked bottom sheet: only the top corners are round and only the top edge is outlined. */
  readonly sheet?: true;
  /** The role's fill and shape without its outline, for a surface nested in an outlined one. */
  readonly outline?: false | 'reserved';
  /** The role's look without its elevation, for controls that sit in a row. */
  readonly flat?: true;
  /** No fill at rest: the role's hover and press surface appear only under the pointer (the Inspector's More menu).
   * Marked on web so the gallery check can tell an approved quiet control from a missing surface. */
  readonly rest?: 'quiet';
  /** A denser fill of a translucent role where content behind would show through. */
  readonly fill?: 'dense' | 'opaque';
  /** Web draws a translucent look on a `BackdropLayer`: the container keeps outline, shape and elevation,
   * the layer gets fill and blur. Native has no backdrop layer, so the container draws the fill there. */
  readonly layer?: 'container' | 'backdrop';
  /** Web-only layout the caller adds alongside the look (position, z-index). */
  readonly web?: Readonly<Record<string, unknown>>;
}

function lookFor(theme: ResolvedTheme, role: SurfaceRole, media = false): SurfaceLook {
  const look: SurfaceLook = theme.surfaceRoles[role];
  return media && look.media ? look.media : look;
}

/** The style of a surface role. Components request roles; only the theme decides their look. */
export function surface(theme: ResolvedTheme, role: SurfaceRole, options: SurfaceOptions = {}) {
  const look = lookFor(theme, role, options.media);
  const state = options.state ? look[options.state] : undefined;
  const fill = options.fill && look.fills?.[options.fill];
  const quiet = options.rest === 'quiet' && !state;
  const background = quiet ? 'transparent' : state?.background ?? (options.fill === 'opaque' ? fill : undefined) ?? look.background;
  const webBackground = quiet ? undefined : state?.background ?? fill ?? look.webBackground;
  const border = options.outline === 'reserved' ? theme.surfaceRoles.bare.background
    : options.outline === false ? undefined : state?.border ?? look.border;
  const shadow = options.flat ? undefined : (options.state === 'hover' ? look.hover?.shadow : undefined) ?? look.shadow;
  const radius = options.capsule ? 999 : look.radius;
  const translucent = !quiet && (webBackground !== undefined || look.backdrop !== undefined);
  if (options.layer === 'backdrop') {
    return { ...(radius === undefined ? {} : { borderRadius: radius }),
      _web: { backgroundColor: webBackground ?? background, backdropFilter: look.backdrop,
        ...(look.falloff ? { backgroundImage: look.falloff } : {}), ...options.web } };
  }
  const edges = options.edges ?? [];
  const selectedWidth = options.state === 'selected' ? look.selected?.borderWidth : undefined;
  const widths = border === undefined ? {} : options.sheet ? { borderTopWidth: 1, borderBottomWidth: 0, borderLeftWidth: 0, borderRightWidth: 0 }
    : selectedWidth ? { borderWidth: selectedWidth } : look.edged
    ? { borderTopWidth: edges.includes('top') ? 1 : 0, borderBottomWidth: edges.includes('bottom') ? 1 : 0,
      borderLeftWidth: edges.includes('left') ? 1 : 0, borderRightWidth: edges.includes('right') ? 1 : 0 }
    : { borderWidth: 1, ...(look.bottomWidth ? { borderBottomWidth: look.bottomWidth } : {}) };
  const split = options.layer === 'container';
  return {
    backgroundColor: background,
    ...(border === undefined ? {} : { borderColor: border, ...widths }),
    ...(radius === undefined ? {} : options.sheet
      ? { borderTopLeftRadius: radius, borderTopRightRadius: radius, borderBottomLeftRadius: 0, borderBottomRightRadius: 0 }
      : { borderRadius: radius }),
    ...(options.tail && radius !== undefined
      ? options.tail === 'start' ? { borderBottomLeftRadius: radius / 4 } : { borderBottomRightRadius: radius / 4 } : {}),
    _web: {
      ...webRole(role),
      ...(quiet ? { '--mlearn-rest': 'quiet' } : {}),
      ...(split ? { backgroundColor: 'transparent' } : translucent
        ? { backgroundColor: webBackground ?? background, backdropFilter: look.backdrop } : {}),
      ...(!split && !quiet && look.falloff ? { backgroundImage: look.falloff } : {}),
      ...(shadow ? { boxShadow: shadow } : {}),
      ...options.web,
    },
  };
}

/** Only what a role's hover or selection changes, layered over the surface's own style. */
export function surfaceState(theme: ResolvedTheme, role: SurfaceRole, state: 'hover' | 'selected' | 'selectedHover', media = false): SurfaceStateStyle {
  const look = lookFor(theme, role, media);
  const change: Partial<Pick<SurfaceLook, 'background' | 'border' | 'shadow'>> = look[state] ?? {};
  return { ...(change.background === undefined ? {} : { backgroundColor: change.background }),
    ...(change.border === undefined ? {} : { borderColor: change.border }),
    ...(change.shadow === undefined ? {} : { _web: { boxShadow: change.shadow } }) };
}

export type SurfaceStateStyle = { readonly backgroundColor?: string; readonly borderColor?: string;
  readonly _web?: { readonly filter?: string; readonly boxShadow?: string; readonly backgroundImage?: string } };
/** `selected` takes the role's selected hover where it defines one, so hover on the selection never falls below it.
 * `padded`: the control's border is transparent hit padding (`extendedHit`), so a state edge is drawn only inset. */
type InteractionLook = { readonly role: SurfaceRole; readonly media?: boolean; readonly selected?: boolean; readonly padded?: boolean;
  /** What the control opened is showing: it rests set in, and still answers the pointer and a press. */
  readonly open?: boolean }
  | { readonly pill: { readonly tone: PillTone; readonly palette?: 'content' | 'media' }; readonly open?: boolean }
  /** A control whose fill is a data colour, such as a switch that is on: hover brightens the fill it has. */
  | { readonly filled: true };

/** The surface style part of a control: while it shows hover, its role's hover change, or a tinted pill's;
 * while pressed, the same surface (a touch press has no hover) set in by the theme's pressed look; while
 * disabled, an accent control takes the neutral control look so it no longer reads as the emphasised action.
 * The control's base look stays with `surface`/`pill`; this layers only what the state changes. */
export function surfaceInteraction(theme: ResolvedTheme, state: InteractionState,
  look: InteractionLook): StylePart<SurfaceStateStyle & SurfaceLayer>;
export function surfaceInteraction(theme: ResolvedTheme, state: InteractionState,
  look: InteractionLook): StylePart<SurfaceStateStyle> {
  const hovered: SurfaceStateStyle = 'filled' in look ? { _web: { filter: 'brightness(1.12)' } } : 'role' in look ? surfaceState(theme, look.role,
      look.selected && lookFor(theme, look.role, look.media).selectedHover ? 'selectedHover' : 'hover', look.media)
    : pill(theme, { ...look.pill, hovered: true });
  // A padded control's border is its transparent hit padding: the edge a state colours is drawn inset instead.
  const { borderColor: edge, ...inside } = hovered;
  const shown: SurfaceStateStyle = 'padded' in look && look.padded && edge
    ? { ...inside, _web: { ...inside._web, boxShadow: `inset 0 0 0 1px ${edge}` } } : hovered;
  const isOpen = 'open' in look && look.open === true;
  const setIn: SurfaceStateStyle = { ...shown, _web: { ...shown._web, boxShadow: theme.pressed.shadow } };
  if (isOpen && !state.hovered && !state.pressed && !state.disabled) return { style: setIn };
  return { style: byFlag<SurfaceStateStyle>(state, {
    hovered: isOpen ? { ...setIn, _web: { ...setIn._web, filter: 'brightness(1.2)' } } : shown,
    pressed: { ...shown, _web: { ...shown._web, filter: theme.pressed.filter, boxShadow: theme.pressed.shadow } },
    focused: null,
    // A pointer control draws its edge as an inset shadow (`extendedHit`), so the neutral edge is drawn both ways.
    // Painting a padded control's border would grow its surface to the whole hit target, a recessed plate.
    disabled: 'role' in look && look.role === 'accent' ? { backgroundColor: theme.surfaceRoles.control.background,
      ...(look.padded ? {} : { borderColor: theme.surfaceRoles.control.border }),
      _web: { boxShadow: `inset 0 0 0 1px ${theme.surfaceRoles.control.border}` } } : null,
  }) };
}

/** The `word` role and its state looks as the plain values `wordSurface` draws. Over a page image, whose pixels may be
 * any colour, hover takes the selection tint, since a neutral wash vanishes on white paper, and the ring is drawn
 * inside the word, since its text region clips what lies outside. */
export function wordLook(theme: ResolvedTheme, on: 'content' | 'media' | 'image'): WordLook {
  const look = lookFor(theme, 'word', on === 'media');
  const selected = look.selected?.background ?? look.background;
  const { outlineWidth, outlineColor, outlineOffset } = interactionFeedback(theme,
    { hovered: false, pressed: false, focused: true, disabled: false }).style._web!;
  return { background: look.background, selected, radius: look.radius, pressed: theme.pressed.shadow,
    hover: on === 'image' ? selected : look.hover?.background ?? look.background,
    ring: { outlineWidth, outlineColor, outlineOffset: on === 'image' ? -outlineWidth : outlineOffset } };
}

/** The word a panel is about, inside that panel's own text: the selection fill with an underline. */
export function markedWord(theme: ResolvedTheme, on: 'content' | 'media') {
  const { selected, radius } = wordLook(theme, on);
  return { background: selected, borderRadius: radius, boxShadow: `inset 0 -2px 0 ${theme.media.explanation.translation.ink}` };
}

/** For inline styles outside `StyleSheet.create`, which ignore `_web`: fill, outline and shape only.
 * The component's stylesheet applies the same role for its web look. */
export function inlineSurface(theme: ResolvedTheme, role: SurfaceRole, options: SurfaceOptions = {}) {
  const { _web: _webLook, ...style } = surface(theme, role, options);
  return style;
}

export type PillTone = 'neutral' | 'info' | 'positive' | 'negative' | 'warning';
export type PillLook =
  | { readonly tone: PillTone; readonly palette?: 'content' | 'media'; readonly hovered?: boolean }
  /** A package-supplied hue: a translucent tint of it over the theme's floor, so the parent cannot wash it out. */
  | { readonly hue: string; readonly palette?: 'content' | 'media' }
  | { readonly quiet: 'content' | 'media' | 'metadata' };

/** The tinted look of state pills, readings and badges: a sheen from the tone's top to its surface. */
export function pill(theme: ResolvedTheme, look: PillLook) {
  const role = theme.surfaceRoles.pill;
  const sheen = role.shadow;
  if ('quiet' in look) {
    return { borderRadius: role.radius, backgroundColor: look.quiet === 'metadata' ? theme.media.metadata
      : look.quiet === 'media' ? theme.media.badge : theme.controls.surface };
  }
  if ('hue' in look) {
    const { hue, floor } = hueLayers(theme, look.hue, look.palette);
    const tint = (alpha: number) => `rgba(${hue.map(Math.round).join(',')},${alpha})`;
    // Opaque under its tint: the page never shows through, so `hueInk` can certify the label on the pill itself.
    return { borderRadius: role.radius, backgroundColor: css(mix(hue, floor, hueTint.middle)),
      _web: { backgroundImage: `linear-gradient(${tint(hueTint.top)}, ${tint(hueTint.bottom)}), linear-gradient(${css(floor)}, ${css(floor)})`, boxShadow: sheen } };
  }
  const colors = (look.palette === 'media' ? theme.media.pills : theme.pills)[look.tone];
  // The rest sheen is a gradient image over the fill, so hover replaces the image (a fill change alone never shows)
  // and rims the pill in its tone: the tone's top is already the lightest fill its label can hold at 4.5:1.
  if (look.hovered) return { backgroundColor: colors.top,
    _web: { backgroundImage: 'none', boxShadow: `inset 0 0 0 1px ${colors.text.slice(0, 7)}99`, filter: 'brightness(1.08)' } };
  return { borderRadius: role.radius, backgroundColor: colors.surface, borderColor: colors.top,
    _web: { ...webRole('pill'), backgroundImage: `linear-gradient(${colors.top}, ${colors.surface})`, boxShadow: sheen } };
}

const hueTint = { top: 0.32, middle: 0.25, bottom: 0.18 };
const hueLayers = (theme: ResolvedTheme, hue: string, palette: 'content' | 'media' = 'content') => {
  const floor = parseHex(lookFor(theme, 'pill', palette === 'media').background) ?? black;
  return { hue: parseHex(hue) ?? floor, floor };
};

/** The label ink for a package hue's pill: the hue, lifted toward white on a dark pill, then on toward white or black
 * (whichever the pill favours) until it reads at 4.5:1 on the pill's weakest point of its tint gradient. */
export function hueInk(theme: ResolvedTheme, color: string, palette?: 'content' | 'media') {
  const { hue, floor } = hueLayers(theme, color, palette);
  const [top, bottom] = [mix(hue, floor, hueTint.top), mix(hue, floor, hueTint.bottom)];
  const toward = contrast(white, top) >= contrast(black, top) ? white : black;
  const weakest = contrast(toward, top) <= contrast(toward, bottom) ? top : bottom;
  return css(legibleOn(toward === white ? mix(hue, white, 0.7) : hue, toward, weakest));
}

/** The ink of a state that is only a word: its tone, moved until it reads on the weakest ground it can stand on. */
export function stateInk(theme: ResolvedTheme, tone: PillTone, palette?: 'content' | 'media') {
  const media = palette === 'media';
  const ink = parseHex((media ? theme.media.pills : theme.pills)[tone].text) ?? black;
  // On media the weakest is the light falloff at the top of the glass, over a white page.
  const grounds = media ? [mix(white, layer(theme.surfaceRoles.overlay.fills.dense, white), 0.08), layer(theme.media.panel, black)]
    : [layer(theme.surfaceRoles.page.background, white), layer(theme.colors.surface, white)];
  const weakest = grounds.reduce((a, b) => contrast(ink, a) <= contrast(ink, b) ? a : b);
  return css(legibleOn(ink, contrast(white, weakest) >= contrast(black, weakest) ? white : black, weakest));
}

/** A role's corner radius alone, for a hit area or clip that must follow the surface it covers. */
export function shape(theme: ResolvedTheme, role: SurfaceRole, options: { readonly capsule?: true } = {}) {
  const look: SurfaceLook = theme.surfaceRoles[role];
  return options.capsule ? { borderRadius: 999 } : look.radius === undefined ? {} : { borderRadius: look.radius };
}

export type IndicatorTone = 'accent' | 'info' | 'positive' | 'warning' | 'negative';
/** A data fill rather than a surface: progress and result bars, an unseen-item dot, a switch that is on. */
export function indicator(theme: ResolvedTheme, tone: IndicatorTone = 'accent', options: { readonly round?: boolean } = {}) {
  const fill = tone === 'accent' ? theme.colors.accent : tone === 'positive' ? theme.feedback.success : theme.pills[tone].text;
  return { backgroundColor: fill, ...(options.round ? { borderRadius: 999 } : {}) };
}

/** A rule between regions of one surface. `strong` is the 2 px muted marker that leads a section heading,
 * `grammar` the coloured edge of one grammar point, `translation` the line under the explained word. */
export function divider(theme: ResolvedTheme, edge: SurfaceEdge, tone: 'content' | 'media' | 'strong' | 'grammar' | 'translation' = 'content') {
  const color = tone === 'grammar' || tone === 'translation' ? theme.media.explanation[tone].ink : tone === 'media' ? theme.media.border : tone === 'strong' ? theme.colors.muted : theme.colors.border;
  const width = tone === 'grammar' ? 3 : tone === 'strong' || tone === 'translation' ? 2 : 1;
  switch (edge) {
    case 'top': return { borderTopWidth: width, borderTopColor: color };
    case 'bottom': return { borderBottomWidth: width, borderBottomColor: color };
    case 'left': return { borderLeftWidth: width, borderLeftColor: color };
    case 'right': return { borderRightWidth: width, borderRightColor: color };
  }
}

/** Web scroll edge: content fades into `color` toward the bottom of the region. */
export function fadeInto(color: string) {
  return { _web: { backgroundImage: `linear-gradient(180deg, transparent 0%, transparent 30%, ${color} 130%)` } };
}

/** Web scroll edge: `color` fades out from the top of the region. */
export function fadeFrom(color: string) {
  return { _web: { backgroundImage: `linear-gradient(180deg, ${color}, transparent)` } };
}
