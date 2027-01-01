# mLearn visual specification — reference parity

## Current correction — edited-reference fidelity

The 21 edited images are the design authority. Current v3 compositions,
functional tests and the agent-authored briefs below cannot authorize their
own appearance. Use legacy runtime only when the edited packet and source
cannot resolve a decision. Extrapolate unpictured states from the edited
hierarchy, density and materials while preserving real capabilities.

Layout: Reader has compact source-specific chrome, an independently scrolling
preview rail and the source viewport as its dominant region. Each preview is
one navigation target containing genuine source text or an image thumbnail;
it does not repeat the preview inside a separate Read button. Image pages may
show their authoritative page number; text blocks must not invent a global
EPUB page count. Thumbnails retain their actual aspect ratio, and short text
excerpts do not imitate full-page rectangles. Search, contents and secondary
preferences are quiet icon actions. The leading group follows the approved
sidebar -> Home -> source order. Desktop image fit, spread, direction and
first-page controls belong in the top chrome; image interaction/recognition
controls belong in the compact bottom strip, not a settings form between the
learner and the source. At narrower widths the bottom strip scrolls
horizontally and the title/essential toolbar retain at most two rows.
Existing document anchors, source return, cancellation and
saved positions remain unchanged.

Layout: contextual Inspector leads with the headword, selected source form
when different, meaning, package pronunciation/metadata, dictionary alternatives
and senses. The header's Inspect action discloses relationships and provenance
above the senses, where they are in view at once however many senses there are.
Knowledge, Capture and Explain retain the stable footer, followed by one More
menu for saved Material, editing and source actions. Routine actions never
require opening Inspect first. At phone widths the three primary actions keep
their labels and 44px targets on one row; decorative icons yield space.
Disclosure rows keep the label leading and the expand/collapse control trailing.
Their pills resolve against the dark media surface even when the surrounding
application uses a light theme. Existing content surfaces retain their own
palette. The shared ContextPanel and Button boundaries carry these choices
to every real Inspector caller. On light content, ContextPanel and its attached
popover use the existing readable dark media backing; the weaker translucent
video material cannot carry lexical captions over a bright conversation.

Layout: source readings and difficulty markers stay attached to their word.
Automatic markers in compact vocabulary headings respect the available row;
prose retains its neighboring-word clearance. A collapsed marker preserves
the selected package rank as a count beside its star.

Vocabulary headwords use the existing 16px semibold list-title role, with
secondary meaning alongside them. The approved Watch sidebar establishes
that hierarchy; `UnknownWordsSidebar.css` at reference `39c83e89` confirms
the medium-size/semibold mechanism. Ruby and pitch-contour text share the
word's semantic role rather than forcing ordinary body weight.

Layout: shared search fields keep the compact desktop input height while
providing a 44px input target below the shared 720px touch-layout breakpoint.
The field retains its palette, type role, focus/input behavior and parent
scroll owner. Knowledge, Material, Messenger and Settings receive the change
through TextField rather than feature-local sizing.

Layout: Home source continuations prioritize their actual title, language and
available progress. A small source-type icon must not sit in an empty framed
thumbnail. Document/video entry uses compact actions rather than tall empty
preview tiles when no source pixels exist. The shared SourceRow owns this
treatment for both document and video history.

Layout: Review leads with readable recall choices in a balanced two-column
group. Expanded capability adjustment keeps the same worded All actions above
its detailed rows; keyboard chord codes do not replace action labels.
Existing exception grades, Untested, Worked out and keyboard behavior remain.

Layout: Word Sync leads with language and skill, followed by a visible scope
summary and Start. Optional text/filter/limit edits live under Which words.
Selection and uncertain admission retain that exact summary; progress copy
appears only while work is running. Your own questions lead with the saved cue and
answer, then Show the questions or Practise; Practice stays above the preview list.
Setup back navigation occupies the leading toolbar position, with Home in the
existing destinations menu. Assessment and contract metadata are secondary.

Copy: composition and controls carry the interaction. Keep text for necessary
data, decisions, constraints and recovery; remove repeated headings, control
instructions, routine success narration and duplicated metadata. Technical
records belong in their relevant detail view. A dialog description is optional,
not a required paragraph. Empty Home exposes its package action directly;
star-display choices describe their effect without explanatory prose.

Colored linguistic labels retain their package hue on an opaque dark tint
with lightened ink. The shared Badge owns this material on both content and
media surfaces; raw package colors are metadata, not certified text contrast.
Neutral and reading badges retain their existing roles.

Layout: Knowledge grid entries use the existing entry-title role, centered
inside a full-tile inspection target. Pronunciation and difficulty remain
attached to the word rather than expanding to the tile width. Selection is a
separate sibling control. The bounded collection and AppShell scroll owner
remain unchanged; long entries wrap within their tile.

Layout: selection keeps the count, Done and primary bulk action beside the
collection. Selection actions owns matching, clear, refresh and saved scopes;
saved scopes open a focused dialog. The same menu owns secondary bulk operations.
Errors and retry controls remain beside the operation. Phone language scope
belongs with collection controls, leaving the activity header and destinations
menu on one row.

## Active correction — maintainer rejection of a726010

The maintainer rejected the sidebar-and-recents workspace introduced by
`a726010`. The Home and shared-navigation interpretation below was authored by
the agent; it was not approval to replace the intended composition. It is
retained as evidence of the design mistake, not as the target for further work.

Correct the underlying compositions against actual approved references and
the corresponding isolated running reference application. Inspect unreferenced
states in the real UI. Preserve legitimate functional improvements and native
authorities. Passing tests and this document do not grant visual acceptance.

## Rejected reconstruction brief — November 5, 2026

The current task reconstructs the whole implemented experience around the
learner's activity, attention and continuity. Older layout notes below are
historical evidence, not a requirement to preserve their compositions.
Authority is the edited images, then compatible decisions in the available
live legacy application, then inference. Inferred designs are candidates,
not maintainer approval. The local legacy source is `39c83e89`; its package
still identifies itself as 2.9.11, so it is not independently established as
the requested v2.10 reference.

### Experience and hierarchy

- Home is a place to return to work. Actual recent reading and watching
  comes before new-source actions. Do not manufacture progress or empty
  preview rectangles. Opening another source is one deliberate action.
- Knowledge and Material are two views of the learner's collection, with
  stable navigation between them. Search and the collection itself lead.
  Sorting, display options, compound filters and bulk actions remain
  available in the collection context rather than defining the page.
- Review is a focused learning activity. Its entrance makes continuing a
  saved session and starting due Review understandable. Word Sync and
  deliberate Practice keep their distinct purpose and existing authorities.
  The encounter and response lead during a session; session management is
  secondary. Do not expose implementation vocabulary as the main explanation.
- Conversation remains a familiar chat list, conversation and composer.
  People, thread creation, provider setup and execution inspection belong
  beside the relevant conversation task. Empty states offer a real next
  action instead of requiring the learner to assemble a workflow.
- Reader and Watch keep compact activity chrome and give the source the
  largest uninterrupted area. Source navigation, transcript, vocabulary,
  display preferences and diagnostics appear where they are useful.
  Inspector remains contextual and preserves the exact source on dismissal.
- Settings uses named sections and divided setting rows. Routine appearance
  and package setup lead; developer execution information stays in Runtime.
  Explain consequences for the learner before storage or protocol details.

### Reference grammar and shared owners

The inspected references establish Helvetica-family application text, compact
neutral controls, distinct content and chrome, selected navigation surfaces,
quiet secondary actions, independently scrolling optional panels, linguistic
color only where it conveys meaning, and contextual glass inspection with a
stable footer. Keep those choices in the existing theme and semantic controls.
Do not add a second style, a promotional dashboard or route-specific CSS.

`packages/ui` owns control semantics and presentation. The feature navigation
owner owns destinations and active state, without owning domain data.
`AppShell` owns safe areas, desktop sidebar and compact navigation geometry.
Feature owners compose content for their activity. Existing management tabs
retain drafts and list position; media and inference lifetimes do not move
into those tabs. Rust continues to own all persisted state and decisions.

Layout: Home, Knowledge, Material and the Review entrance share a stable
desktop navigation rail and a compact horizontally scrolling navigation row
on phones. The main header contains identity and the immediate action; the
body contains work. Compact navigation must not wrap into a second control
panel. Reader, Watch and active Review keep their activity-specific chrome.
Settings and Messenger retain their reference-specific sidebars.

