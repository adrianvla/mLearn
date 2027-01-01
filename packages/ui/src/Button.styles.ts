import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import type { ResolvedTheme } from '@mlearn/theme';
import { extendedHit, pointerLayout } from './primitives/PointerLayout';
import type { Ground } from './primitives/Ground';
import { pill, shape, surface as roleSurface, surfaceInteraction } from './primitives/Surface';
import { compose, interactionFeedback, pressMotion } from './primitives/StylePart';
import { black, css, layer, legibleOn, parseHex, white } from './primitives/Contrast';

export type ButtonVariant = 'primary' | 'secondary' | 'quiet' | 'pill' | 'navigation' | 'segment' | 'select' | 'disclosure' | 'preview' | 'dictionary'
  /** One choice in a list of alternatives: left-aligned, transparent until selected. */
  | 'option'
  /** A small underlined text action beside metadata, such as a message's time. */
  | 'link'
  /** Flush status-bar item: no outline or fill until hovered. */
  | 'status'
  /** Action inside the touch control capsule: bare on its dark surface, filled only while selected. */
  | 'capsule'
  /** Sets a value a step further, or shows it, in a bar over the film. */
  | 'adjust'
  /** Takes such a bar away. */
  | 'dismiss';
/** How it is drawn: as its variant, or on media as glass or as a bare glyph that lights up under the pointer. */
export type ButtonLook = ButtonVariant | 'glass' | 'glyph';
export type ButtonTone = 'neutral' | 'positive' | 'negative' | 'warning' | 'info';
/** `large` sizes a pill up for tablet widths. */
/** `column`: one of equal columns in a row. The column gives the width, so the button keeps next to none of it for itself. */
export type ButtonSize = 'default' | 'compact' | 'row' | 'large' | 'column';
/** How a variant is drawn on its ground. Media has one quiet and one raised look: glass, so that a label reads over any
 * picture. An action of full size there stands on a notice of its own and is flat. */
export function drawnAs(variant: ButtonVariant, ground: Ground, size: ButtonSize, iconOnly: boolean): ButtonLook {
  if (ground !== 'media') return variant;
  return variant === 'secondary' && size !== 'default' && !iconOnly ? 'glass'
    : variant === 'quiet' || variant === 'select' ? 'glyph' : variant;
}

/** Action buttons whose label carries their tone (danger, action, success, caution). */
const toned = (variant: ButtonLook, tone: ButtonTone) => tone === 'warning'
  || tone !== 'neutral' && (variant === 'primary' || variant === 'secondary' || variant === 'quiet' || variant === 'glass' || variant === 'glyph');

/** The tones that fill the button too. A destructive action is filled only as the primary action that confirms it;
 * everywhere else it is one action among others and only its words are red. */
const filled = (variant: ButtonLook, tone: ButtonTone) => toned(variant, tone) && (tone !== 'negative' || variant === 'primary');

/** The red of a destructive action that is not filled. The tone's own ink is made for the tone's fill; here it moves on
 * until it reads on the page or a dialog, at rest and under the pointer. */
function dangerInk(theme: ResolvedTheme, variant: ButtonLook, media: boolean) {
  const base = layer(media ? theme.media.panel : theme.colors.surface, black);
  const fills = media ? [theme.media.badge, theme.media.hoverChrome] : variant === 'quiet' ? [theme.controls.quiet] : [theme.controls.field, theme.controls.hover];
  const ink = parseHex((media ? theme.media.pills : theme.pills).negative.text) ?? black;
  const toward = !media && theme.shell.light ? black : white;
  return css(fills.reduce((color, fill) => legibleOn(color, toward, layer(fill, base)), legibleOn(ink, toward, base)));
}

/** The label and icon ink. A control drawn on media takes the media ink, whatever its variant, so it matches the
 * media look `root` gives it; `muted` is recessive chrome at rest. */
export function buttonForeground(theme: ResolvedTheme, variant: ButtonLook, tone: ButtonTone,
  { selected = false, surface = 'content', muted = false }: { readonly selected?: boolean; readonly surface?: Ground; readonly muted?: boolean } = {}) {
  const media = surface === 'media';
  const pills = surface === 'media' ? theme.media.pills : theme.pills;
  return muted ? media ? theme.media.muted : theme.colors.muted
    : variant === 'dismiss' ? theme.media.closeIcon
    : toned(variant, tone) && !filled(variant, tone) ? dangerInk(theme, variant, media)
    : variant === 'pill' || toned(variant, tone) || variant === 'option' && selected ? pills[tone].text
    // An unselected segment sits on the control track, which muted ink cannot hold at 4.5:1; its raised neighbour marks the choice.
    : variant === 'navigation' && !selected ? media ? theme.media.muted : theme.colors.muted
    : variant === 'dictionary' || variant === 'adjust' ? theme.media.muted
    : media ? theme.media.text : theme.colors.text;
}

