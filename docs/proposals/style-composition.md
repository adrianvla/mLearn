# Style composition from capabilities

Status: **DEFAULT — review.** Proposed and implemented on `agent/style-composition`
for Button (and the Inspector, which draws every control through Button). The
maintainer decides whether the rest of `@mlearn/ui` follows.

## Problem

Every interactive component decides on its own what hover, press, focus and
disabled do to its style. Button had a five-entry style array
(`hovered && !blocked && styles.hover(...)`, `pressed && styles.pressed`, ...),
TextField, SourceRow, ActivityCard, SourcePreview and Layout's Panel each keep a
similar chain, and the focus ring and press scale are copied between them. The
rules ("a disabled control shows no hover", "focus wins over hover") live in
boolean expressions that differ slightly per file, and nothing fails when a new
interaction state is added: the gallery can force it, and every component
silently ignores it.

## Model

A component is composed from **capabilities**. Each capability owns one concern
and is a pure function:

```ts
(theme, state, options?) => { style, handlers? }
```

- `state` is `InteractionState` from `useInteractionState` (the hook stays the one
  owner of hover, press and focus events, and of the gallery's forced states).
- `style` is a plain style fragment, `_web` for web-only keys.
- `handlers` appear only when the capability owns events. Hooks own stateful
  events (`useInteractionState`, `useTooltip`'s pointer timer); the pure layer
  only chains them with the caller's handlers (`chainHandlers`).

Capabilities today (`packages/ui/src/primitives/Capability.ts` unless noted):

| Capability | Function | Owns style keys | Flags it reacts to |
|---|---|---|---|
| Surface role | `surfaceInteraction` (`Surface.ts`) | `backgroundColor`, `borderColor`, `_web.filter` | hovered |
| Motion | `pressMotion` | `transform` | pressed |
| Interaction feedback | `interactionFeedback` | `opacity`, `_web.outline*` | focused, disabled |
| Tooltip | `tooltipContent` (text); `useTooltip` (pointer events, rendering) | none | disabled |

The base material (fill, outline, radius, elevation of the role at rest) stays
with `surface()` / `pill()`; capabilities only layer what a state changes.

## Exhaustive states

`PerFlag<Style>` is `{ [Flag in keyof InteractionState]: Style | null }`. Every
capability spells out all flags, `null` where a flag changes nothing it owns:

```ts
byFlag<MotionStyle>(state, { hovered: null, pressed: { transform: [{ scale }] }, focused: null, disabled: null })
```

Adding a flag to `InteractionState` (for example `selected` or `dragged`) fails
to compile in every capability, in the flag precedence record and in the
gallery's State control until each decides what the flag means. Flags are not a
discriminated union because they combine (a control can be hovered and focused);
the record over flags is the exhaustive form that keeps combinations.

## Composition rules

`compose` requires a definite `surfaceInteraction(...).style` whenever
`interactionFeedback(...).style` is present. Their type-only markers survive
idle states where both return `{}`. A background colour, motion, or conditional
surface is not enough. `apps/ui-gallery/tests/composition.types.ts` checks
both accepted and rejected calls during `npm run typecheck`.

Icon-only Button variants always use the flat `control` role, including its
media palette on overlays. The `bare` role is for intentionally unpainted hit
areas such as inline text, not icon actions. `npm run check:gallery` checks
the role on the actual target, resetting inherited `--mlearn-surface` values
so a card cannot lend its role to an unstyled child.

1. **Shown state.** `shownState` applies cross-cutting masks once: a disabled
   control shows no hover and no focus ring. Pressed passes through (a forced
   inspection state may combine it with disabled).
2. **Flag precedence.** Within one capability, flags layer
   `hovered < pressed < focused < disabled`; a later flag wins a shared key.
3. **Capability order.** A component composes base material, then surface role,
   motion, interaction feedback (`compose(...)`): later fragments win, `_web`
   merges one level deep, as separate stylesheet entries would.
4. **Key ownership.** Capabilities own disjoint keys (table above), so their
   order cannot change a result; a unit test asserts disjointness in all 16
   flag combinations. A new capability that needs a key another owns extends
   that owner instead.
5. **Handlers.** Capability handlers run first, then the caller's handler of the
   same name with the event (`chainHandlers`).
6. **Unistyles.** Capability styles are composed inside the component's
   `StyleSheet.create` entry (Button: `styles.interaction(..., hovered, pressed,
   focused, disabled)`), so Unistyles still resolves `_web` and theme changes.
   Inline styles outside `StyleSheet.create` would drop `_web`.

## Comparison with Unistyles variants

Variants (`variants` groups inside a style, selected with `useVariants`) suit
**static, per-component axes**: Button's `variant`, `size` and `tone` are good
candidates, give typed props through `UnistylesVariants`, and resolve natively
without a JS function per render.

They fall short for interaction state:

- **Cross-cutting rules.** "Disabled masks hover" must be repeated as compound
  variants in each stylesheet; a capability states it once (`shownState`).
- **Reuse.** Variant groups live inside one stylesheet. The focus ring, press
  motion and role hover are needed by Button, TextField, SourceRow, ActivityCard,
  Panel and others; variants would copy them per component, which is today's
  defect.
- **Exhaustiveness.** A variant group may omit values ("no requirement to specify
  a false variant"), so a new state compiles and is silently ignored.
  `PerFlag` makes it a compile error.
- **Testing.** Variant styles are reachable only through a rendered stylesheet.
  Capabilities are plain functions tested in Node for every state
  (`tests/client/style-capabilities.test.ts`).

Recommendation: capabilities for interaction state and cross-component concerns;
variants remain acceptable for a component's own static axes. Both compose:
a variant-selected base, then capability layers.

## Migration and ratchet

1. Done here: Button and, through it, the Inspector; the gallery's State control
   is a record over `ForcedState`. No visual change (before/after captures of all
   Button gallery states in both themes and of the Inspector).
2. Next, one component per commit, comparing gallery forced states before and
   after: TextField (3 state chains), SourceRow, ActivityCard, SourcePreview,
   Layout's Panel (press scale 0.99 becomes `pressMotion(state, 0.99)`), and the
   host media player. The inventory on 2026-12-20 is 8 hand-rolled
   `hovered|pressed|focused && styles.*` chains in 6 files.
3. Ratchet: extend the ESLint `mlearn/interaction-state` rule to report a style
   array entry guarded by an interaction flag outside `packages/ui/src/primitives`,
   recorded in `eslint-suppressions.json` at the current count and pruned per
   migrated component, like the other design ratchets in `OWNERSHIP.md`.
4. Once every component composes capabilities, move press scale and the focus
   ring width/offset into theme tokens (`docs/implementation/ad-hoc-patterns.md`,
   step 1) so the capabilities read them from `theme`.