Layout: Home uses real recent source rows as its primary content, grouped by
reading and watching, with compact open actions. With no sources it presents
an intentional source-opening state, not empty media placeholders. Review,
Conversation, Knowledge, Material and Settings remain directly reachable.

Layout: collections use a clear heading, language scope, search and creation
action, then results. Related display controls are grouped and advanced tools
are disclosed deliberately. Selection mode adds the existing bounded actions
without replacing the collection or losing query, page or focus state.
Collection search retains its existing 220-point field width as a minimum,
bounded by the container; adjacent actions and language scope wrap instead of
squeezing the native input to its leading icon.

Layout: Material authoring gives phrase and meaning priority, arranges related
fields together at desktop widths, and keeps Save and recovery discoverable.
The existing single draft, staged media, dirty Save/Discard/Cancel, window
navigation and exact origin restoration remain authoritative.

### Verification ledger

Baseline source is `2528134d`. Before captures are retained in
`.mlearn/experience-20261105/before/`. All 21 approved images were directly
inspected. Current baseline shortcomings include duplicate Home entry points,
large empty previews, collection controls preceding results, mobile header
crowding, bare Review setup, and implementation-oriented explanatory copy.
Those are open findings, not declarations that the redesign is already done.

Every implementation increment requires actual desktop and narrow rendering
before another visual pass. Final evidence must enumerate all implemented
activities and meaningful states, retain native integration limits, and
exercise real content, writes, recovery and continuity. Shared component
reuse, a green test suite and source review do not substitute for that proof.

The active work is the [visual-parity rewrite](docs/implementation/VISUAL-PARITY.md), authorized 2026-10-20. The previous version of this document described a v3 presentation the maintainer rejected. Its preset colors, numeric font choices, Home arrangement, titlebar and media controls are historical implementation details, not an approved design.

## Authority

Edited images in `docs/product/screenshots/` are exact visual targets for their depicted states. For existing surfaces without an edited target, inspect the corresponding isolated running `../mlearn-ts` screen, its real revision/theme/state and supporting CSS. It is now the secondary visual reference, not a mandate to copy its architectural debt. Edited images win any conflict. No new Image Gen concepts, generic dashboard, invented branding or subjective reinterpretation is requested.

This supersedes the older blanket refusal to use an unpictured legacy layout and the interpretation that Home may stay generic while `visual_pending`. Missing final maintainer acceptance remains honest; it is not permission to preserve a rejected design or stop repairing it.

## Reconstruct, do not retouch

Replace the rejected v3 theme/presets, component geometry and actual screen compositions as needed. Preserve the portable application/runtime boundaries, accessibility and existing real capabilities. Do not retain Quartz/Slate's appearance merely to minimize changes; preserve custom theme data and implement a deliberate built-in migration rather than wiping profiles.

Before coding the visual layer, derive from actual references:

- Window chrome, shell/navigation, container geometry and density at known logical sizes.
- Content and control font families/fallbacks, weight, size, line-height and wrapping.
- Icons, button/pill/field/disclosure anatomy and hover/focus/selected/disabled states.
- Materials, exact reference colors, opacity, blur, shadows and borders over matched backdrops.
- Scrolling, source clearance, caption/player composition and narrow/large-text behavior.

Record measured choices with their reference/state in the existing design/verification ledger. Do not invent fresh numeric values and then treat this document as their approval. A screenshot records appearance, not proof of working domain behavior; exercise real actions separately.

## Ownership

Semantic theme roles feed accessible shared primitives and meaningful feature compositions. Reuse working APIs, replace insufficient ones and migrate their callers. Application features may own layout, but do not reproduce a private control implementation or font system. Specialized native/window/source adaptation stays narrow. Avoid both monolithic screens and one-component-per-element wrappers.

There is one reference-derived visual system, not selectable interface styles.
Integrate the maintainer-selected reference presentation without a style name;
ignore the other reference style variants. The legacy Interface style setting, its
persisted preference, parallel component implementations and selector
compatibility machinery are excluded. Approved translucency/material effects
belong to the shared v3 component system. Quartz/Dark Quartz and custom themes
remain separate palette/theme choices, not interface-style modes.

The first-class consumers are all existing Home, Settings/package-management, Watch/transcript and Inspector states, not a showcase screen. Home and Watch chrome must visibly match their references; improving internal reuse without changing rejected output fails the task.

## Evidence

Layout: Word Sync reuses the existing Review shell, encounter, response capture,
rating, saved-session and recovery controls. Its purpose remains Word Sync in
both the active encounter and recent-session list, rather than ordinary Review
or Word Practice. Setup uses installed package metadata, the shared Select
for the ability, bounded TextField and CollectionFilters; Rust chooses the words
without data. Selected words and answers are not previewed before admission.
The primary setup action starts Word Sync; reading priorities are package and
ability, exact scope and bound, then pending/empty/error feedback. Claims do
not remove a word without data. Self-report and actually validated responses keep
their existing distinct interpretation. No extra design system, progress score,
renderer-owned learner store or automatic due substitution is introduced.
Required states include unsupported package/direction, unavailable catalog,
cancelled selection, empty scope, uncertain start receipt, restart and Undo.
The real native-core Word Sync test captures the pre-edit Review composition
and then both built-in themes at desktop1080/narrow390.

Layout: frozen Knowledge selection Practice extends the existing selection
toolbar with a package-declared capability selector and an explicit start
action. The native selection remains the scope; filters do not become another
renderer-owned queue. Pending/error/exact-retry feedback stays in that toolbar.
Review uses its existing shared shell and session controls, identifies the
frozen collection purpose, and offers End Practice without labeling unvisited
targets complete. Existing Row wrapping and AppShell scrolling own both widths.
The new flow requires real native-core render and recovery evidence before its
unit can be checkpointed.

Layout: Inspector Knowledge keeps its existing bounded ContextPanel popover.
Show history and package-supported Practice share a wrapping Row rather
than adding a hidden vertical action. While Practice admission is pending or
has an uncertain receipt, the same popover shows that capability's progress or
error and exact-command retry/dismiss controls instead of the claim form.
ContextPanel retains scroll, header and footer ownership. Existing shared
Button, Row and media Text roles own geometry and states; no panel-height or
theme override is introduced. Before captures are the eight
`inspector-practice-*.png` files in
`.mlearn/m11/inspector-practice-72cf03c5-20261101/selector-repair/results/`.
They show desktop action/progress/recovery below the visible popover area.

Layout: Material authoring moves into the existing shared dialog, using the
reference editor's measured768px desktop bound and the shared narrow inset,
header, close control and independently scrolling body. Compact Previous,
current-selection and Next controls remain inside the modal, along with the
existing Home/Knowledge exits. The underlying collection is not replaced or
remounted. MaterialEditor retains the single draft, staged-media and exact-write
recovery owner above dialog visibility; item changes and dismissal request
Save / Discard / Cancel from that owner. Pending writes cannot discard it.
Heading focus, Tab to Close and exact originating-context/focus restoration
remain required. Do not force-mount hidden native dialog Content or introduce
a new store, modal implementation or navigation architecture.
Primary action: save the current Material. Reading order: current item and
switching controls, authored fields, then save/recovery feedback. Required
content and existing Material/source/proposal actions remain. This is a bounded
composition migration, not a new theme or a wider UI redesign.
Long selected labels remain single-line in the shared select button while the
accessible value stays complete. The switcher container yields its width to the
adjacent Previous/Next controls rather than wrapping a long title into a form
section. The actual390px capture and keyboard-switch scenario pass; native
rendering remains a separate gate.

Layout: direct Watch entry without an available runtime uses the same AppShell
header/body composition as unavailable Review and Messenger. Home is the only
action; the header identifies Watch, and the body exposes the host's actual
unavailability reason as an alert. Existing shell, Row, Button and Text roles own
spacing, theme, typography, wrapping and scrolling. No media workspace, opening
indicator or retry action is mounted when opening cannot begin. Before captures
are `unavailable-watch-red-results/` in the current orchestration root, at
1080/390 pixels, showing the false permanent "Opening source..." state.

