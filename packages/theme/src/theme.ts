import type { ThemeDocument } from '@mlearn/contracts';
import { documentSurfaces, washAlpha } from './document';
import quartz from '../../../resources/themes/quartz.json';
import darkQuartz from '../../../resources/themes/dark-quartz.json';

export const builtInThemes: readonly ThemeDocument[] = [quartz, darkQuartz];
export const initialTheme: ThemeDocument = quartz;

/** The theme to paint while the saved one is unknown (the runtime has not answered, or cannot): the system's appearance. */
export function systemTheme(scheme: string | null | undefined): ThemeDocument {
  return scheme === 'dark' ? darkQuartz : quartz;
}

/** Rendering-only projection. Rust is authoritative for accepting and storing theme documents. */
export function resolveTheme(document: ThemeDocument) {
  const rgb = Number.parseInt(document.colors.surface.slice(1, 7), 16);
  const lightSurface = 0.2126 * (rgb >> 16) + 0.7152 * ((rgb >> 8) & 255) + 0.0722 * (rgb & 255) >= 128;
  const builtInPalette = builtInThemes.some(preset => document.id === preset.id
    && Object.entries(preset.colors).every(([key, value]) => document.colors[key as keyof ThemeDocument['colors']] === value));
  const canvas = lightSurface ? '#F3F5F7' : '#000000';
  const secondary = lightSurface ? '#FFFFFF99' : `${document.colors.text.slice(0, 7)}26`;
  /** The hue at `strength` over a white (light) or black (dark) floor, opaque. */
  const tint = (hue: string, strength: number, floor: 0 | 255) => `#${[1, 3, 5].map(offset =>
    Math.round(floor + (Number.parseInt(hue.slice(offset, offset + 2), 16) - floor) * strength).toString(16).padStart(2, '0')).join('')}`;
  const mediaPills = {
    neutral: { text: '#D6D6DC', surface: '#303037', top: '#48484F' },
    info: { text: '#4DA3FF', surface: '#07253D', top: '#1A384E' },
    positive: { text: '#00D000', surface: '#003300', top: '#2D4C25' },
    negative: { text: '#FF90AA', surface: '#481024', top: '#693146' },
    warning: { text: '#F1C40F', surface: '#F1C40F40', top: '#F1C40F66' },
  };
  const authored = `#${[1, 3, 5].map(offset => {
    const base = Number.parseInt(secondary.slice(offset, offset + 2), 16);
    const alpha = Number.parseInt(secondary.slice(7, 9), 16) / 255;
    const background = Number.parseInt(canvas.slice(offset, offset + 2), 16);
    const accent = Number.parseInt(document.colors.accent.slice(offset, offset + 2), 16);
    return Math.round((base * alpha + background * (1 - alpha)) * 0.9 + accent * 0.1)
      .toString(16).padStart(2, '0');
  }).join('')}`;
  const textRole = (fontSize: number, lineHeight: number, fontWeight: '400' | '500' | '600' | '700' = '400') => ({
    fontFamily: 'Helvetica Neue',
    fontSize: fontSize * document.textScale,
    lineHeight: lineHeight * document.textScale,
    fontWeight,
    _web: {
      fontFamily: '"Helvetica Neue", Helvetica, Arial, sans-serif',
      WebkitFontSmoothing: 'antialiased' as const,
    },
  });
  const theme = {
    colors: { ...document.colors },
    controls: {
      selected: lightSurface ? '#FFFFFFB8' : `${document.colors.text.slice(0, 7)}14`,
      surface: `${document.colors.text.slice(0, 7)}0D`,
      field: lightSurface ? '#FFFFFF80' : `${document.colors.text.slice(0, 7)}14`,
      // Dark hover lifts the 8% field to 20%, so a toolbar select visibly answers the pointer.
      hover: lightSurface ? '#FFFFFFE6' : `${document.colors.text.slice(0, 7)}33`,
      // A choice (list row, segment, option) answers the pointer one step below its selected fill, so hover never reads
      // as the selection; a hovered selected choice lifts a little further. Dark values keep muted ink at 4.5:1 on a pane.
      choiceHover: lightSurface ? '#FFFFFF66' : `${document.colors.text.slice(0, 7)}0D`,
      selectedHover: lightSurface ? '#FFFFFFD9' : `${document.colors.text.slice(0, 7)}1C`,
      outline: lightSurface ? '#00000040' : '#FFFFFF40',
      backdrop: 'blur(8px)',
      // The quiet role's hover wash: the text ink at low alpha, so it shows on light and dark pages alike.
      quiet: `${document.colors.text.slice(0, 7)}${lightSurface ? washAlpha.light : washAlpha.dark}`,
      // One height for every control that can share a row (buttons, selects, fields), so siblings align.
      // Buttons never fall below the 44 px hit target; compact only describes the dense search input.
      height: { regular: 36, compact: 32, touch: 44 },
    },
    shell: { navigation: document.colors.background, content: document.colors.surface, light: lightSurface,
      // WebKit's native-material composition needs a stronger light floor than
      // Chromium's body tint; matched composited reference captures set this alpha.
      windowTint: builtInPalette ? lightSurface ? '#FFFFFFBF' : '#00000061' : undefined,
      windowFilter: builtInPalette && lightSurface ? 'blur(8px) saturate(0.82) contrast(0.92) brightness(1.04)' : undefined,
      canvas },
    surfaces: { glass: lightSurface ? '#FFFFFF80' : '#82828233',
      card: lightSurface ? '#FFFFFF40' : `${document.colors.text.slice(0, 7)}04`, secondary, authored },
    // Light success keeps 4.5:1 on the light pane (#CACACB).
    feedback: { success: lightSurface ? '#1F5E14' : '#58C333' },
    source: { selection: `${document.colors.accent.slice(0, 7)}33` },
    pronunciation: { high: '#E8687B', low: '#4E86CA', strokeWidth: 2,
      pill: { high: '#FF4A64', low: '#3387FF' } },
    media: {
      background: '#000000',
      text: '#E8E8E8',
      // Secondary media copy keeps 4.5:1 on the light theme's overlay, where the page behind lifts the dense fill.
      muted: '#C2C2C2',
      closeIcon: '#FFFFFFB3',
      // Hover on media controls must read against their 0.125 rest fill. The light theme's overlay sits over a bright
      // page, so its wash stays weaker to keep the media ink at 4.5:1 under the overlay's top falloff.
      actionHover: lightSurface ? '#FFFFFF26' : '#FFFFFF42',
      // Known words drawn on media (subtitles, the Inspector title): 4.5:1 from black video to the light overlay.
      success: '#72D64F',
      chrome: '#1C1C1CE6',
      // Hovered chrome: lighter than its rest, still dense enough to keep labels at 4.5:1 over video.
      hoverChrome: '#505050F8',
      // Keep the dark-media luminance while preserving copy contrast over white
      // page pixels. The blur remains shared with media and source inspection.
      panel: '#212121EB',
      translucentPanel: '#3C3C3C80',
      // Translucent over bright pages: a denser tint keeps copy readable while
      // the blurred page still shows through.
      // Over any page, bright ones included, the blur needs this denser fill for secondary copy to stay at 4.5:1.
      denseTranslucentPanel: '#262626E6',
      backdrop: 'blur(20px) saturate(2)',
      border: '#505050',
      footer: '#FFFFFF08',
      badge: '#FFFFFF20',
      metadata: '#565656',
      pills: mediaPills,
      // An AI explanation says which part is which by colour: the ink outlines and names the card, the fill tints it.
      // The fills also darken, so the inks keep 4.5:1 with a white page behind the glass.
      explanation: {
        translation: { ink: '#5BA6F0', fill: '#0A223A80' },
        meaning: { ink: '#C792EA', fill: '#26123A80' },
        grammar: { ink: '#72D64F', fill: '#12300A80' },
      },
    },
    typography: {
      heading: textRole(20, 30, '600'),
      shellTitle: textRole(20, 30, '700'),
      navigation: textRole(16, 24),
      listTitle: textRole(16, 24, '600'),
      sourceTitle: textRole(16, 24, '500'),
      entryTitle: textRole(24, 36, '700'),
      section: textRole(18, 27, '600'),
      groupTitle: textRole(15.2, 23, '600'),
      sidebarTitle: textRole(14, 21, '600'),
      body: textRole(16, 24),
      caption: textRole(14, 21),
      detail: textRole(12, 17),
      inspectionTitle: textRole(32, 44),
      inspectionBody: textRole(20, 28),
      inspectionReading: textRole(18, 26),
      inspectionBodyRuby: { ...textRole(9, 9), letterSpacing: 0.45 * document.textScale },
      explanationHeading: { ...textRole(14, 20, '700'), letterSpacing: 0.4 * document.textScale, textTransform: 'uppercase' as const },
      explanationTranslation: { ...textRole(16, 24), fontStyle: 'italic' as const },
      reviewCue: textRole(40, 56),
      reviewExample: textRole(24, 36),
      reviewFocused: textRole(20, 30),
      // Tablet widths: the card holds the same hierarchy at a larger size.
      reviewCueTablet: textRole(56, 72),
      reviewExampleTablet: textRole(32, 46),
      reviewFocusedTablet: textRole(28, 40),
      gradeAction: textRole(20, 28, '700'),
      pronunciationPill: textRole(16, 28, '700'),
      dictionaryMeaning: textRole(20, 28),
      dictionaryReading: textRole(16, 24),
      // SubtitleWord.css: .45em reading, line-height 1, .05em spacing.
      subtitleRuby: { ...textRole(18, 18), letterSpacing: 0.9 * document.textScale },
      bodyRuby: { ...textRole(7.2, 7.2), letterSpacing: 0.36 * document.textScale },
      inspectionRuby: { ...textRole(14.4, 14.4), letterSpacing: 0.72 * document.textScale },
      mediaTitle: textRole(13, 20),
      subtitle: textRole(40, 64),
      action: textRole(16, 24, '500'),
      compactAction: textRole(14, 20, '500'),
      mediaAction: textRole(13, 20),
      subtitleOffset: textRole(24, 30),
      knowledgeAction: textRole(16, 22, '700'),
      compactPill: textRole(13, 18, '700'),
      badge: textRole(15, 20, '600'),
    },
    pills: {
      neutral: lightSurface ? { text: '#3A3B42', surface: '#E1E2E6', top: '#EFF0F3' }
        : mediaPills.neutral,
      info: lightSurface ? { text: '#176AC0', surface: '#DFF4FF', top: '#EDF8FF' }
        : mediaPills.info,
      negative: lightSurface ? { text: '#B4233F', surface: '#FCE4EA', top: '#FFF0F3' }
        : mediaPills.negative,
      positive: lightSurface ? { text: '#276A1C', surface: '#E3F4DC', top: '#EFF9EA' }
        : mediaPills.positive,
      // Warning is an opaque tint of its own hue, like the other tones, not the media pill's stronger translucent fill.
      warning: lightSurface ? { text: '#7A5B00', surface: tint(mediaPills.warning.text, 0.2, 255), top: tint(mediaPills.warning.text, 0.11, 255) }
        : { ...mediaPills.warning, surface: tint(mediaPills.warning.text, 0.2, 0), top: tint(mediaPills.warning.text, 0.3, 0) },
    },
    radius: document.radius,
    textScale: document.textScale,
    spacing: {
      tiny: 4 * document.spacingScale,
      small: 8 * document.spacingScale,
      compact: 12 * document.spacingScale,
      medium: 16 * document.spacingScale,
      comfortable: 20 * document.spacingScale,
      large: 24 * document.spacingScale,
      section: 32 * document.spacingScale,
    },
    scrim: '#00000066',
    // A dark inset alone vanishes on near-black fills, so dark themes add a faint inner rim.
    pressed: { filter: 'brightness(0.86)', shadow: lightSurface ? 'inset 0 2px 4px #00000066'
      : 'inset 0 2px 4px #000000CC, inset 0 0 0 1px #FFFFFF2E' },
  };
  return { ...theme, surfaceRoles: surfaceRoles(theme) };
}
export type ResolvedTheme = ReturnType<typeof resolveTheme>;

