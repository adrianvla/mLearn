# mLearn design rubric

The design critic checks every UI change against this file. A screen passes only
with zero **blocking** findings. Tests, lint and "matches before" say nothing
about whether a screen is good; this rubric does.

## Authority

1. Maintainer-approved screenshots in `docs/product/screenshots/`.
2. This rubric.
3. Inference from 1 and 2.

Agent captures, earlier agent output and "before" images are never authority.
If an approved screenshot contradicts a request in a task prompt, the screenshot
wins; report the conflict instead of choosing silently.

## Principles

- **Paper and objects.** Things you read are paper: flat, quiet, typographic.
  Things you touch are objects: they have a surface, an edge, light from above,
  and they react to hover, press and focus. A reader must be able to tell which
  is which at a glance.
- **Tactile depth, not decoration** (neo-skeuomorphism, Raycast-like). Depth
  comes from a few physical cues: a 1px top highlight, a hairline edge, a soft
  shadow, recessed tracks, raised selected states. No textures, no imitation
  leather or paper, no gradients that don't model light.
- **Notion structure.** Calm, typographic hierarchy; generous but consistent
  spacing; content first, chrome second; one obvious thing to do.
- **Few words.** Labels are one or two words. Explanations live in tooltips
  (hover on desktop, long-press on mobile), not in the layout.
- **Colour means something.** Colour is reserved for meaning (knowledge state,
  pitch accent, part of speech, JLPT level, success/danger). Neutrals carry
  everything else.

## Reference grammar (from the approved screenshots)

- Helvetica-family text; near-black and dark-neutral surfaces; hairline borders.
- **Inspector:** dark glass panel with a soft light falloff; headword large; gloss
  directly under it; reading pill with pitch contour; semantic tags as small
  tinted pills (JLPT green, kana red, part of speech neutral); "Inspect" as quiet
  text; a stable footer of **labelled** actions (icon + word) on tinted fills
  whose colour matches their meaning (Known green, Flashcard blue, Explain blue).
- **Messenger:** chat list with raised selected row; segmented control with a
  raised selected segment; bubbles with hairline edges, the learner's own bubble
  warmly tinted; metadata quiet and small.
- **Settings:** sidebar with a raised selected row; sections introduced by a
  short accent bar; divided rows of title + one-line description on the left and
  the control on the right; controls are raised neutral fields.

## Checks

Severity: **B** = blocking, **M** = must fix soon, **N** = nit.

### Touchability
- B: every interactive element has a surface role (no bare glyph that does
  something). Quiet/ghost buttons still get a visible hover and press surface.
- B: hover, pressed, focus and disabled are all visibly distinct, and all come
  from `useInteractionState` + the surface roles.
- B: the focus ring shows for keyboard focus only (focus-visible), never stuck
  after a mouse click or tap.
- M: touch targets are at least 44px on narrow layouts.

### Hierarchy
- B: one primary action group per surface; everything else is visibly quieter.
- B: no two adjacent controls with different styles unless they differ in role.
- B: nothing covers the content the user is acting on (the inspected word, the
  line being read, the subtitle being looked up).
- M: the most important information is in the first visible screenful (peek
  states included); nothing important is cut off mid-line.

### Words
- B: no raw data or jargon in the UI: dictionary codes ("n.", "vs", JMdict
  strings), internal names, IDs, debug text. Use short human labels.
- M: no sentence where a word plus a tooltip would do; no duplicated text (the
  same gloss twice).
- M: primary actions keep their labels; icon-only is for secondary actions, and
  every icon-only action has a tooltip.

### Consistency
- B: one icon means one thing across the app (the robot is Messenger/AI; it is
  not Explain).
- M: same role, same radius, padding and type role everywhere; no one-off values.
- M: colour used only for meaning, from the theme; no new colours or shadows
  outside `packages/theme`.

### Layout
- M: desktop (1280) and narrow (390) both checked; nothing wraps into a second
  control panel; no miniature layouts on tablet.
- N: alignment to a shared grid; text baselines line up in rows.

## Critic procedure

1. Render the affected screens and the gallery at 1280 and 390, dark theme
   first, plus forced hover/pressed/focus/disabled states.
2. **Look at every image** (open the PNGs). Compare against the matching
   approved screenshot when one exists.
3. Report per screen: PASS or FAIL, then findings as
   `severity · check · what is wrong · where`. Quote nothing you did not see.
4. Any B finding sends the work back to the builder. Repeat up to 3 rounds,
   then mark BLOCKED with the remaining findings.
5. Only screens with zero B findings go to the maintainer's review.
6. When the critic and an approved screenshot disagree, the screenshot wins and
   the critic proposes a rubric change instead.

## Open findings (2026-12-20, Inspector after the UI pass)

- B: Explain, Copy and More are bare glyphs with no surface. (fixed 51242175, 02d05817)
- B: the footer lost its labels; the approved Inspector keeps labelled
  Known / Flashcard / Explain. (The prompt that removed them was wrong.) (fixed 02d05817)
- B: Explain uses the Messenger robot icon. (fixed fabec2b1)
- B: the focus ring stays on "Inspect" after a click. (fixed 893b4277)
- B: part of speech shown as "n." (fixed f565b6f3)
- M: Knowledge is an empty bordered box instead of showing the word's state. (fixed 02d05817)