Layout: unavailable Reader uses that same recovery composition, with Reader as
the header identity, Home as the sole action and the real host reason in the
body. AppShell owns theme, safe-area clearance and scroll bounds instead of the
old feature-local fallback View. Before captures are `unavailable-reader-*.png`
in `unavailable-watch-resume-results/`, at1080/390 pixels; the subsequent
`unavailable-reader-red-results/` reproduces the missing heading. Empty source
entry and available document/image workspaces keep their existing owners.

Layout: Home, Knowledge and Material retain their existing shared compositions
inside one lazy management tab navigator with no additional visible tab bar.
The existing navigation controls switch those routes instead of constructing
replacement collection screens. The root Stack still owns Reader, Watch,
Review, Messenger and Settings; preserving management views must not retain
activity media or inference work under a new tab lifetime. Query drafts,
collection controls, paging and editor input remain presentation state in their
existing screens, not a new store or saved-setting authority. The primary action,
content hierarchy, materials, typography and scroll owners stay with those
screens. Before captures are the four navigation PNGs from exact `32f9b18`,
foundation 40849011822, showing searches cleared after a route switch.

Layout: Knowledge evidence stays inside Inspector's bounded body scroll owner.
The source-anchored header and shared footer remain in place; evidence replaces
the dictionary body, not a second modal, sidebar or independent scrolling list.
Back to entry restores the selected capability's claim controls. Primary action:
inspect an attempt's details. Reading priorities are the native projection,
the basis and limits of that projection, then newest-first observations.
Required content: explicit claim, assessed self-report, prediction availability,
aggregation rule, claim-history limits, active/undone state, original conditions,
grade, time, material/question/package/source provenance, and bounded paging with
stop/retry/refresh. No confidence score, external-validation claim or fabricated
claim timeline is added.

Layout: Watch source overlays use the existing bounded media overlay row,
with live dictionary cards taking remaining width and synchronization at the
trailing edge even when those cards are closed. At compact widths the same
owners stack, with synchronization right-aligned above the cards. The player,
caption scroll owner and sidebar scroll owner are unchanged. The edited
`watch-subtitles-sync-non-hovered-live-word-translator.png` establishes the
wide trailing placement; the current standalone row incorrectly defaulted to
start alignment. Do not add a spacer control or independently positioned copy.
The synchronization glyph uses the reference's effective20px shared icon-button
size: `Button.css:357–362` has greater specificity than SubtitleSync's nominal
30px SVG rule. Preserve the existing40px desktop button and native44px touch
targets; the glyph never owns hit geometry. The SVG path and muted opacity
already match and do not need a second icon implementation.
MediaOverlay owns synchronization's 10px body inset and 10px control gap,
using the existing semantic spacing values; vertical inset stays 5px. Its
controls slot keeps any error/retry feedback below the wrapping control row.
The leading close disclosure expands the panel leftward without moving the
source-anchored previous/offset/next controls. This matches both approved
idle and hovered states; trailing close chrome must not shift a focused cue
control. Dictionary-card overlays retain their existing leading dismissal.
The synchronization header follows actual PanelHeader.css: a 1px transparent
divider while hidden, then a 50px header with a 40px close and 5px leading
inset. Native touch uses a 54px header around its unchanged 44px target.
Padding belongs to the body, so both disclosure states keep cue controls fixed.
Synchronization dismissal uses the shared `dismiss` button, not the value/cue
role's fixed secondary ink. SubtitleSync.css specifies a 70% white close glyph
and Dark Quartz's 15% white intense hover surface. These belong to the shared
media palette; cue controls reuse that hover while retaining secondary ink.

When the desktop Transcript/Vocabulary sidebar is open, the same synchronization
control set moves into Dialog's floating slot, inside its modal/focus scope.
It must not remain an inaccessible source overlay or acquire a parallel copy.
MediaOverlay uses the shared opaque media panel over a light sidebar so the
large offset remains readable; source-backed translucency stays unchanged.
Closing playback options returns to its actual offset or toolbar opener through
live view refs. Dismissing the widget returns to the sidebar header Close action
or source synchronization trigger, without closing the parent sidebar.

Layout: desktop media/sidebar - keep source playback and inspection usable beside
the 320px pane -> bounded sidebar, measured from reference
`UnknownWordsSidebar.css` and `video.css`; scroll owners: the sidebar body and
`subtitle-window`, independently. A full-window pointer/focus trap is not a
desktop sidebar. Ordinary web and native dialogs retain their modal behavior.
 Watch sidebars keep one nonmodal content owner when the viewport changes:
the compact frame may cover the source, but must not remount pending capture
receipts merely because the pane changes shape.
 Reader's Page words retains its existing modal child workflow when opened
 from Reader appearance; geometry alone does not select modal behavior.
 The desktop sidebar title and its short count/description form one column,
 with the dismissal action beside that column, as in the reference
 `unknown-words-sidebar-title-col`. Dialog owns this hierarchy and the shared
 sidebarTitle/detail roles; Watch supplies the real bounded result count.
 Keep the existing mode selector and source operations available while their
 remaining placement is compared separately.
 Vocabulary cards use the shared neutral pill for exclusion and saved/context
 actions, followed by the info capture pill, matching the reference's action
 hierarchy without copying its Anki or learner-state semantics. CaptureList
 owns this treatment for both Watch and Reader. Its batch action sits at the
 trailing edge above the cards; wide sidebar dismissal uses the reference
 downward chevron while retaining the existing Close action and focus return.
 The approved Watch reference has distinct header, list canvas and card
 materials (sampled solid RGB regions: 40/40/40, 26/26/26 and 47/47/47).
 The native candidate incorrectly uses its surface color for both header and
 canvas. Use the existing surface/background/tile roles, not a route palette:
 Dialog owns the full-width pane and body inset; CaptureList groups its
 caller-supplied controls with batch actions above a full-width divider and
 the reference's 32px list separation. Both Watch and Reader supply their
 existing controls without moving capture state or command ownership.
 Panel's tile look places its existing tint over the surface role rather
 than directly over whichever canvas happens to contain it. This preserves
 the measured card fill when the sidebar canvas darkens, including native
 rendering, while retaining custom-theme color/alpha values. Compact cards
 use the reference's 12px inset through the shared compact spacing token.
 The player Transcript action opens a shared action menu containing Transcript
 and Vocabulary, replacing the unpictured selector inside the pane. This is
 the agent's reference-based default after the placement question timed out,
 not maintainer approval. Menu owns trigger/focus/keyboard/touch semantics
 through the pinned RN Primitives menu; feature code supplies the two actions.
 Panel's tile look places its existing tint over the surface role rather
 than directly over whichever canvas happens to contain it. This preserves
 the measured card fill when the sidebar canvas darkens, including native
 rendering, while retaining custom-theme color/alpha values. Compact cards
 use the reference's 12px inset through the shared compact spacing token.
Source playback/context inspection remains the primary activity; sidebar
search, navigation, capture, exclusion and practice remain real secondary
actions. Preserve selectors, pending/error recovery and close/focus return.

Transcript source navigation retains the player's actual paused position before
its first cue jump. Reopening the same source's pane exposes Return to playback
position beside search/navigation, using the same shared compact secondary
Button and wrapping Row. The pane body remains its scroll owner at desktop and
narrow widths; no floating player control or second saved-position owner is
added. Return preserves the query, subtitle offset and playback rate. Pending
cue navigation disables Return; unavailable playback leaves explicit recovery
beside the initiating action rather than recording a successful jump.

Match viewport, scale, theme, data, media time and state. Compare full windows and individual UI regions using 1:1 side-by-side and overlay/difference inspection, then exercise the real interactions. A numerical match dominated by the video background is not evidence of matched chrome. Do not mask UI differences, rebaseline to v3 or substitute generated/staged UI.

Unimplemented capabilities or missing trustworthy reference states stay explicitly incomplete; no fake actions/data. Preserve responsive and native touch/keyboard behavior and the repaired native performance. Do not confuse accessibility containment, code review or successful builds with visual conformity.

Update this file during implementation with actual reference-derived component contracts, replacing hypotheses with evidence. Completion follows VISUAL-PARITY's separate visual, structural, functional and performance gates; only the maintainer grants acceptance.

## Material collection, 2026-10-28