/** A surface's material: fill, outline, corner radius, elevation and backdrop, and how hover and selection change them.
 * Components request a role by name (`surface()` in `@mlearn/ui` primitives); none composes these values itself. */
export interface SurfaceMaterial {
  /** An alternate palette on the always-dark media stage. */
  readonly media?: Omit<SurfaceMaterial, 'media'>;
  readonly background: string;
  /** Web composites a translucent fill over `backdrop`; native has no backdrop blur and draws `background`. */
  readonly webBackground?: string;
  readonly border?: string;
  readonly radius?: number;
  /** A thicker bottom outline, for a raised cap. */
  readonly bottomWidth?: number;
  readonly shadow?: string;
  readonly backdrop?: string;
  /** Denser fills where content behind would show through: `dense` (web only) keeps the blur,
   * `opaque` hides what is behind on every platform. */
  readonly fills?: { readonly dense?: string; readonly opaque?: string };
  /** Docked surfaces draw their border only on the edges a layout gives them. */
  readonly edged?: true;
  /** Web: light from above, layered over the fill (the Inspector's glass). */
  readonly falloff?: string;
  readonly hover?: Partial<Pick<SurfaceMaterial, 'background' | 'border' | 'shadow'>>;
  readonly selected?: Partial<Pick<SurfaceMaterial, 'background' | 'border'>> & { readonly borderWidth?: number };
  /** A selected surface under the pointer, where the plain hover would fall below the selection. */
  readonly selectedHover?: Partial<Pick<SurfaceMaterial, 'background' | 'border' | 'shadow'>>;
}
export type SurfaceRole = keyof ReturnType<typeof surfaceRoles>;

