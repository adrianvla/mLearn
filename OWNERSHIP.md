# Ownership

One owner per concern. Consumers import from the owner; they never keep a
private copy. Layers and the rules that enforce them are in `AGENTS.md`
("Code ownership"). When a concern is missing here, add it with its owner
before building a second implementation.

| Concern | Owner | Consumers use | Enforced by |
|---|---|---|---|
| Interaction state (hover, press, focus, disabled; forced states for inspection) | `packages/ui/src/primitives/InteractionState.tsx` (`useInteractionState`, `InteractionStateOverride`) | `@mlearn/ui/interaction-state`; spread `handlers`, style from `state` | ESLint `mlearn/interaction-state` (zero tolerance) |
| Pointer versus touch layout; pointer controls' extended hit box | `packages/ui/src/primitives/PointerLayout.ts` (`pointerLayout`, `extendedHit`) | Button and TextField heights; never a local `Platform.OS === 'web' && wide` | ESLint `mlearn/no-platform-split` (ratchet) |
| Form factor (phone, tablet, desktop) and whether controls take the touch height | `packages/ui/src/primitives/FormFactor.ts` (`useFormFactor`, `useTouchLayout`) | Layout, Button, TextField, MediaOverlay and the app frame; feed `useTouchLayout()` to `pointerLayout`, never `useWindowDimensions().width < 720` | ESLint `mlearn/no-platform-split` (ratchet) |
| Slide-in motion (reduced motion respected, native driver) and the current-page semantics of a destination | `packages/ui/src/primitives/SlideIn.ts` (`useSlideIn`), `primitives/CurrentPage.ts` (`currentPage`) | ContextPanel slide-over; Workspace rail and switcher | ESLint `mlearn/no-platform-split` (ratchet) |
| Workspace frame: activity rail or switcher, and the context pane (docked, slide-over or anchored popup) | `packages/ui/src/Workspace.tsx` (`Workspace`, `useContextPane`); presentation in `ContextPanel` | `ActivityWorkspace` in `apps/client/src/features/navigation`; screens that own an inspected source register their pane region through it | Ownership by convention |
| Web-only backdrop layers (translucent material, scroll fades) | `packages/ui/src/primitives/BackdropLayer.tsx` (`BackdropLayer`) | AppShell, ContextPanel; never a local `Platform.OS === 'web' ? <View pointerEvents="none"> : null` | ESLint `mlearn/no-platform-split` (ratchet) |
| Hover hints | `packages/ui/src/primitives/Tooltip.tsx` (`useTooltip`) | Button's `tooltip`; components never position their own hint | Ownership by convention |
| Theme and tokens (colours, typography roles, spacing, radius, materials) | `packages/theme` (`resolveTheme`, `applyTheme`, built-in documents in `resources/themes`); Rust accepts and stores theme documents | `useUnistyles()` / `StyleSheet.create(theme => …)`; text roles via `@mlearn/ui/text` | ESLint `mlearn/no-color-literal` (ratchet) |
| Shadows and elevation | `packages/theme` once elevation tokens exist; until then `packages/ui/src/primitives` | A primitive or theme token, never a literal `boxShadow`/`shadow*`/`textShadow` | ESLint `mlearn/no-own-shadow` (ratchet) |
| Platform behaviour | Presentation: `packages/ui/src/primitives`. Native and desktop APIs (Tauri, Expo native, `mlearn-native`): `apps/client/src/host`, wired in by `apps/client/src/bootstrap` | Cross-platform components and features with no `Platform.OS` / `Platform.select` / platform-suffixed files | ESLint `mlearn/no-platform-split` (ratchet); dependency-cruiser `host-isolated`, `host-below-features`; policy lint (native APIs in host) |
| Storage and learner state | Rust: `crates/storage` (SQLite), commands in `crates/runtime`, contracts in `crates/core` (generated into `packages/contracts`) | `@mlearn/runtime-client`, injected by `apps/client/src/bootstrap/RuntimeProvider` | Policy lint (no app-side persistence); `npm run check:contracts` |
| Plugin SDK boundary | Guest ABI: `crates/language-sdk`. Host limits and policy (Wasmi fuel, memory, resources): `crates/language-host`. Install and invoke: `crates/runtime`. Packages: `language-plugins/<lang>` | Core reads plugin metadata and capabilities under neutral names; no language-specific code in core | Rust owner tests; `AGENTS.md` language rules |
| Layer boundaries | `.dependency-cruiser.cjs` | tokens → primitives → components → features → screens | dependency-cruiser (ratchet) |

## Ratchets

Recorded violations stay until fixed; anything new fails `npm run check:gallery`.

- ESLint: `eslint-suppressions.json`. After fixing, run
  `npx eslint <paths> --prune-suppressions` (paths as in `npm run lint:ui`);
  an unpruned fix also fails, so the file only shrinks.
- dependency-cruiser: `.dependency-cruiser-known-violations.json`. After fixing,
  regenerate with `npx depcruise <roots> --config .dependency-cruiser.cjs --baseline .dependency-cruiser-known-violations.json`
  (roots as in `npm run check:deps`) and check that only removals appear in the diff.
- The plan for clearing the design baselines is in `docs/implementation/ad-hoc-patterns.md`.