Collection filters use the same disclosure/editor on Knowledge and Material.
Primary action within the editor: Apply filters. Native membership/counts are
the result, not renderer evaluation. Preserve nested Match all/Match any groups,
per-group/condition Not, removal and explicit Clear; search and current
source/exclusion controls remain conjunctive outside the draft expression.
Package metadata owns scope, level, item-kind and ability choices.
Recent native video/document records own source labels, with an explicit
recent-source limit. Material collection language is separate from creation
language; all-language saved content remains the default and remains readable
without a catalog. Changing collection language clears incompatible conditions.
Layout: compound filter editor - nested Boolean conditions in bounded shell
controls -> wrapping rows with neutral group indentation; scroll owner:
AppShell header (compact), results remain in app-shell-content. Do not port
legacy token parsing/evaluation into React or use raw feature-local controls.
The collapsed Filters action is an intrinsic-width, right-aligned disclosure
with the shared chevron and expanded semantics, not a filled full-width action
bar. Its expanded editor retains full available width in both collections.
The pre-filter Material captures are the baseline; expanded desktop/narrow
capture and actual native predicate/count checks are required before another
visible change.

Layout: Material - compare authored items without nested list panels ->
AppShell scroll-body shell with an intrinsic wrapping card grid; scroll owner:
app-shell-content. The isolated running reference is
`windows/flashcards/App.tsx` at `1ab95600bee97017635afe538af4e890e0cded3a`.
Its populated captures show 280 px minimum tracks, 16 px gaps and 24 px grid
and card insets. At 1100 px its 220 px sidebar leaves two 408 px cards.
At 390 px it has one 334 px card after padding and scrollbar. Preserve the
single-column intent, not its clipped narrow bulk controls. Do not introduce
nested vertical scrolling or stretch a lone final card across empty columns.
Pending, failure and preparation feedback occupies a status region only while
present; an empty status wrapper must not reserve another inter-section gap
between selection controls and the grid. Keep the same body scroll owner.

Primary action: Add Material. Priorities: phrase and reading, meaning/context,
then edit and source-return actions. Required content: native exact count,
search, order, excluded/source filters, creation language, page navigation,
refresh, editor, pending/error/retry and source return. Shared controls retain
accessible labels and native touch targets. Use Panel's spacious material,
entryTitle/caption/body Text roles and semantic spacing; feature code owns only
the grid and wrapping geometry. Do not copy unsupported legacy speech, Sync,
Generate or Suggested actions, or infer Knowledge status from authored data.
The existing functional native-backed desktop/narrow captures are the before
set; the populated reference images are `reference-material-filled-*-dark.png`
in the current M10 execution evidence root. Native compositor material parity
is not established by the transparent reference CDP canvas.

## Knowledge collection, 2026-10-28

Shared collection selection controls retain the native frozen handle, not a
renderer copy of selected membership. Primary action in selection mode: select
the intended scope before applying a bulk change. Priorities: exact selected
count and package, current row membership, then recovery/release controls.
Required content: select current filtered set, individual toggles, explicit
clear, lost-receipt retry, retained selections, and pending/error feedback.
Keep selection controls collapsed during ordinary browsing; no automatic
selection or mutation occurs on navigation. Filter/order/page changes must not
replace a frozen selection. Native jobs pin their selection until results clear.
Layout: Knowledge and Material selection - keep scope beside the current
results without enlarging the compact fixed header -> existing wrapping Row
within app-shell-content; scroll owner: app-shell-content. Shared Button owns
toggle, checked/pressed, keyboard, hover and touch semantics; Select owns
retained-handle recovery. Do not add feature-local checkbox or clickable DOM.
The fresh selection-before-material/knowledge captures at1100/390 widths in
the current execution root are the before set. Actual native membership,
refresh, restart and lost-receipt behavior must be exercised after integration.

Bulk changes reuse this same selected handle. Primary action in the confirmation
dialog: apply the named change to its frozen count. Addition states the package
default-sense/source-free behavior; distinct creation is explicit. Editing
replaces one chosen authored field, with empty replacement deliberate. Exclusion
does not change Knowledge; removal warns that authored content is deleted while
learner evidence and admitted Review work remain. Cancel is a separate action,
never an Enter default for removal. Retained jobs expose real progress, per-item
labels/outcomes, bounded pages, cancellation, explicit retry and result release.
No automatic restart/resume or fake progress. Results and errors remain beside
their operation. Layout: bulk controls/results - bounded recovery beside the
initiating selection -> shared wrapping Rows and Dialog, not a new full-height
pane; scroll owner: app-shell-content, with Dialog owning its own modal body.

## Material proposal review, 2026-10-28

Primary action: accept the reviewed proposal; while authored fields are dirty,
save those edits before acceptance. Priorities: phrase and source grounding,
editable authored content, then explicit acceptance/rejection and native job
status. Required content: phrase, reading, meaning, context, notes, examples,
original source reference, replacement revision, generation progress/errors,
partial results, cancellation, exact retry, retained job/proposal recovery,
bounded paging, source Return and saved Material access. Pending proposals and
generated text are not learner evidence or committed Material.

Reuse the existing Material editor's fields/source/sense composition as one
controlled MaterialFields owner. Keep unsubmitted input in the editor; Rust
retains proposals, identities, generation and admission. Shared TextField,
Button, Text, Badge, Row, Panel and Dialog own all control/material behavior.
Do not add an alternate palette, promotional descriptions, generated metrics,
automatic acceptance or a second inference/settings owner.
Layout: Material text editing - preserve existing field order and source
reference -> existing stack in the Material editor; scroll owner:
app-shell-content. No new nested vertical scroller or screen-local control skin.
Layout: proposal review - bounded recovery and one inspected proposal -> shared
Dialog list/detail composition; scroll owner: Dialog's body, with the underlying
AppShell body inactive while modal. Preserve source order, focus restoration and
single-column wrapping at narrow widths rather than a parallel full-height pane.
The four `generation-ui-before-*` native-backed grid/editor captures at1100/390
widths are the pre-edit set. The normal editor and the new proposal consumer must
both render and pass their interaction checks after sharing the field owner.

## Knowledge collection layout

Layout: Knowledge - compare bounded lexical results beneath stable search and
navigation -> the existing AppShell scroll-body shell; scroll owner:
app-shell-content. Keep the header out of the result scroll, avoid nested
vertical lists, and stack row columns below700px rather than overflowing.

The isolated reference at `1ab95600bee97017635afe538af4e890e0cded3a`,
`windows/wordDbEditor/App.tsx` and `WordDbEditorLayout.css`, supplies the dense
list anatomy: word, translation, level, Knowledge, with12px vertical and16px
horizontal row insets. Use shared body/caption roles, controls and theme
materials, not feature-local clickable elements. The captured reference is
`reference-knowledge-default.png` in the M10 execution evidence root.

Primary action: inspect an entry. Priorities: lexical identity, meaning, then
the package's level memberships and authoritative capability projections.
Search, package selection, native sort and bounded page navigation remain
controls; empty, preparation, unavailable and retry states stay beside them.
Do not add progress metrics, fabricated source locations or unsupported study
controls. Source-free inspection reuses Inspector with no SourceAnchor, and
capture preserves that absence instead of inventing a source.

## Messenger composition, 2026-10-24

### Home activity composition

The current isolated reference at `1ab95600bee97017635afe538af4e890e0cded3a`
places Read, Watch and Messenger across the first activity row, with review
below. Its `WelcomeFeatureCard.css` uses the existing 16px inset, 40px icon tile,
18px title and shared surfaces; `welcome.css` retains the 950/550px breakpoints.
Home must present the now-implemented Reader, Messenger and Review as real
activities rather than leaving only Watch/Reader cards and header shortcuts.
Keep Material, Settings and package management reachable. Do not copy absent
Learning Plan/Statistics/Evaluate backends or fabricate a learning-progress
summary. Existing source/document resume, import, cancellation and error actions
remain real controls. Shared ActivityTile owns the icon/header anatomy,
row fill, main action, hover look and whole-tile keyboard focus.
Its web main action is a sibling stretched button, never a parent of preview
buttons. React Native Web Views create stacking contexts, so the independent
content region, not a deeply nested button, must rise above that action.
Native uses a separate44px header action instead of a sibling overlay that
could cover descendant touch targets. No feature-local Pressable or parallel
Button variant is needed. AppShell remains the bounded scroll owner.
Narrow layouts stack these same
activities and preserve keyboard/touch access to their entry points.