interface BaseTheme {
  readonly colors: ThemeDocument['colors'];
  readonly controls: { readonly field: string; readonly hover: string; readonly selected: string; readonly outline: string;
    readonly quiet: string; readonly backdrop: string; readonly choiceHover: string; readonly selectedHover: string };
  readonly source: { readonly selection: string };
  readonly shell: { readonly light: boolean; readonly canvas: string; readonly windowTint?: string; readonly windowFilter?: string };
  readonly surfaces: { readonly glass: string; readonly card: string; readonly secondary: string; readonly authored: string };
  readonly media: { readonly chrome: string; readonly panel: string; readonly translucentPanel: string;
    readonly denseTranslucentPanel: string; readonly border: string; readonly backdrop: string; readonly background: string;
    readonly explanation: Readonly<Record<'translation' | 'meaning' | 'grammar', { readonly ink: string; readonly fill: string }>>;
    readonly badge: string; readonly footer: string; readonly actionHover: string; readonly hoverChrome: string; readonly metadata: string; readonly muted: string };
  readonly radius: number;
  readonly scrim: string;
  /** How a pressed control reads: darker and set into its surface, distinct from the lighter hover. */
  readonly pressed: { readonly filter: string; readonly shadow: string };
}

// One elevation per height: menus and small popovers float close, panels lift further.
const floating = '0 8px 24px #00000040';
const lifted = '0 18px 50px -10px #00000055';

