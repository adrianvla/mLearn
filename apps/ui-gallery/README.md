# UI gallery

Every component exported from `@mlearn/ui`, rendered in generated variants on
the product's own theme path. Expo Router app for web, iOS and Android.

```sh
npm run dev:gallery                      # web, http://localhost:8081
npm run ios -w @mlearn/ui-gallery        # development build (not Expo Go)
npm run android -w @mlearn/ui-gallery
npm run check:gallery                    # CI: lint:ui and check:deps ratchets, then render every export in Chromium
```

- **Discovery**: `src/catalog.ts` walks `packages/ui/src` with `require.context`
  and keeps the modules listed in the package's `exports` map. Nothing is registered by hand.
- **Props**: `scripts/extract-props.mjs` (ts-morph) writes `src/generated/props.json`
  and keeps watching while the dev script runs. Union-literal and boolean props become
  axes of a cartesian product, capped at 24 per component; required props get typed placeholders.
- **Fixtures** (optional): `fixtures/<ComponentName>.gallery.tsx` default-exports a
  `GalleryFixture` (`props`, `axes`, `omit`, `variants`, `cap`, `height`, `render`).
- **Toggles**: theme, surface level 0-2 (canvas, navigation, content), text scale, and a
  forced interaction state through `InteractionStateOverride` from `@mlearn/ui/interaction-state`.
- A component that throws shows a red "Needs fixture" card with the error.
- `mlearn/interaction-state` (ESLint, `tools/eslint/`) rejects hover/press/focus handlers that set
  component state outside `packages/ui/src/primitives`; use `useInteractionState` so the gallery can force it.