Window-only native captures flatten vibrancy and are layout evidence, not proof
of a canvas/material mismatch. Native AXFocused is false on the reference too;
do not diagnose a v3 focus defect from that flag. Use composited matched native
captures for the material gate before changing shared theme or host behavior.

Layout: Settings header - keep the Home action clear of wrapping description
text -> the existing AppShell header with an in-flow action and a shrinking
title/description column; scroll owner: app-shell-header. The action must reserve
its width instead of absolutely covering the description. Keep shared typography,
spacing and controls; neither a fixed description height nor clipped copy is a
responsive repair.

Recent documents and media share SourceRow: one full continuation target with
the actual reference's 10px inset, 12px gap, 140x72px fallback media region,
16px medium title, 12px metadata and 6px shared progress track. The measured
reference parent uses two columns above800px, one below; the media region
narrows to72px at650px and56px high below600px, where the percentage is hidden.
The `sourceTitle` shared Text role owns its500 weight. Native progress is shown
only from actual position/duration; documents without an authoritative total
show unknown progress, not a fabricated percentage. Preserve native ordering
within document/media groups: current bounded projections expose no common
last-opened timestamp, so do not invent dates or a mixed-recency order.

The reference's main Read action opens its empty Reader screen; import controls
belong there, not in tall Home card footers. `ReaderWelcomeCard.css` supplies the
600px maximum, 24px inset/title and centered wrapping action group. Empty
Reader/Watch share SourceEntryScreen; existing previews still resume their exact
source. Shared `sourcePreview` owns the rectangular Home preview control,
`entryTitle` owns its destination's heading, and Panel owns the spacious inset.
Keep native traffic-light/safe-area clearance and scrolling in the entry layout.
Mobile exposes only its supported picker actions; no nominal dropzone/folder
capability is fabricated.

The new entry's black source canvas exposed a real light-theme contrast failure:
glass white backing yielded 3.66:1 muted copy. Shared Panel's solid material
option and a theme-surface header keep palette copy on its corresponding
backing. The full entry Axe scan now passes in both Reader and Watch; this
contrast repair is not a final reference-material acceptance claim.
SourceEntryScreen and Home drops share the same source-import lifecycle owner,
with current-session guards, cancellation and staged release. An unavailable
explicit package remains unselected until the user chooses a replacement.
Errors and cancellation stay beside the initiating action; contextual
Material/Review source routes bypass the empty entry.

The approved `messenger-home.png` is 2424x1744 at 2x. Its roughly 300 logical
pixel rail, 64px current-conversation header, 20px main inset and bottom composer
are separate from the scrolling message history. The header's trailing
ellipsis owns secondary conversation actions. Provider configuration, developer
Runtime Inspector, history search and Thread discard remain real reachable
actions there; they must not become permanently stacked toolbars above the
messages. History search expands only when requested. Shared Dialog, Button,
TextField and Select own these controls and their focus/portal behavior.

The rail rows require actual bounded native latest-message/date projections,
not invented previews or a renderer history scan. A contact without a picture
shows the neutral people icon, never unrelated artwork. Chats/Contacts selection follows the
reference's filled segmented region rather than independent outlined buttons.
These contracts require fresh matched captures; their documentation is not a
visual-parity pass.

`ChatBubble.css:64–80` uses the secondary translucent surface for received
content and a 10% accent mixture for authored content, not source-selection
highlight. Shared theme surfaces own this material. The native projection
composites the accent against the actual canvas consistently on all hosts.
The reference has 8px vertical/12px horizontal bubble padding, 16px ordinary
corners and a 4px lower speaker-side corner. Composer backing uses the shared
glass material (`ConversationAgent.css:313–321`), not the darker field-on-black
result. These are presentation roles, not new user theme settings.

`RoomSidebar.css` gives rows 8px vertical padding and a 4px copy gap,
with a borderless secondary surface for selection. The row's title, purpose,
actual latest text and date are distinct slots. Shared Button's navigation-row
anatomy owns them; `listTitle` owns the 16px semibold title. Shared segmented
selection uses one secondary backing, 4px inset and equal-width selected
segments, retaining native 44px touch targets and compact desktop controls.

Native keyboard geometry remains owned by React Native's avoiding view. The
shared UI boundary resolves Unistyles values before handing it styles; direct
shadow-node binding must not overwrite its transient height/flex/padding.
Android native evidence reproduced a correct 577.9px keyboard layout being
reset to 914.3px while the avoiding state still held a 336.4px inset. The
shared boundary prevents that reset. Safe-area padding belongs to the outer
screen, separately from the keyboard workspace. Messenger and shared Dialog
consume this same adaptation; do not compensate with route-specific keyboard
heights or native window-policy changes.

When the conversation rail collapses on macOS, its header still reserves the
host's existing `windowControlsWidth`, like Reader and Watch. Native evidence
at 420px showed the Back hit target overlapping the minimize control; visibility
alone did not protect navigation. The shared host boundary supplies clearance,
not a new screen-specific platform check. Mobile and ordinary browser hosts
report zero and retain their existing header inset.

## Reader source flow, 2026-10-22

Source search uses one compact Search action beside Contents, with the same
icon-only treatment at narrow widths. Its shared Dialog owns one scrolling
body; the source canvas stays inactive while it is open. Shared TextField,
Button, Row and Text own query, result actions and status, with no local control
skin. Results preserve literal source context and native page/byte coordinates.
Search scope explicitly distinguishes canonical text from already recognized
pages; missing recognition is unavailable coverage, not an empty match.
Search results remain bounded and resumable. Opening a hit preserves the
original reading position for an explicit Return action when search reopens.
The `reader-search-before` captures at1100/390 in the current M10 evidence root
are the pre-edit set; toolbar containment and actual source navigation must be
checked after integration.

The approved Reader images establish a compact stationary control rail, a
separately scrolling source navigator, the large source canvas and a compact
position footer. Existing shared controls own their materials and interaction
states. Parser fidelity details remain accessible without becoming a permanent
multiline toolbar. Source text retains the user's accepted document font and
spacing; it does not acquire a separate application theme.

Layout: Reader - one stationary, non-wrapping toolbar retains Home, the source
title, previous/next navigation, Contents and View options. At compact widths
the actions keep accessible names with icon-only shared Buttons. Image fit and
page layout appear inline only with sufficient toolbar width; lower-priority
image and document controls remain available in View options. This follows
v2 ReaderNav's fit/layout priority without copying its DOM-moving machinery.
The body and source navigator own their existing scroll regions. The position
footer uses one compact row without extra vertical padding; native controls
retain their shared touch targets and safe-area inset. Errors retain explicit
recovery alongside their affected region rather than disappearing in overflow.

`DocumentCanvas` is the single scrolling content owner on desktop and inside
the native Expo DOM boundary. Original blocks progress on the canvas's logical
block axis with a 24px content gap and may not shrink into one another.
Horizontal passages wrap to the available source width; vertical passages
retain their intrinsic column width and bounded reading height. Mixed authored
writing directions must not overlap or place an image under a neighboring
passage. CSS ruby in the shared inline owner retains original source leaves for
UTF-8 position measurement. A rendered page/column is never source identity.

## Review shared roles, 2026-10-22

### Captured task responses, 2026-11-01

Primary action before capture: Check response. Information priority is the
native cue, the learner's raw input or declared choices, then capture/recovery
status. After capture, Reveal becomes available; after Reveal, existing
retrospective ratings retain their original bulk and granular interactions.
Validator outcomes are displayed separately from those retrospective ratings.
Required content: package-declared response form, immutable captured input,
validation Stop, native acknowledgement/recovery, Reveal, actual result,
attribution/limitations, scaffolds and existing session/source controls.
Self-report tasks retain the existing Reveal flow. No answer, feedback or
validator rule is disclosed on the question side.

Layout: Review response - keep cue and input in one bounded reading column ->
existing content-limiter with stacked shared controls; scroll owner:
app-shell-content. Preserve the existing500px workspace and300px minimum cue
face, with shared TextField and wrapping selected Buttons after the cue.
Do not add another scroll container, a second card/palette or a separate
session/write owner. The real-native typed question at1080/390 is the before
set; captures are required before changing its rendered source. Typed input,
choice selection, capture-pending/Stop, captured, revealed and recoverable error
states require fresh desktop/narrow inspection. Source-only reference geometry
does not establish rendered or native visual conformity.