function surfaceRoles(theme: BaseTheme) {
  const media = { webBackground: theme.media.translucentPanel, border: theme.media.border, backdrop: theme.media.backdrop,
    fills: { dense: theme.media.denseTranslucentPanel, opaque: theme.media.panel } };
  return {
    /** The translucent desktop window behind the app shell, where the platform composites one. */
    window: { background: theme.shell.windowTint ?? 'transparent', backdrop: theme.shell.windowFilter },
    /** Behind a source or a screen's content: the window canvas. */
    page: { background: theme.shell.canvas },
    /** Docked regions beside or around content: rails, side panels, sidebars. */
    pane: { background: theme.colors.background, border: theme.colors.border, edged: true },
    /** Docked headers, toolbars and column heads that sit on a pane or page. */
    bar: { background: theme.colors.surface, border: theme.colors.border, edged: true },
    /** A selectable or grouped item on a page: activity, source row, panel, source preview. Its corner is the 12 px previews keep. */
    card: { background: theme.surfaces.glass, border: theme.colors.border, radius: theme.radius + 4,
      fills: { opaque: theme.colors.surface }, hover: { background: theme.surfaces.secondary, border: theme.controls.outline, shadow: lifted },
      selected: { border: theme.colors.accent, borderWidth: 2 },
      // Under the pointer the selection keeps its outline and gains a halo.
      selectedHover: { border: theme.colors.accent, shadow: `0 0 0 3px ${theme.colors.accent.slice(0, 7)}59` } },
    /** A quiet grouping inside a card or pane: tiles, fact lists, previews, notices. */
    inset: { background: theme.surfaces.card, border: theme.colors.border, radius: theme.radius,
      media: { background: theme.media.footer, border: theme.media.border, radius: theme.radius } },
    /** Floats above its trigger on the content theme: menus, selects, dialogs. */
    raised: { background: theme.colors.surface, border: theme.colors.border, radius: theme.radius, shadow: floating,
      // Opened from a control over video or on the Inspector: dark in both themes, and what lies behind is blurred.
      media: { background: theme.media.panel, backdrop: theme.media.backdrop, border: theme.media.border, radius: theme.radius, shadow: floating } },
    /** A keyboard shortcut glyph: a small cap with a thicker bottom edge. */
    keycap: { background: theme.controls.field, border: theme.colors.border, radius: 4, bottomWidth: 2 },
    ...documentSurfaces,
    /** Media controls keep their contrast on the dark overlay even in a light theme. */
    control: { background: theme.controls.field, border: theme.colors.border, radius: theme.radius,
      media: { background: theme.media.badge, border: theme.media.border, radius: theme.radius,
        // The light overlay leaves the wash little room above the rest fill, so there the outline answers the pointer too.
        hover: { background: theme.media.actionHover, ...(theme.shell.light ? { border: theme.media.muted } : {}) }, selected: { background: theme.media.metadata } },
      hover: { background: theme.controls.hover }, selected: { background: theme.controls.selected } },
    /** One of several alternatives: list rows, segments, options. No fill at rest; hover stays below the selection. */
    choice: { background: 'transparent', radius: theme.radius,
      media: { background: 'transparent', radius: theme.radius,
        hover: { background: theme.media.actionHover }, selected: { background: theme.media.metadata } },
      hover: { background: theme.controls.choiceHover }, selected: { background: theme.controls.selected },
      selectedHover: { background: theme.controls.selectedHover } },
    /** An actionable word in running text: a quiet wash under the pointer, the selection tint while it is inspected. */
    word: { background: 'transparent', radius: theme.radius / 2,
      media: { background: 'transparent', radius: theme.radius / 2,
        hover: { background: theme.media.actionHover }, selected: { background: theme.source.selection } },
      hover: { background: theme.controls.quiet }, selected: { background: theme.source.selection } },
    /** The accent-tinted action: primary buttons and a selected secondary toggle. */
    accent: { background: `${theme.colors.accent.slice(0, 7)}1F`, border: theme.colors.accent,
      hover: { background: `${theme.colors.accent.slice(0, 7)}33` }, selected: { background: `${theme.colors.accent.slice(0, 7)}2E` },
      radius: theme.radius },
    /** A borderless control with no fill at rest; only hover and press give it a surface. */
    quiet: { background: 'transparent', radius: theme.radius, hover: { background: theme.controls.quiet } },
    /** A conversation message from someone else; its tail corner points at the sender. */
    message: { background: theme.surfaces.secondary, border: theme.colors.border, radius: theme.radius * 2 },
    /** The learner's own message. */
    authoredMessage: { background: theme.surfaces.authored, border: theme.colors.border, radius: theme.radius * 2 },
    /** Tinted state pills, readings and badges: the background is the floor under a package hue, light on a light
     * page and always dark on media; the shadow is the top sheen, and tone fills come from `theme.pills`. */
    pill: { background: theme.shell.light ? '#FFFFFF' : '#000000', radius: theme.radius, shadow: 'inset 0 1px 0 #FFFFFF0D',
      media: { background: '#000000', radius: theme.radius, shadow: 'inset 0 1px 0 #FFFFFF0D' } },
    /** Translucent media material for large panels over a source: the Inspector, media overlays. */
    overlay: { ...media, background: theme.media.panel, radius: theme.radius + 4, shadow: lifted,
      // A dimmed card over video becomes dense under the pointer or focus, so its text reads at 4.5:1 on any frame.
      hover: { background: theme.media.denseTranslucentPanel },
      falloff: 'linear-gradient(180deg, #FFFFFF14 0%, #FFFFFF05 40%, #FFFFFF00 70%)' },
    /** A docked bar inside an overlay panel, such as the Inspector's action footer. */
    overlayBar: { background: theme.media.footer, border: theme.media.border, edged: true },
    /** The parts of an AI explanation, each in its own colour, on the overlay. */
    translation: { background: theme.media.explanation.translation.fill, border: theme.media.explanation.translation.ink, radius: theme.radius },
    meaning: { background: theme.media.explanation.meaning.fill, border: theme.media.explanation.meaning.ink, radius: theme.radius },
    grammar: { background: theme.media.explanation.grammar.fill, border: theme.media.explanation.grammar.ink, radius: theme.radius },
    /** The same media material for small floating chrome: tooltips, popovers, counters, status chips. */
    popover: { ...media, background: theme.media.chrome,
      // Dense: a sentence with its Retry stands here over any film, a white one included.
      webBackground: theme.media.denseTranslucentPanel, radius: theme.radius / 2, shadow: floating,
      hover: { background: theme.media.hoverChrome } },
    /** Behind video and page images. */
    stage: { background: theme.media.background },
    /** Dims the page behind a modal. */
    scrim: { background: theme.scrim },
  } satisfies Record<string, SurfaceMaterial>;
}

