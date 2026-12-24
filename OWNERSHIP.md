# Ownership

One owner per concern. Consumers import from the owner; they never keep a
private copy. Layers and the rules that enforce them are in `AGENTS.md`
("Code ownership"). When a concern is missing here, add it with its owner
before building a second implementation.

| Concern | Owner | Consumers use | Enforced by |
|---|---|---|---|
| Interaction state (hover, press, focus, disabled; forced states for inspection), and whether focus draws a ring (keyboard input only, never after a pointer or a scripted return: `showsFocusRing`) | `packages/ui/src/primitives/InteractionState.tsx` (`useInteractionState`, `InteractionStateOverride`) | `@mlearn/ui/interaction-state`; spread `handlers`, style from `state` | ESLint `mlearn/interaction-state` (zero tolerance) |
| Style composition: what a control's interaction state does to its style (focus ring, disabled fade, press motion, the surface role's hover layer, hover-hint text), the precedence of states, and how capability styles and handlers combine | `packages/ui/src/primitives/Capability.ts` (`byFlag`, `PerFlag`, `interactionFlags`, `shownState`, `compose`, `chainHandlers`, `interactionFeedback`, `pressMotion`, `tooltipContent`); the surface layer is `surfaceInteraction` in `Surface.ts`. Design: `docs/proposals/style-composition.md` | Components compose capability styles in one `StyleSheet.create` entry from `useInteractionState().state` and chain caller handlers with `chainHandlers`; never a local `hovered && styles.hover` chain. Migrated: Button (and the Inspector through it) | `tests/client/style-capabilities.test.ts`; `PerFlag` records fail to compile when a state is added |
| Pointer versus touch layout; pointer controls' extended hit box | `packages/ui/src/primitives/PointerLayout.ts` (`pointerLayout`, `extendedHit`) | Button and TextField heights; never a local `Platform.OS === 'web' && wide` | ESLint `mlearn/no-platform-split` (ratchet) |
| Web-only backdrop layers (translucent material, scroll fades) | `packages/ui/src/primitives/BackdropLayer.tsx` (`BackdropLayer`) | AppShell, ContextPanel; never a local `Platform.OS === 'web' ? <View pointerEvents="none"> : null` | ESLint `mlearn/no-platform-split` (ratchet) |
| Hover hints, and why a switched-off control is off (hover, or a touch) | `packages/ui/src/primitives/Tooltip.tsx` (`useTooltip`; `HintLayer` draws them over an open Dialog or Inspector) | Button's `tooltip`, and the `accessibilityHint` of a disabled Button; components never position their own hint | `tests/web/watch-recovery.spec.ts` |
| Text and typography rendering (text roles, tone, alignment, the subtitle text-on-media shadow, and which roles are drawn on media: `textOnMedia`) | `packages/ui/src/primitives/Text.tsx` (`Text`) | `@mlearn/ui/text`; components import `./primitives/Text`; nothing outside it applies `fontFamily`/`fontSize`/`lineHeight`/`fontWeight` | Policy lint (feature typography only through shared text roles; native `Text` only inside `@mlearn/ui`); dependency-cruiser `primitives-below-components` |
| Theme and tokens (colours, typography roles, spacing, radius, materials) | `packages/theme` (`resolveTheme`, `applyTheme`, built-in documents in `resources/themes`); Rust accepts and stores theme documents | `useUnistyles()` / `StyleSheet.create(theme => …)`; text roles via `@mlearn/ui/text` | ESLint `mlearn/no-color-literal` (ratchet) |
| Surface materials (fill, outline, corner radius, elevation, backdrop blur, and their hover/selected states) | Roles: `packages/theme` (`surfaceRoles`: `window`, `page`, `pane`, `bar`, `card`, `inset`, `raised`, `keycap`, `control`, `choice`, `word`, `accent`, `quiet`, `message`, `authoredMessage`, `pill`, `overlay`, `overlayBar`, `popover`, `stage`, `scrim`). Applied by `packages/ui/src/primitives/Surface.ts` (`surface`, `surfaceState`, `inlineSurface`, `divider`, `pill`, `indicator`, `shape`, `fadeInto`, `fadeFrom`) | `@mlearn/ui/surface`: request a role, never compose background/border/radius/blur; pass `theme.surfaceRoles.<role>` values to renderers that take colours. All roles side by side in the UI gallery | ESLint `mlearn/no-own-surface` (ratchet) |
| Shadows and elevation | The surface roles above (`shadow` on `card` hover, `raised`, `overlay`, `popover`, `pill`) | `surface()`; never a literal `boxShadow`/`shadow*`/`textShadow` | ESLint `mlearn/no-own-shadow` (ratchet) |
| Platform behaviour | Presentation: `packages/ui/src/primitives`. Native and desktop APIs (Tauri, Expo native, `mlearn-native`): `apps/client/src/host`, wired in by `apps/client/src/bootstrap` | Cross-platform components and features with no `Platform.OS` / `Platform.select` / platform-suffixed files | ESLint `mlearn/no-platform-split` (ratchet); dependency-cruiser `host-isolated`, `host-below-features`; policy lint (native APIs in host) |
| Management tab bar (Home, Plan, Knowledge, Material): platform tab bar on iOS/Android, header navigation on web and desktop | `apps/client/src/host`: `tabBar{,.native}.ts` (`nativeTabBar`) decides the split, `ManagementTabs{,.native}.tsx` draws it; wired in by `apps/client/src/bootstrap/Navigation.tsx` and `bootstrap/tabBar.ts` | `app/(management)/_layout.tsx`; `ActivityNavigation` reads `nativeTabBar` to leave peers to the native bar; never a local `Platform.OS` check for tabs | ESLint `mlearn/no-platform-split` (ratchet); dependency-cruiser `host-isolated` |
| Storage and learner state | Rust: `crates/storage` (SQLite), commands in `crates/runtime`, contracts in `crates/core` (generated into `packages/contracts`) | `@mlearn/runtime-client`, injected by `apps/client/src/bootstrap/RuntimeProvider` | Policy lint (no app-side persistence); `npm run check:contracts` |
| What was in front of the learner (texts in view, look-ups, replays, and the readings and meanings shown with them) | `apps/client/src/features/meeting` (`useMeetings`, scene builders); Rust works out what the help gave away in `crates/runtime/src/meet.rs` | Watch, Reader, Messenger and Knowledge say what is in view and what was opened; no screen builds or sends a meeting itself | `tests/client/meeting-recorder.test.ts`; `crates/runtime/src/meet.rs` |
| Plugin SDK boundary | Guest ABI: `crates/language-sdk`. Host limits and policy (Wasmi fuel, memory, resources): `crates/language-host`. Install and invoke: `crates/runtime`. Packages: `language-plugins/<lang>` | Core reads plugin metadata and capabilities under neutral names; no language-specific code in core | Rust owner tests; `AGENTS.md` language rules |
| Legible ink: hex parsing, blending, WCAG contrast and the 4.5:1 floor that moves a colour toward a neutral until it reads | `packages/ui/src/primitives/Contrast.ts` (`legibleOn`, `contrast`, `mix`, `parseHex`) | `wordColor`; a package hue's pill ink, `hueInk` in `Surface.ts`; never a private luminance formula | `tests/client/word-color.test.ts`, `tests/client/badge-contrast.test.ts` (rendered pixels) |
| Annotated word states: hover wash and the inspected mark (a word is marked while a panel holds its anchor's `subscribe`, which ContextPanel does exactly while it shows that word) | `packages/ui/src/InlineWordElement.web.tsx` and `InlineWordControl.native.tsx`, material from the `word` role via `wordMaterial` (theme) + `wordSurface` (`primitives/DocumentSurface.ts`, theme-free) / `surfaceState` | Features pass the word's anchor (with `subscribe`) on to the Inspector, and a document renderer without a theme registry gets `wordMaterial` in its display values; never a local inspected flag or highlight | `tests/client/inline-word-states.test.ts` |
| Annotated word colour (package layers blended by weight, Knowledge fade, and a 4.5:1 floor against the surface the word is drawn on) | `packages/ui/src/wordColor.ts` (`wordColor`) | Inline and document word renderers in `@mlearn/ui`; callers pass the word's surface, never a colour of their own | `tests/client/word-color.test.ts` |
| Level ink (one colour per level for stars and digit, readable on the page behind the word) | `packages/ui/src/wordColor.ts` (`levelInk`), from the colours in `packages/theme/src/document.ts` (`levelColors`) | `LevelStars` on web and native; callers pass `page`, never a colour | `tests/client/level-stars.test.ts` (rendered pixels) |
| Short labels for grammatical categories (part of speech) | `apps/client/src/features/inspector/partOfSpeech.ts` (`shortPartOfSpeech`, a neutral table expanding dictionary abbreviations to plain words; unknown labels pass through as the package supplied them) | The Inspector and any feature showing a sense's category, through the Inspector's public `index`; never a second table | Ownership by convention |
| Layer boundaries | `.dependency-cruiser.cjs` | tokens → primitives → components → features → screens | dependency-cruiser (ratchet) |

## Ratchets

`packages/ui/src/primitives/Surface.ts` emits `--mlearn-surface` with web
materials via `primitives/DocumentSurface.ts`, which also applies the static
`@mlearn/theme/document` roles (`bare`, `readingCover`) to isolated DOM targets.
`tools/checks/ui-gallery.mjs` verifies rendered interactive targets and visible
icon controls. `Button.styles.ts` selects `control` for all icon-only actions;
quiet icons (`mediaSelect`, the Inspector's More menu, and `quiet`, header
actions and a dialog's close) ask `surface` for `rest: 'quiet'`, which the check
accepts only with that marker. The check also fails a card that renders
nothing, unless its fixture declares `empty` with the reason.

Recorded violations stay until fixed; anything new fails `npm run check:gallery`.

- ESLint: `eslint-suppressions.json`. After fixing, run
  `npx eslint <paths> --prune-suppressions` (paths as in `npm run lint:ui`);
  an unpruned fix also fails, so the file only shrinks.
- dependency-cruiser: `.dependency-cruiser-known-violations.json`. After fixing,
  regenerate with `npx depcruise <roots> --config .dependency-cruiser.cjs --baseline .dependency-cruiser-known-violations.json`
  (roots as in `npm run check:deps`) and check that only removals appear in the diff.
- The plan for clearing the design baselines is in `docs/implementation/ad-hoc-patterns.md`.