M04 has no approved Review screenshot. Its secondary reference is
`/Users/adrian/dev/mlearn-ts` revision
`1788f9c74dc73dd884b687ec80d9550c3ebf6c6b`, not a sibling of the private
implementation checkout. `FlashcardDisplay.css` centers a 500px card and gives
the visible face a 300px minimum. The supplied M04 reference contract specifies
40px ordinary cues, 24px examples and 20px focused cues; shared Text roles
`reviewCue`, `reviewExample` and `reviewFocused` own these dimensions and scale
with the learner's text preference. In these roles `Text` keeps every word inside
its place: one that is too wide takes the next smaller step of the same scale
(56, 40, 32, 24, 20px), and only at the last does it break, with a hyphen where the
platform knows the rules of its language. `RatingMatrix.css` uses 8px gaps and delegates
all interactive state to Button; native actions retain 44px targets.

`Button.css:156-164` supplies Struggled's warning treatment: yellow
`rgba(241,196,15,.25)` surface and `.4` border/hover, with `--color-warning`
foreground (`#f1c40f` in `styles/index.css:30`, `#7a5b00` in light
`themes/quartz.css:10`). This belongs to shared Button tone `warning`, not
feature-local button styles. Review rendering and responsive interaction proof
remain pending; these role definitions alone do not establish visual acceptance.

Review capability labels use the shared Badge `label` variant with content tone:
the existing control surface and content foreground follow the active theme.
Linguistic labels over source media take the media tone from the surface they stand on. This keeps
light Review labels legible without changing Inspector/Watch metadata materials
or introducing a feature-local pill. Material's explicit listening selection is
a shared selected Button beside each actual audio attachment; editing the phrase
clears that selection before another durable save.

## Letter shapes, 2026-12-26

Every text of a language that is learned is drawn in the letter shapes of that language, on every
surface and also where an English sentence quotes it. Size, weight and colour stay those of the text
role. Nothing on the screen says so, with one exception: a device that has no font for the language,
or cannot tell, or could not read the language of the text, says it in one muted line beside the text
("On this device, some characters may have the shapes of another language."), because the learner
would otherwise learn a wrong shape. The line also stands at the mix-up question, where letters that
look alike are compared. Home and the list of conversations say it once for the whole screen, not
beside each title. Settings, which only shows the names of languages, does not say it, except for the
notes from Anki: there the examples that are open say it once, also if nobody said yet which language
they are in. A page image
keeps its own print, and nothing is said about it while the app draws nothing over it or beside it.
The letters in a drawn picture of a book (SVG) are no print: they have the shapes of the language the book
is read in, unless the picture names its own.

## What mLearn believes about the learner, 2026-12-26

- **Review** goes on until the learner presses End Review or nothing is left to ask. The end is one line:
  "You ended Review.", "There is nothing more to review right now." or "The words that didn’t stick come again another day."
  There are no due dates and no counts of waiting cards.
- **What is asked** stands in one muted line at the top of the card ("Meaning · Reading"), before Reveal and after it,
  where no answer can move it. A task with an answer field says it itself, so there the line waits for Reveal.
- **The mix-up question** stands on the card that was missed, which keeps its answer, where the ratings stood: up to four guesses in
  the ratings' grid with the keys 1 to 4, one field for anything else, and Skip on Esc.
- **A state says why when it is asked.** The state label stays beside the word and has no shape of a control. Pointed at,
  tapped or reached with the keyboard it shows one line over the entry, and nothing else moves:
  "You'd know it about 9 in 10 times: you had it right 3 days ago". The last answer and its age carry it; the
  misses are named only where they explain a low chance. If it can lie anywhere, the line says that it is hard to say.
- **Progress** starts with how words stay a week after a right answer, because that is the one number of the
  report a learner can picture. The graph shows the last year from none to all, so a small change looks small. It stays open
  where nothing was answered, and its band
  is where the number can lie. It is shown for the kinds of question with enough answers, the surest first,
  because the average of all kinds stays unsure as long as one was never asked. A change is only named when it is larger than that doubt. The other numbers,
  such as how strictly somebody rates, describe the learner rather than the learning and are not shown.
- **Home and Plan** share one panel with the next step.
- **Getting ready** is a muted line in the place of the answer, never a spinner and never an alert.

## Bringing in cards, 2027-01-01

- It starts on Home, or where a file is dropped, and has a page of its own (`/cards`). Settings, Data takes the
  same files with the same questions (`features/exchange/StagedCards.tsx`).
- What recognition only guesses is one question at a time, under one real card: the one that raised the doubt.
  Yes settles it, No offers the next best. The page says nothing of decks, note types, fields or states.
- Advanced is one press away and shows every set with every column. There the words of the other app are allowed.
  The cards that are here have a section of their own in Settings, Data, with the same Advanced: what was proven
  can be changed there too, and what the cards say about the learner follows without their file.
- Cards that wait or were left out are counted, with what brings them in.

## How notes from Anki are read, 2026-12-27

- Settings, Data, and Advanced while cards come in. One list serves a file, a running Anki and the notes that are already here
  (`features/exchange/ImportedSetups.tsx`). Each note type is a `SettingRow` with its count and a
  `Badge`: Check this, Ready, Waits for a language, Left out. What has to be checked comes first and
  is open; the rest is one line. With more than three to check, all of them are closed.
- Decks of a note type that are surely read alike share a row until "Split by deck". A deck whose
  language is unsure has a row of its own, and rows of the same type name their decks.
- A note type whose notes are taken in is Ready, also if a side field is unsure. The unsure part
  stands beside the count ("240 notes · Meaning unsure").
- While a long list is read, it says how many of the note types are done.
- Open, it is the language and then every field of the note type with the values of up to three real
  notes and one `Select`: Word, Reading, Meaning, Sound, Sentence or Not used. The learner judges
  their own notes, not terms. Every change is saved at once.
- A doubt stands at the row it is about and says what to look at: "Is this right?", or the part that is
  missing ("Meaning?"). Too few notes make every row unsure alike, so there only the note type says it.
  "This is right" accepts the row as it is. A change that is not saved says so where it was made, with Retry. A language that cannot read what the cards ask is not proposed: the choice stands empty, and
  "This is right" waits for it. There is no dialog and no step by step guide.
- A language is an installed one, one the catalog offers, or a typed name. The last two wait.
- The examples have the letter shapes of the language that is chosen or proposed for their deck. The names
  of note types, decks and fields can be in any language and claim none.
- "Import 259 notes" counts what is taken in now; what still has to be checked is named beside it.

## The learning language, 2026-12-31

The language chosen on Home or in Settings is the same after a restart. The first language that is installed is
chosen by itself, and installing another one changes nothing. When the chosen language is removed, Home says it in
one line with a button for an installed language ("Learn Japanese"), and the activities that need a language wait.
Settings says "No longer installed" where it otherwise says that the data is there, so nothing below it moves.

## Pages of a text book, 2026-12-31

A text book scrolls or has pages. The learner chooses it in Themes & Settings ("Layout"), beside the text, for each
book. With pages the toolbar shows Fit Height, Double Page, Pages R→L and First solo, as for page images and with the
same words; a scrolled text does not show them.

- A page begins at a place in the text, not at a number. A new window, text size or font, and switching between
  scroll and pages, keep the first word of the open page where it was; the pages after it are cut anew.
- A page ends between two lines. A picture is never cut, a heading stays with the text below it, and a chapter begins
  a new page. The page has no frame or shadow: the text stands on the Reader's ground, as in the approved screenshot.
- Fit Height gives a page the shape of a book page. Fit Width uses the whole width, for long lines or large text.
- Two pages stand side by side only where each has room for a line of about twelve letters. In a narrower window the
  open page stands alone, and the choice stays.
- The position counts passages, as in a scrolled text, because the number of pages changes with every text size.
- Turning: the arrow keys, Page Up and Page Down, Space, one push of the wheel or the touchpad, a swipe, and a click
  beside the text. A click on a word looks it up and never turns the page.