/** Variants whose pointer height is not the shared control height keep their own and get no hit padding. */
const ownsHeight = (variant: ButtonLook) => variant === 'status' || variant === 'link' || variant === 'pill' || variant === 'dictionary' || variant === 'adjust' || variant === 'dismiss';

/** Pointer buttons at the shared control height are shorter than a hit target, so the element itself grows past its surface. */
export const extendsHit = (variant: ButtonLook, size: ButtonSize, touchLayout: boolean) =>
  pointerLayout(touchLayout) && size !== 'row' && !ownsHeight(variant);

/** A blurred surface that extends its hit box draws the blur on a layer of its own: a backdrop filter fills the whole
 * border box, so on the element itself it would show in the transparent hit padding. */
export const layersBackdrop = (variant: ButtonLook, size: ButtonSize, tone: ButtonTone, iconOnly: boolean, touchLayout: boolean) =>
  variant === 'glass' && !iconOnly && !filled(variant, tone) && extendsHit(variant, size, touchLayout);

export default StyleSheet.create(theme => ({
  root: (variant: ButtonLook, size: ButtonSize, tone: ButtonTone, selected: boolean, iconOnly: boolean, touchLayout: boolean, surface: Ground, iconPosition: 'leading' | 'trailing', rowHeight: 'regular' | 'compact' | null) => {
    const transparent = variant === 'capsule' || variant === 'navigation' || variant === 'segment' || variant === 'option' || variant === 'glyph' || variant === 'adjust' || variant === 'dismiss'
      || variant === 'status';
    const borderless = variant === 'capsule' || variant === 'segment' || variant === 'navigation' && size === 'row' || variant === 'dictionary' || variant === 'pill' || variant === 'quiet' || variant === 'link' || variant === 'option' || variant === 'glyph' || variant === 'adjust' || variant === 'dismiss'
      || variant === 'status';
    // Icon-only buttons are square: their width is their height.
    const side = (height: number) => iconOnly && variant !== 'dictionary' ? { width: height, minWidth: height, paddingHorizontal: 0 } : {};
    const selectedSurface = selected && (variant === 'capsule' || variant === 'quiet' || variant === 'secondary' || variant === 'navigation' || variant === 'segment');
    const media = surface === 'media';
    const tinted = filled(variant, tone);
    const height = theme.controls.height[touchLayout ? 'touch' : rowHeight ?? (size === 'compact' ? 'compact' : 'regular')];
    const pad = extendsHit(variant, size, touchLayout) ? (theme.controls.height.touch - height) / 2 : 0;
    const radius = variant === 'preview' ? height / 2 : theme.radius;
    // Segments share one track, so their labels keep only a small inset to fit side by side.
    const paddingHorizontal = variant === 'dictionary' ? theme.spacing.comfortable : iconOnly || variant === 'segment' ? theme.spacing.small
        : variant === 'link' ? theme.spacing.tiny : variant === 'status' ? theme.spacing.small * 0.75 : size === 'column' ? theme.spacing.tiny / 2 : size === 'compact' || variant === 'pill' ? theme.spacing.compact : theme.spacing.medium;
    // Every button draws a role's look at the control's shape; the role, not the button, owns fill and outline.
    // Quiet icons (the Inspector's More menu, the player bar, the subtitle arrows, header actions, a dialog's close)
    // have no fill at rest; their hover and press surface still apply. One that is on is brighter, not filled.
    const look = iconOnly ? roleSurface(theme, 'control', { flat: true, media,
      state: selected && variant !== 'glyph' ? 'selected' : undefined, ...(borderless ? { outline: false } : {}),
      ...(variant === 'glyph' || variant === 'adjust' || variant === 'quiet' ? { rest: 'quiet' } : {}) })
      : tinted || variant === 'pill' || selected && variant === 'option' ? pill(theme, { tone, palette: surface })
      : selected && variant === 'secondary' ? roleSurface(theme, 'accent', { state: 'selected', flat: true })
      : selectedSurface || selected && variant === 'navigation' && size === 'row'
        ? roleSurface(theme, 'control', { state: 'selected', flat: true, media, ...(borderless ? { outline: false } : {}) })
      : variant === 'preview' ? roleSurface(theme, 'tile', { capsule: true, flat: true })
      // A disclosure is an object you open: it keeps the control's fill and edge at rest.
      : variant === 'select' || variant === 'secondary' || variant === 'disclosure' ? roleSurface(theme, 'control', { flat: true, media })
      : variant === 'primary' ? roleSurface(theme, 'accent', { flat: true })
      : variant === 'dictionary' ? roleSurface(theme, 'overlay', { outline: false, flat: true })
      : variant === 'quiet' || variant === 'link' ? roleSurface(theme, 'quiet', { flat: true })
      : transparent ? roleSurface(theme, 'bare', { outline: borderless ? false : 'reserved' })
      // Dense, because a label on it must read over bright video and white paper.
      : roleSurface(theme, 'popover', { flat: true, fill: 'dense', ...(layersBackdrop(variant, size, tone, iconOnly, touchLayout) ? { layer: 'container' } : {}) });
    const borderColor = 'borderColor' in look && look.borderColor ? look.borderColor : theme.surfaceRoles.control.border;
    return {
      minHeight: size === 'row' ? 64 : 44,
      alignSelf: variant === 'disclosure' || variant === 'option' ? 'stretch' : undefined,
      width: variant === 'dictionary' ? 300 : undefined,
      minWidth: variant === 'glyph' ? 56 : variant === 'select' && size !== 'compact' ? 166 : iconOnly || !pointerLayout(touchLayout) ? 44 : undefined,
      paddingVertical: theme.spacing.small,
      paddingHorizontal,
      ...(size !== 'row' ? side(44) : {}),
      justifyContent: iconOnly ? 'center' : variant === 'navigation' || variant === 'option' || variant === 'disclosure' && iconPosition === 'leading' ? 'flex-start'
        : variant === 'select' || variant === 'dictionary' || variant === 'disclosure' ? 'space-between' : 'center',
      alignItems: 'center',
      flexDirection: 'row', gap: size === 'row' ? theme.spacing.compact : variant === 'status' ? theme.spacing.tiny : variant === 'pill' && size === 'compact' ? theme.spacing.tiny * 1.5 : theme.spacing.small,
      maxWidth: variant === 'option' ? undefined : '100%',
      // As tall as the column with the longest word.
      ...(size === 'column' ? { flexGrow: 1 } : {}),
      ...look,
      ...(variant === 'preview' ? {} : shape(theme, variant === 'status' ? 'popover' : 'control')),
      ...(variant === 'capsule' ? shape(theme, 'control', { capsule: true }) : {}),
      ...(borderless ? { borderWidth: 0 } : {}),
      _web: {
        ...look._web,
        // The themed ring is the only focus indicator; the browser's own outline never draws.
        outlineStyle: 'none',
        ...(variant === 'status' || variant === 'link' ? { minHeight: touchLayout ? theme.controls.height.touch : 24, paddingVertical: 0, ...side(touchLayout ? theme.controls.height.touch : 24) }
          : size !== 'row' ? { minHeight: height + 2 * pad, paddingVertical: theme.spacing.tiny, ...side(height) } : {}),
        ...(pad ? { ...extendedHit(pad, radius, borderless ? undefined : borderColor),
          paddingHorizontal: paddingHorizontal + (borderless ? 0 : 1) } : {}),
        ...(variant === 'pill' ? {
          minHeight: touchLayout ? 44 : 32, paddingVertical: 5,
          ...(size === 'compact' ? { minHeight: touchLayout ? 44 : 28, paddingVertical: 5, paddingHorizontal: 6 } : {}),
          ...(size === 'column' ? { minHeight: touchLayout ? 44 : 28 } : {}),
          ...(size === 'large' ? { minHeight: 56, paddingVertical: 8 } : {}),
        } : {}),
        ...(variant === 'dictionary' ? { minHeight: touchLayout ? 44 : 30, paddingVertical: 0 } : {}),
        ...(variant === 'adjust' || variant === 'dismiss' ? { minHeight: touchLayout ? 44 : 40,
          minWidth: iconOnly || variant === 'dismiss' ? touchLayout ? 44 : 40 : 100 * theme.textScale,
          paddingVertical: 5, paddingHorizontal: 5, ...side(touchLayout ? 44 : 40) } : {}),
      },
    };
  },
  // In a sidebar of a fixed width a long name wraps; its icon stays whole.
  wholeIcon: { flexShrink: 0 },
  // A word that is longer than its place breaks inside it. Over the label and not in it: a second `_web` there would take
  // the substitute fonts of the text role away.
  breaking: { minWidth: 0, _web: { overflowWrap: 'anywhere' as const, hyphens: 'auto' as const } },
  label: (variant: ButtonLook, size: ButtonSize, tone: ButtonTone, selected: boolean, surface: Ground) => ({
    ...theme.typography[variant === 'adjust' ? 'subtitleOffset' : variant === 'dictionary' ? 'dictionaryMeaning'
      : variant === 'option' && surface === 'media' && size !== 'compact' ? 'inspectionBody'
      : variant === 'disclosure' || variant === 'option' ? size === 'compact' ? 'compactAction' : 'action'
      : variant === 'navigation' ? 'navigation' : variant === 'select' ? 'caption' : variant === 'status' || variant === 'link' ? 'detail'
      : variant === 'pill' ? size === 'compact' || size === 'column' ? 'compactPill' : size === 'large' ? 'gradeAction' : 'knowledgeAction' : variant === 'glass' || variant === 'glyph' ? 'mediaAction'
      : size === 'default' ? 'action' : 'compactAction'],
    ...(variant === 'link' ? { textDecorationLine: 'underline' as const } : {}),
    ...(size === 'column' ? { textAlign: 'center' as const } : {}),
    flexShrink: 1, ...(variant === 'dictionary' ? { flex: 1, minWidth: 0 } : {}),
    color: buttonForeground(theme, variant, tone, { selected, surface }),
  }),
  // The same surface as the button's own; it covers the button's outline, so it draws that too.
  // Behind the icon too: an SVG is not positioned, so a positioned layer would otherwise be painted over it.
  // It covers the button's own fill, so it takes the hover fill too.
  backdrop: (hovered: boolean) => ({ position: 'absolute', zIndex: -1, top: 0, bottom: 0, left: 0, right: 0,
    ...roleSurface(theme, 'popover', { flat: true, fill: 'dense', state: hovered ? 'hover' : undefined }), ...shape(theme, 'control') }),
  // The surface reaches past the list on both sides, so the list itself starts where the text above it does.
  outdent: { marginHorizontal: -theme.spacing.compact },
  items: { flex: 1, minWidth: 0 },
  // Muted beside a bare choice; muted ink does not hold 4.5:1 on the lifted fill of a control, where its lighter weight sets it apart.
  detail: (variant: ButtonLook, surface: Ground) => ({ ...theme.typography.dictionaryReading, flexShrink: 1, maxWidth: '40%',
    color: buttonForeground(theme, variant, 'neutral', { surface, muted: variant === 'navigation' || variant === 'dictionary' }) }),
  rowCopy: { flex: 1, minWidth: 0 },
  rowTitle: { ...theme.typography.listTitle, color: theme.colors.text },
  // Beside the title, on its line.
  rowMeta: { ...theme.typography.detail, lineHeight: theme.typography.listTitle.lineHeight, color: theme.colors.muted, flexShrink: 0, alignSelf: 'flex-start' },
  rowDetail: { ...theme.typography.caption, color: theme.colors.muted },
  // Neighbours overlap by one border so a joined row draws a single divider.
  joined: (position: 'start' | 'middle' | 'end') => ({
    ...(position !== 'start' ? { borderTopLeftRadius: 0, borderBottomLeftRadius: 0, marginLeft: -1 } : {}),
    ...(position !== 'end' ? { borderTopRightRadius: 0, borderBottomRightRadius: 0 } : {}),
  }),
  // The surface role's hover, press motion, focus ring and disabled fade, layered in that order.
  interaction: (variant: ButtonLook, tone: ButtonTone, surface: Ground, iconOnly: boolean, selected: boolean, open: boolean, hitPad: boolean, hovered: boolean, pressed: boolean, focused: boolean, disabled: boolean) => {
    const state = { hovered, pressed, focused, disabled };
    const media = surface === 'media';
    // A word preview is dimmed over video at rest; keyboard focus raises it like hover so its text reads.
    const surfaceState = variant === 'dictionary' ? { ...state, hovered: hovered || focused } : state;
    return compose(
      surfaceInteraction(theme, surfaceState, (variant === 'quiet' || variant === 'link') && !media && (iconOnly || !filled(variant, tone)) ? { role: 'quiet' }
        : iconOnly ? { role: 'control', media, padded: hitPad, open }
        : filled(variant, tone) || variant === 'pill' || variant === 'option' && selected ? { pill: { tone, palette: surface }, open }
        : variant === 'dictionary' ? { role: 'overlay', media }
        // Rows, segments and options are alternatives: hover stays below the selection and keeps muted ink legible.
        : variant === 'navigation' || variant === 'segment' || variant === 'option' ? { role: 'choice', media, selected }
        : { role: variant === 'primary' ? 'accent'
          : variant === 'glass' || variant === 'glyph' || variant === 'adjust' || variant === 'dismiss' || variant === 'capsule'
            ? 'popover' : 'control', media, padded: hitPad, open }).style,
      pressMotion(state).style,
      interactionFeedback(theme, state).style);
  },
}));