/** Immediate editor feedback, not a second settings authority. Native validation runs on every save. */
export function parseThemePreview(source: string): ThemeDocument {
  if (source.length > 24_000) throw new Error('Theme document is too large.');
  const value: unknown = JSON.parse(source);
  if (!value || typeof value !== 'object') throw new Error('Expected a theme document.');
  const data = value as Record<string, unknown>;
  if (data.schemaVersion !== 1 || typeof data.id !== 'string' || !data.id || typeof data.name !== 'string' || !data.name) throw new Error('Theme requires schemaVersion 1, id and name.');
  if (!data.colors || typeof data.colors !== 'object') throw new Error('Theme colors are missing.');
  const colors = data.colors as Record<string, unknown>;
  for (const key of ['background', 'surface', 'text', 'muted', 'accent', 'onAccent', 'border']) {
    if (typeof colors[key] !== 'string' || !/^#[0-9a-f]{6}(?:[0-9a-f]{2})?$/i.test(colors[key])) throw new Error(`Invalid color: ${key}`);
  }
  if (typeof data.radius !== 'number' || !Number.isInteger(data.radius) || data.radius < 0 || data.radius > 48 || typeof data.textScale !== 'number' || data.textScale < 0.8 || data.textScale > 2) throw new Error('Unsupported radius or text scale.');
  if (data.spacingScale === undefined) data.spacingScale = 1;
  if (typeof data.spacingScale !== 'number' || !Number.isFinite(data.spacingScale) || data.spacingScale < 0.75 || data.spacingScale > 1.5) throw new Error('Theme spacing scale must be between 0.75 and 1.5.');
  if (data.extensions === undefined) data.extensions = {};
  if (!data.extensions || typeof data.extensions !== 'object' || Array.isArray(data.extensions)) throw new Error('Theme extensions must be an object.');
  return data as unknown as ThemeDocument;
}