- A page that holds only a picture has no words to look up: it is ready as soon as it is shown.

## Measured foundation, 2026-10-20

Reference revision: `1788f9c74dc73dd884b687ec80d9550c3ebf6c6b`.
The isolated development application completed its real EULA and Japanese
installation. Home was captured at 1200x700 logical pixels / 2x, with Glass and
Dark Quartz selected through Settings. Captures and the open mismatch ledger
live in ignored `.mlearn/visual-parity/manifest.json`.

The October 21 clarification supersedes the initial alternate-style selection
for future reference measurements. The isolated reference now uses the selected
presentation, with its actual setting read back before capturing Home/Settings.
Its source style file adds no structural overrides: the base controls, panels
and palette own the appearance. Integrate those owners directly; do not copy a
style axis, alternate grouping overrides or a named v3 mode. Earlier captures
remain historical evidence, not authority for another style variant.

- The edited Settings PNG is 2224x1744. Its dominant content material is
  `#2c2d2b`, navigation `#1b1c1b`, control `#3d3e3d`, border `#4b4c4b`,
  foreground `#f0f0f0` and secondary text `#a0a0a0`. These are decoded
  pixel measurements, not the rejected v3 Slate palette.
- Reference `styles/index.css:83-139` defines Helvetica Neue UI/content,
  16px body, 14px secondary, 18px feature titles, 20px shell title, 24px
  Settings title (20px in the running Settings layout), 32px inspection title;
  400/500/600/700 weights; a 4px spacing
  unit and 4/8/12/16px corner families. Shared web text roles retain Helvetica
  Neue first, then Helvetica/Arial and generic sans-serif: Windows without the
  reference face must not fall through to the browser's default serif.
  Fields preserve that shared web role when adding compact search geometry.
- Ordinary primary actions use the reference's warm outlined/tinted treatment,
  not the rejected filled-blue v3 button: `index.css:23` sets dark primary
  `#ff5900`, `themes/quartz.css:5` sets light primary `#c44700`, and
  `Button.css:123-127` uses a 12% tint with foreground text and an accent
  boundary. Blue and green gradient Knowledge actions remain separate roles.
- `welcome.css` owns a fixed header and secondary navigation, then one
  independently scrolling content region, with 24px horizontal inset and
  20px activity-grid gaps. Feature cards have 16px inset, 12px corners,
  40px outlined icon tiles and 18px semibold titles. Recents remain actual
  source records. Only implemented activities are presented: no invented
  learning-progress metrics or absent Reader/Messenger/Review actions.
- Settings uses a 180-200px fixed navigation column and independently
  scrolling content. Its ordinary rows are divided, with label/description
  on the left and a control on the right, wrapping on narrow layouts.
  Measured rows use 12px inset, 14px labels, 12px descriptions and a 2px gap.
  Navigation inherits the reference's 16px body size with 18px icons;
  inactive items use secondary foreground. Desktop search/navigation controls
  are 32/36px high, with native 44px touch targets preserved.
  Appearance selectors are 166px wide with 14px chevrons. Section titles use
  15.2/23px semibold type and a 2px by 1em marker, rather than a full-line rule.
- Running light Quartz uses `#cacacb` canvas, `#111418` foreground,
  `#242a31` secondary text and `#a4a5a7` boundaries. Shared glass is white
  at 50% in light appearance and `rgba(130,130,130,.2)` in dark appearance.
  Home retains the reference's vertical canvas gradient, 160px media preview
  and full-width continuation rows with a separate Resume action. Breakpoints
  at 950/550px yield three/two/one activity columns without invented activities.
  Icon tiles and circular play controls use the reference's 25% white outline
  in dark appearance; the preview has a second inset boundary.
- Quartz and Dark Quartz request actual desktop-native materials. The native
  desktop owner derives this from accepted theme identity/palette, applies
  macOS under-window vibrancy or Windows Mica (Acrylic on supported older
  Windows), and clears it for opaque Slate and independent/custom palettes.
  Startup reads the same saved native theme before showing the window.
  Chrome appearance follows the active palette; macOS vibrancy activity follows
  window activity. The host publishes actual effect availability, not a
  platform/titlebar guess, so failed/unsupported effects keep an opaque fallback.
  This is theme behavior, not another setting or styling system.
  Navigation ancestors
  must remain transparent. Home and Settings navigation reveal the material;
  Settings content and media retain their own opaque canvases. Browser/mobile and
  custom palettes retain their saved opaque background. Matched 1200x700 / 2x
  composited captures over identical color bands establish the dark black 38%
  tint and the WebKit light white 75% floor. The latter compensates for the
  different native/renderer composition; copying Chromium's white 50% body tint
  left the actual app visibly too dark. Quartz also uses the reference's
  blur(8px), saturate(.82), contrast(.92), brightness(1.04) backdrop treatment.
  Window-only screenshots flatten native vibrancy and cannot verify this gate.
- Watch uses a black source canvas, compact translucent Home/window controls
  and a bottom player rail. The seek track is above the compact playback
  controls, not a large stock slider between text buttons. Native video
  rendering and input ownership remain in the media host.
  The compact volume range has an 80px width, 26px rounded trough and 30px
  thumb; its transparent native input preserves keyboard and pointer semantics.
  Main subtitle type is 40/64px, measured from the reference's 40px/1.6 rule.
  Authored subtitle newlines and literal readings remain authoritative source
  content. A package may project a ruby base that removes duplicated inline
  reading markers while retaining original bytes, offsets and context. The
  renderer must not infer this transformation or substitute a lemma.
  The resumed synchronization composition uses the pictured previous/next
  cue-alignment controls with real cue starts and the existing persisted offset.
  Rust owns alignment decisions; manual editing and reset remain available.
  Apply/Reset must not be substituted for the distinct alignment actions.
  Inline curriculum stars retain the actual v2 `FrequencyStars.tsx` and
  `SubtitleWord.css` presentation: centered beneath the word at bottom -10px
  with 5px inset, 10px stars (6/14px compact/large variants), the original SVG
  and seven color filters. Automatic collapse compares the full star-row width
  with the word plus half of each same-line neighboring gap, then shows the
  visual rank and one star. One shared observer owns web geometry subscriptions.
  The v2 application default retains an 8px gap; Auto, Always and Never are
  persisted cosmetic collapse modes, independently of the selected curriculum.
  A package supplies the scale identity, level label and bounded visual rank;
  Appearance selects one persisted cosmetic scale, independently of every
  learning goal, Knowledge value, review choice and progress record.
- Inspector uses 32/44 title, 20/28 definitions and 18/26 readings at 1x
  text scale, translucent dark material, 1px neutral boundary, independently
  scrolling dictionary content and an attached action footer. Knowledge
  colors and gradients carry real claims only.
  Knowledge, shared Capture actions and Explain lead that footer; secondary
  copy actions follow on the same horizontally scrolling row. Saved-Material
  and exclusion choices remain in the capture owner's menu, not a second
  command/state owner. A new Saved/Reused receipt becomes a bounded primary
  action for that exact result, with its committed revision exposed accessibly;
  opaque IDs stay out of the compact footer. Authoring stays available in the dictionary body.
  ContextPanel supplies its own nested portal target, so menus cannot inherit
  Reader appearance's older stacking/focus scope. Dialog and Menu share the
  pinned Radix dismissal/focus instances and the app's exact React identity.
  Desktop keyboard focus reveals its own bounded dialog/Inspector body,
  adjustment or horizontal footer without scrolling source ancestors.
  Native Menu bounds include actual safe-area insets and its overlay has an
  explicit hit-test layer above source chrome; platform verification is
  recorded separately in STATE.
  The matched courage entry exposed extra definition gaps and badge padding:
  definition baselines are 28px apart and readings have 4px vertical inset.
  Shared web typography requests grayscale antialiasing to match the edited
  text strokes; native typography does not consume that web-only adaptation.
  The shared Helvetica Neue family resolves CJK through platform fallback,
  without a forced Mincho override. Glass uses rgba(60,60,60,.5) with
  blur(20px) saturate(2): the matched magenta region is exactly [157,30,157],
  rather than the rejected candidate's [81,26,81].

### Shared component families

