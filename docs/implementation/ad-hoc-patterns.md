# Design foundation: deferred to the polish phase

The ratchets in `npm run check:gallery` stop new ad-hoc styling and platform
branches; the violations recorded on 2026-12-15 stay until this plan clears them.
No fixes or visual changes were made when the baselines were recorded.

## Plan

1. **Tokens.** Add to `packages/theme`: elevation (popover, raised card, tooltip,
   magnifier), inset highlight, focus ring, text-on-media shadow, the dark floor
   and scrim tints now written as literals, and the level-star palette as package
   or theme data. Popover shadow (`0 8px 24px #00000040`, copied in Menu, Select,
   ContextPanel) and the accent focus ring (ActivityCard, SourceRow, SourcePreview,
   TextField) are the first two.
2. **Material type.** One theme type per surface material (glass, solid, card,
   popover, media panel): background, border, backdrop and elevation together,
   consumed by Panel, ContextPanel, Menu, Select, Dialog, Tooltip, MediaOverlay.
3. **Platform.** Move `Platform.OS`/`Platform.select` branches out of shared
   components and features into primitives (presentation) or host adapters
   (native APIs); platform-suffixed UI files become primitives.
4. **Migration.** Per component: take the tokens or primitive, prune the baseline
   in the same commit (`OWNERSHIP.md`, "Ratchets"), and compare it in the UI gallery
   under both themes, all surfaces and forced states before and after.

## Recorded violations

ESLint baseline `eslint-suppressions.json`: mlearn/no-platform-split 75, mlearn/no-color-literal 28, mlearn/no-own-shadow 20.
dependency-cruiser baseline: 1 (primitives-below-components: packages/ui/src/primitives/Tooltip.tsx -> packages/ui/src/Text.tsx).

### Colour literals outside the theme: 28 in 13 files (`mlearn/no-color-literal`)

- packages/ui/src/LevelStars.types.ts (8)
- packages/ui/src/SourceImage.tsx (5)
- apps/ui-gallery/fixtures/documentDisplay.ts (3)
- packages/ui/src/Badge.tsx (2)
- packages/ui/src/ContextPanel.tsx (2)
- apps/client/src/features/reader/ImageCanvas.tsx (1)
- apps/client/src/host/MediaPlayer.web.tsx (1)
- apps/ui-gallery/fixtures/DocumentFigure.gallery.tsx (1)
- packages/ui/src/ActivityCard.tsx (1)
- packages/ui/src/Button.styles.ts (1)
- packages/ui/src/Menu.tsx (1)
- packages/ui/src/primitives/Tooltip.tsx (1)
- packages/ui/src/Select.tsx (1)

### Own shadows: 20 in 11 files (`mlearn/no-own-shadow`)

- packages/ui/src/InlineWordControl.native.tsx (6)
- packages/ui/src/Text.tsx (3)
- packages/ui/src/ContextPanel.tsx (2)
- packages/ui/src/SourceImage.tsx (2)
- packages/ui/src/ActivityCard.tsx (1)
- packages/ui/src/Badge.tsx (1)
- packages/ui/src/Button.styles.ts (1)
- packages/ui/src/InlineWordControl.web.tsx (1)
- packages/ui/src/LevelStars.web.tsx (1)
- packages/ui/src/Menu.tsx (1)
- packages/ui/src/Select.tsx (1)

### Platform branches and platform-suffixed files outside primitives/host: 75 in 32 files (`mlearn/no-platform-split`)

- apps/client/src/features/watch/WatchScreen.tsx (10)
- packages/ui/src/Dialog.tsx (9)
- apps/client/src/features/messenger/MessengerScreen.tsx (6)
- packages/ui/src/Button.tsx (4)
- packages/ui/src/ContextPanel.tsx (4)
- packages/ui/src/MediaOverlay.tsx (4)
- apps/client/src/features/material/MaterialEditor.tsx (3)
- packages/ui/src/ActivityCard.tsx (3)
- packages/ui/src/Layout.tsx (3)
- packages/ui/src/Menu.tsx (3)
- packages/ui/src/TextField.tsx (3)
- packages/ui/src/Select.tsx (2)
- packages/ui/src/SourcePreview.tsx (2)
- apps/client/src/features/annotated-text/AnnotatedText.tsx (1)
- apps/client/src/features/collection/CollectionFilters.tsx (1)
- apps/client/src/features/knowledge/KnowledgeScreen.tsx (1)
- apps/client/src/features/material/AttachmentPlayer.tsx (1)
- apps/client/src/features/material/CaptureList.tsx (1)
- apps/client/src/features/material/MaterialScreen.tsx (1)
- apps/client/src/features/reader/useSourceAnchor.ts (1)
- apps/client/src/features/review/useReviewKeys.web.ts (1)
- packages/ui/src/Button.styles.ts (1)
- packages/ui/src/DictionaryCard.tsx (1)
- packages/ui/src/InlineWordControl.native.tsx (1)
- packages/ui/src/InlineWordControl.web.tsx (1)
- packages/ui/src/InlineWordElement.web.tsx (1)
- packages/ui/src/LevelStars.native.tsx (1)
- packages/ui/src/LevelStars.web.tsx (1)
- packages/ui/src/scrollFocus.ts (1)
- packages/ui/src/SourceRow.tsx (1)
- packages/ui/src/Text.tsx (1)
- packages/ui/src/TextFieldAccessory.ios.tsx (1)