The resumed linguistic renderer is a specialized source-display owner shared by
captions, transcript, Inspector and dictionary cards, not a second analysis or
Knowledge owner. `SubtitleWord.css` measures ruby at 0.45em with centered reading
and 0.05em letter spacing; `index.css:190,243-244` specifies a 2px contour stroke,
high `#e8687b` and low `#4e86ca`. Contours consume the package's normalized display
units and retain pronunciation alternatives rather than interpreting a Japanese
taxonomy in React. Original UTF-8 source coordinates stay authoritative.
The matched Inspector pill crop has brighter contour endpoints, `#ff4a64` and
`#3387ff`; these belong to the pill role, not the muted source-overlay palette.
Part-of-speech metadata has an opaque neutral `#565656` backing in that crop,
so its fill does not inherit the video hue.
The approved 1200x700-pixel courage-panel crop uses a distinct 16/28px bold
pronunciation-pill role, with 4px vertical inset. Its contour spans the compact
reading line; large source overlays span glyph height rather than the 64px
subtitle line box. A pill shows the reference continuation mark only when the
package supplies a following height; source overlays use a fading continuation.
The edited Inspector pairs pronunciation/reading pills with package-declared
level badges above the dictionary disclosure. Static metadata is not a claim.
Absent metadata leaves ordinary source text intact.
Native ruby and non-ruby words share the source-line baseline, including
punctuation and 44px touch controls. Align their source-box bottoms: Yoga's
first-text baseline can otherwise align a neighbour to the ruby reading.

`LiveWordTranslator.css` measures compact meaning/reading cards at 300x30px,
20px horizontal inset, 10px gaps, in one column beneath window chrome, newest line first.
Cards use the shared glass material and actual dictionary summaries. A single
source/revision/package-bound native batch supplies at most six distinct
targets; bounded history expires after the reference's 30-second lifetime and
is released on source/package/focus changes. Narrow layouts preserve reachable
cards and controls rather than clipping the media or Inspector.
Layout: Nearby words - only words that fit whole above the subtitle are
shown; nothing scrolls. The shared overlay owns the band and close control that
appear on hover, and keeps their room at rest so the words never move.

`Button` owns action, selection, busy/disabled and icon-only states, including
compact media and Knowledge variants. The selected reference's text ghost
buttons retain the shared default button's `blur(8px)` backdrop while clearing
their CSS fill and border. Chromium's native dark composition still produces
a dark backing; WebKit blur alone leaves the underlying canvas unchanged.
The WebKit quiet text material uses a 35% black tint in dark appearance and
no tint in light appearance to retain that measured contrast.
Shared quiet text actions consume that material; icon-only
quiet controls remain unbacked. This is a web rendering treatment, not a saved
interface preference or a separate component implementation.
`Icon` owns portable vector geometry;
features do not recreate click targets or icon text. `Text` owns complete
typography roles. `AppShell`, `Panel`, `SettingRow` and shell composition own
bounded scroll regions and shared surface anatomy. `Dialog`/`ContextPanel`
retain portal, dismissal, focus restoration and bounded scrolling semantics.
The approved nested Inspector preview uses the same translucent panel family:
the reference Tooltip consumes `rgba(60,60,60,.5)` with a blurred backdrop, not
the player rail's nearly opaque chrome. `media.translucentPanel` and
`media.backdrop` own web video/message Inspector panels, their correction
popovers, dictionary cards and synchronization overlays. `media.panel` retains
the high-contrast backing for image/document inspection and native fallbacks;
one white-page contrast repair must not make all video glass opaque. The
shared Inspector selects that contrast requirement from the existing source
locator, without a theme preference or another domain owner. Narrow sheets
retain their chrome backing. Native retains its legible opaque fallback
because that rendering boundary has no backdrop blur.
Layout: Inspector - the anchor chooses the bounded panel position; header and
footer remain outside the scrolling dictionary body. Footer actions use the
shared pill Button in one non-wrapping row; the footer owns horizontal scrolling
when those actions exceed its width, including on mobile. Dictionary sense
selection stays beside each sense heading, using the shared compact icon-only
media Button and its selected state instead of an additional full-width row.
The shared control retains its native 44px target and keyboard access; choosing
a sense still supplies the original sense and definitions to Capture.
Layout: Inspector dictionary - sense metadata and selection form one wrapping
heading row above definitions; the existing dictionary body remains the vertical
scroll owner. This preserves pronunciation, sense heading and definition order
from the approved image without removing required INS-10 selection.
Layout: Inspector graph - keep the existing bounded body, header and horizontal
footer owners. The graph is a categorized detail list, not another scroll region
or a separate Knowledge owner. Its primary action is inspecting an explicitly
bound related target. Priorities are relation direction/category, package labels
and properties, then the native capability projection. Entity/relation IDs,
package field IDs and attribution remain available through one shared compact
disclosure, Graph sources, instead of repeating technical provenance by default.
Structured property records and relation qualifiers use that same disclosure,
without interpreting package field names or guessing whether an opaque string
is a learner-facing value. Scalar entity properties stay in the ordinary detail
list; every qualifier, nested value and attribution remains available unchanged
when expanded. The before set is the complete light/dark 1080/390 character
grid/graph/source captures from exact `44bc9bd`, foundation 40841186176.
Keep every identity/property/alternative/support distinction, structured value,
target action, loading/stop/error/retry control and native page boundary.
Use the existing media Text roles and disclosure Button, with no new palette,
font system, decorative badges or cards. Before captures are the exact8b025be0
hosted and macOS Rust-host/browser graph captures recorded in STATE.
The attached correction
popover owns its own bounded scroll region above the footer.
Web backdrop layers sit beside interactive content rather than wrapping it.
Putting backdrop filtering on a content ancestor creates a nested backdrop root:
attached correction popovers and live cards can then show sharp text through
their material instead of blurring it. `ContextPanel`, `MediaOverlay` and
`AppShell` keep their own material layers non-interactive while retaining the
same native fallback, geometry and focus/hover owners.
Read-only progress uses the reference preview's outlined 6px trough and equal
title/track allocation. The shared `Progress` owner exposes its actual range to
assistive technology and uses the existing neutral control outline, not a border
that disappears into the footer. Home source positions and package transfer bytes
remain native facts; an unknown transfer total has no invented percentage.
Fields, badges, selectors and disclosures use the same type/material/control
families. Native minimum touch targets remain 44 logical pixels.
Compact shell headers share navigation's bounded 35% viewport budget and can
scroll independently when enlarged text exceeds it. A fixed header must not
consume the source workspace; ordinary desktop headers remain stationary.
What acts on a selection stands below the other rows of the header and stays in view:
where there is no room for all, those rows scroll and the bar does not.
Watch retains the approved black top rail with Home alone in it; Home's tooltip
names the source, and the picture starts directly under the rail. Live word
cards stand in one 300px column.
A change of speed or offset that was not saved is said once with its Retry:
under the synchronization capsule, in the free middle of the bar, or where the
bar has no room, over the film above the subtitle. The bar and the subtitle
never move for it. While an open sidebar reports a failure, the film's own
notice is silent and the sidebar's Retry repeats both.
Resting cards own their backing. The edited hovered image and reference CSS
reveal the enclosing material and leading dismissal only on hover; keyboard
focus must reveal the same controls, and touch keeps dismissal reachable.
The shared media-overlay boundary owns those input/material states for cards
and synchronization rather than feature-local hover controls.
Synchronization uses one shared enclosing material, not a second filled box
around its numeric offset. `SubtitleSync.css` measures its number at 1.5rem
(24px from the 16px root), 30px arrow glyphs and a 50px ordinary bar. The shared
numeric control role scales with saved text size; enlarged/native layouts grow
rather than clipping, while retaining 44px native targets.
Shared buttons project expanded/busy/checked states through the supported ARIA
aliases. Selected buttons expose a pressed state on web; non-button roles keep
their applicable selected state. Native accessibility state remains intact.
Native dialog content leaves pan ownership to its scrolling body rather than
claiming the initial touch above it; controls retain their own activation and
keyboard/escape behavior.

### Persisted built-in compatibility

Untouched historical built-in palette/radius fingerprints resolve to the
replacement presentation at the rendering boundary. Text/density preferences
and extension data are preserved. A user-edited palette, radius or extended
document is not identified as built-in merely by its ID. SQLite remains
authoritative; rendering resolution does not create a second preference store
or wipe or rewrite profiles.
