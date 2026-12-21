# mLearn v3 — agent guide

mLearn is a language-learning immersion app: read, watch, converse and review in
the target language, with one learner model shared by every activity. v3 is a
greenfield rewrite and the natural evolution of v2, not a port of its debt.

One Expo/React Native app (`apps/client`) runs on iOS and Android and, through
React Native Web, inside Tauri on desktop (`apps/desktop`). Rust owns the domain,
storage and language execution. Language behavior comes from Wasm plugins.

This file holds rules that are true for every task. The task itself (scope,
milestone, what to fix) comes from the prompt. Do not add dated authorizations,
task scopes, commit hashes or progress notes here.

## Sources of truth

In order of authority when they conflict:

1. **The prompt** decides the current scope.
2. **`docs/product/screenshots/`** (21 edited images, grouped by surface) is the
   visual specification for the states it shows.
   **`DESIGN-RUBRIC.md`** is the checklist every UI change is judged against.
3. **`docs/product/SPEC.md` and `docs/product/FEATURES.md`** define required
   behavior. A FEATURES row is a requirement even when no screenshot shows it.
4. **`DESIGN.md`** records layout decisions per surface. Sections marked
   rejected, historical or "brief" are evidence, not instructions.
5. **`docs/implementation/PLAN.md`** defines milestones (M01 onwards) and their
   Deliver/Review items.
6. **`../mlearn-ts`** is the running v2 app: a reference for interactions and
   for surfaces without a screenshot. Record its revision when you use it. Never
   edit it or point it at a live profile.

`docs/product/BACKLOG.md` holds the maintainer's ideas for later. It is not a
requirement and not a task: never build from it unless the prompt names an
entry. When the maintainer says something is "for later", or a review note
proposes a new feature rather than a fix, add it there (date, the idea in their
words, where it came from) and do not implement it.

`docs/implementation/STATE.md`, `VISUAL-PARITY.md`, `OVERNIGHT.md`,
`FOUNDATION-REPAIR.md`, `M03-M07-REVIEW.md` and everything in `.mlearn/` are
history. Read them for context; they do not grant or restrict anything.

If two sources disagree and the order above does not settle it, log it in
`.mlearn/RESUME.md` and continue with unrelated work.

## Commands

```sh
npm ci
npm run prepare:language-data   # once, online: WordNet + Japanese data
npm run dev:desktop             # CDN fixture :7780, Expo web :8081, Tauri
npm run dev:web                 # browser preview, no native backend

npm test                        # architecture negative tests, theme, client
npm run typecheck
npm run lint                    # AST ownership/boundary checks (tools/checks/policy.mjs)
npm run build:web
npm run test:web                # Playwright + axe
npm run test:native             # builds plugin/document Wasm, then Rust tests
npm run check:contracts         # generated TS contracts match Rust
npm run codegen                 # regenerate contracts after Rust boundary changes
```

Before `npm run test:web` from a clean checkout: `npm run build:plugin`,
`npm run build:documents`,
`cargo build --locked -p mlearn-runtime --example runtime_browser_qa`.
Before direct Cargo checks of the runtime: `npm run build:documents`.

Mobile: `npm run prepare:ios && npm run ios`, `npm run prepare:android && npm run android`
(Expo development build, never Expo Go). Linux/Windows frame capture needs
`ffmpeg`/`ffprobe` on `PATH`.

Running the desktop app for a check: start `npm run dev:desktop` in the
background with its output in a log under `.mlearn/`, then wait with a watcher
for the line `MLEARN_READY` (printed once the window has loaded and the Rust
runtime has started), with a timeout. Never wait with fixed sleeps or by
guessing from Cargo/Expo output. On timeout, read the log and report the cause.
If a window is already open from an earlier start, reuse it instead of starting
a second one.

The desktop dev profile is `~/Library/Application Support/net.kikan.mlearn.v3dev/`.
Never change that identifier to the v2 one (`net.kikan.mlearn`), and never read or
write a live v2 profile. Test imports against copies.

## Where things live

- `apps/client/src/features/<feature>/` screens and feature behavior. Other
  features import only its public `index`.
- `apps/client/src/host/` the only place that touches Tauri, Expo native or
  `mlearn-native` APIs. `src/bootstrap/` injects the runtime client.
- `packages/ui` shared controls and layout (Button, Text, TextField, Dialog,
  Menu, Select, SegmentedControl, Badge, ContextPanel, SourceRow, InlineWord,
  DictionaryCard, Icon, ...). No app services, no runtime client.
- `packages/theme` rendering values and unsaved preview; no persistence.
- `packages/contracts` generated from Rust. Never edit by hand.
- `packages/runtime-client` typed async native API with injected transport.
- `crates/core` contracts, `crates/storage` SQLite, `crates/runtime` commands,
  plugin install/invoke, `crates/language-host` Wasmi limits and policy,
  `crates/language-sdk` guest ABI, `crates/ffi` mobile bindings (no second
  implementation), `crates/desktop-ocr` desktop OCR, `crates/document-*` documents.
- `language-plugins/<lang>` executable language packages (english, japanese,
  hello fixture).

## Architecture

- Rust decides; React presents. Rust owns learner state, settings acceptance,
  persistence, language execution, inference and background work. React owns
  presentation, focus, gestures, navigation and unsubmitted input. No second
  authority in a hook, context, localStorage, AsyncStorage or JSON file.
- Features call `@mlearn/runtime-client`. Commands are user actions; reads are
  scoped and bounded. Never ship whole profiles, graphs, dictionaries or
  histories to render a screen.
- Validate untrusted input at the boundary that owns it. A TypeScript cast is not
  validation.
- One owner per responsibility. Knowledge, Material, Inspector, Capture,
  SourceContext, annotated text and learning sessions each have exactly one
  owner shared by Reader, Watch, Messenger and Review. Extend the owner; never
  build a parallel one for a new screen.
- Mutations pay the computation cost; reads stay cheap.
- Plain modules and direct calls first. A new package, trait hierarchy, event
  bus, repository layer or state machine needs a concrete reason (ownership,
  platform, lifetime, dependency). No `new`/`v3`/`legacy`/`compat`/`utils`
  parallel implementations.
- Name things by behavior: **Knowledge** (learner state, not "flashcards"),
  **Inspector** (word inspection), **Runtime Inspector** (execution diagnostics),
  **Material** (authored items), **Review** (scheduler-led), **Practice**
  (learner-chosen). Do not reuse v2 names like `WordHover` or `FlashcardContext`.
- Providers are pluggable. Storage destinations (Anki today, others later), LLM
  endpoints and OCR engines sit behind provider-neutral interfaces and labels.
- Before replacing a feature, trace its real entry point, producer, consumer,
  persistence and failure path. A type, setting or unreachable function is not
  a delivered feature.

## Code ownership

Every concern has exactly one owning module, listed in `OWNERSHIP.md`.
Consumers import from the owner and never reimplement it: a second hover
state, colour, shadow, platform branch or storage path next to the owner is a
defect even when it looks identical. Extend the owner instead, and add new
concerns to `OWNERSHIP.md` with their owner.

Layers import only from the layers to their left:

**tokens** (`packages/theme`, `packages/contracts`) → **primitives**
(`packages/ui/src/primitives`) → **components** (rest of `packages/ui/src`) →
**features** (`apps/client/src/features`) → **screens** (`apps/client/src/app`).

**host** (`apps/client/src/host`) is isolated: only `apps/client/src/bootstrap`,
the composition root, imports it, and it never imports features or screens.
Another feature is reached only through its public `index`.

`npm run check:gallery` enforces this with ratchets: ESLint (interaction state,
colour literals, shadows, platform branches; baseline `eslint-suppressions.json`)
and dependency-cruiser (layers and feature boundaries; baseline
`.dependency-cruiser-known-violations.json`). Recorded violations may remain
until fixed; new ones fail. A fix shrinks the baseline in the same commit
(`--prune-suppressions`, `depcruise --baseline`); never grow a baseline to pass.

## Language packages

- No language-specific code or names in core: no `if (language === 'ja')`, no
  JLPT, N-levels, kana/kanji, pitch accent, stars-as-levels or script codes in
  core UI, settings or Rust. Model them as plugin metadata or capabilities and
  render them under neutral core names.
- Plugins implement analyzers through the Rust SDK and run in Wasmi with fuel,
  memory, message and resource limits. Guests get no ambient filesystem,
  database or network access. No JIT, AOT or engine-switching layer.
- Desktop downloads executable plugins and data from authenticated catalogs; it
  embeds no hidden fallback. iOS and Android bundle executable plugins and
  download data only.
- Authenticate package identity, version and artifacts before activation. Never
  silently substitute another language or scope, and never report a missing
  capability as success.
- Desktop OCR runs in Rust through ONNX Runtime. No Python at runtime; Python is
  for offline conversion and reference comparison only. Engine choice
  (for example MangaOCR for Japanese) comes from the package, never from core.
  iOS uses Apple Vision, Android a validated on-device recognizer.
- Stable semantic IDs never depend on array positions, locale labels or build
  order. Preserve unknown namespaced data through storage and export.

## UI

The goal is a humane product, not a set of reachable features. The question for
every screen is whether a learner can do the activity naturally, not whether a
test can reach every button.

### Matching the goldens

- Match each pictured surface structurally first: the same regions, the same
  controls in the same regions, the same labels and states. Then hierarchy,
  typography, density and materials. Colors, blur and pixel spacing come last.
- A golden is only a maintainer-approved screenshot: the images in
  `docs/product/screenshots/` and images the maintainer explicitly approved. A
  capture of the app taken before a change is a "before" capture, never a golden.
- The goldens are edited images, sometimes staged in DevTools. They show the
  intended presentation, not proof that v2 implemented it. Build it on the v3
  owners with real data.
- Unpictured states and surfaces (including Home) follow the same design
  language: infer from the goldens' hierarchy, density and materials, then
  `../mlearn-ts`. Do not fall back to generic form layouts.
- A golden that omits a required FEATURES control, or shows one that looks
  dev-only: log the conflict. Do not silently delete it or silently add it.
- Never edit anything in `docs/product/screenshots/`.

### Layout and interaction

- The source (book, page, video, conversation) gets the largest uninterrupted
  area. Activity chrome stays compact.
- A control lives where its effect is visible, one action away. Never open a
  modal over the content it configures. Recognition of an opened source starts
  automatically and reports progress in place.
- Frequent actions are visible; only rare ones go in a More menu.
- Results, errors and retry stay beside the action that caused them.
- A disabled control says why, in place. Disabled and selected look different.
- Interface chrome is not text-selectable; content (subtitles, dictionary text,
  documents, messages) is.
- Inspector: headword, source form, meaning, pronunciation, senses first;
  Knowledge, Capture and Explain in a stable footer; relationships and
  provenance behind Inspect. Desktop popup, mobile bottom sheet, same owner.
- Knowledge state labels: an inferred state ends with "?" ("Known?",
  "Unknown?"); a learner assertion or Review evidence shows plain "Known" or
  "Unknown"; nothing inferred and nothing asserted shows nothing. Store
  inference and assertion separately.
- Capture state is provider-neutral: "In <storage>" with the icons of the
  connected destinations, never a hardcoded "In Anki".
- Mobile keeps every feature; only the presentation adapts. Touch targets are
  at least 44 px, keyboard/IME and focus behave natively.

### Text and copy

- Labels name an action, an object or a real state. Keep text for data,
  decisions, constraints and recovery.
- No implementation vocabulary on screen: no OS or library error strings,
  `cause.message`, package IDs, ISO script codes, provider or engine names,
  byte counts or fixture names. Map failures to a few user states (not
  installed, failed with retry, unavailable here, working) with one plain
  sentence and one action. Raw detail goes behind a "Details" disclosure at most.
- No taglines, hero sections, fabricated metrics, roadmap tiles, decorative
  descriptions, routine success narration or emojis. No placeholder, sample or
  demo content in the product.

### Components and styling

- Use `@mlearn/ui`. Features never import `Pressable`, `Text`, `TextInput`,
  `Switch` or touchables from `react-native`, nor `@rn-primitives/*` or
  `@expo/ui`; `npm run lint` enforces this. If a shared control is missing or
  wrong, fix or add it in `packages/ui` and migrate the callers.
- A component must own semantics, state, real reuse, a platform adaptation or
  substantial composition. No wrapper chains, one-component-per-style or
  universal configurable widgets.
- Styling is Unistyles with semantic theme values. Typography (family, size,
  line height, weight) comes from shared text roles; add a role instead of
  styling text in a feature. Surface and control roles own color, radius and
  states. No Tailwind, NativeWind, UnoCSS or route-specific overrides.
- One design system for all product UI; no theme islands. Prove a shared change
  on both a media surface (Watch) and a content surface (Reader or Settings).
- Translucency stays, but subtle. No AI aesthetic: no purple gradients, glow or
  decorative blur.
- Use the `Icon` component's set. Do not invent icons or use emoji.

## Data and resources

- SQLite is Rust-owned and updated incrementally. One user action commits all
  of its related state or none of it, and never records the same evidence
  twice. Keep command identity across retries.
- Claims, observations, predictions, exposure and exclusions stay distinct.
  A summary is not a review event.
- JSON is for small versioned documents and extension payloads, not a mutable
  whole-library store.
- Every cache, worker, subscription, pending command and large buffer has an
  owner and an eviction or release path. Hidden screens stop recomputing.
- Bound all untrusted input: decompressed size, compression ratio, nesting
  depth, entity expansion, item counts. Stream large sources (documents by
  chapter, transcripts by window) instead of loading them whole. Reject
  malformed input cleanly instead of exhausting memory.
- Cancellation releases work and prevents stale results from appearing.
  Distinguish pending, unavailable, failed and empty. Never hide an error behind
  an empty list or a fabricated result; no unbounded retries.
- No timers or sleeps to paper over races; fix the ordering.

## Performance

- Measure the normal `npm run dev:desktop` launch as well as an optimized
  build, with the same plugin and data. Trace from user action to usable
  annotation or Inspector, splitting queue wait, guest init, resource reads,
  capability calls, storage, IPC and first render.
- Rerenders, pointer movement, progress ticks and unchanged cues must not
  reinitialize language resources or repeat analysis. Cache immutable analysis
  by source, content and package identity with bounded memory.
- Never remove fuel/memory limits, authentication or cancellation to win a
  benchmark, and never move a delay to startup and call it fixed. Reject
  changes that buy around 10% at the cost of lasting complexity.

## Tests

**Which tests to run.**
- Cheap checks always run, every time: `npm test`, `npm run typecheck`,
  `npm run lint`, `npm run check:gallery`, `npm run check:contracts` and the
  Rust owner tests of crates you touched. Run all of them before every push.
- Expensive tests are selected: the Playwright web suite (`tests/web`, each
  native test starts a real runtime), desktop E2E and mobile flows. Locally, run
  only the ones affected by your change; CI runs all of them on push.
- Every expensive spec carries surface tags in its title (`@reader`, `@watch`,
  `@inspector`, `@messenger`, `@review`, `@knowledge`, `@material`,
  `@settings`, `@home`, ...). `tests/web/affected.json` maps source paths to
  tags. Run the affected ones with `npx playwright test --grep "@reader|@watch"`.
  A change to shared owners (`packages/ui`, `packages/theme`, `crates/core`,
  `crates/runtime`, `crates/storage`, the annotated-text or Inspector owners)
  affects every tag that uses them; when unsure, include the tag. Until the map
  exists, pick specs by surface by hand and say which you ran.
- When you add an expensive test, tag it and update the map in the same commit.
- Non-blocking checks (measurements, visual captures, known-flaky tests while
  they are being fixed) are tagged `@nonblocking` and run in a separate CI job
  that reports but cannot fail the run. A flaky test is fixed or deleted, not
  left non-blocking indefinitely: record it in RESUME.md with a reason.

**What to test.**
- Add a test when it protects a distinct contract, a reproduced bug or a
  consequential boundary. No test-count or coverage targets; merge redundant
  tests without losing unique protection.
- For a bug: reproduce it in a test first, confirm the test fails without the fix.
- Assert observable behavior and state, not call counts, copied logic, source
  text or file existence. Architecture checks in `tools/checks` are the
  exception and need both allowed and forbidden examples.
- Use real temporary storage and serializers at persistence boundaries; mock
  only nondeterministic external providers. Fixed clocks and seeds; wait for an
  event or a bounded condition, never a fixed sleep. No public CDN, paid model
  or private profile in normal tests.
- Layout tests cover visibility, containment, focus, keyboard/IME, scrolling and
  touch targets, not cosmetic pixel values.
- Never skip, weaken or rebaseline a test to get green. A later unrelated green
  run does not erase an earlier failure.

## Verification

| Change | While working | Before calling it done |
|---|---|---|
| Docs | Paths and references | Nothing else |
| Rust domain/storage | Owner tests | Real persistence flow, restart |
| Shared UI | typecheck, lint, affected interaction tests | Desktop and narrow layouts; native where platform-dependent |
| Contracts/FFI/build | codegen, check:contracts, affected builds | iOS and Android builds plus the affected native flow |
| Hot path/lifecycle | Before/after measurement | Long-session resource check |

- Done means: the user journey works end to end on the real Rust runtime (and
  natively for UI), with persistence, restart, cancellation and failure paths,
  zero console errors and no known open bugs.
- UI is checked by looking: capture the real running app in the golden's state
  with realistic content, before and after, and compare at the same viewport,
  text scale and state. A passing functional test is not visual evidence.
- The visual critic passes a surface before it is called done. Implementers do
  not grade themselves, and no agent grants maintainer acceptance.
- Browser tests do not prove native behavior; a simulator does not prove a
  physical device.

## The machine

The agent host is a 16 GB MacBook Air with limited disk.

- Edit, read and plan in parallel. Heavy work goes through **one build lane**:
  at most one build, test suite, inference run or device run at a time, queued.
  Cargo may use its default parallelism inside the lane while memory pressure
  stays normal; use fewer jobs when it does not.
- Before adding a parallel agent, check free memory and swap; stop adding when
  either is under pressure.
- Keep at least 20 GB of disk free. Below that, stop and clean build caches
  between runs. Never delete build outputs, `target/` or test binaries while a
  build or test is running.
- Never start or restart emulators, simulators or persistent servers on resume.
  Shut down device runs afterward. Stop only processes you started, by PID,
  never by name.
- Keep command output bounded. Use the GitHub Actions workflows (see Git) for broad
  native integration checks.

## Git

- Work on an `agent/**` branch. Commit in coherent, reviewable steps. You may
  push that branch (plain `git push`) to run CI. Never push any other branch,
  never force-push, merge, change a PR's state, rewrite published history or
  discard uncommitted work.
- Full suites run on GitHub Actions, not on the Air. The workflows in
  `.github/workflows/` run on every push to `agent/**`: unit tests, typecheck,
  lint, the full web suite, Rust tests, the contract check, desktop builds and
  E2E, and mobile builds. Locally, run the cheap checks plus the affected
  expensive tests (see Tests); push to get everything else checked.
- Wait for CI with a watcher on `gh run watch <run-id> --exit-status` (find the
  run with `gh run list --branch <branch> --commit <sha>`), never by polling.
  On failure, read `gh run view <run-id> --log-failed` and fix the cause; save
  artifacts with `gh run download <run-id> --dir .mlearn/ci-<run-id>` when you
  need them. A CI failure that is not caused by your change (runner outage,
  flaky infrastructure) is recorded in RESUME.md with the run link, not ignored
  and not retried endlessly.
- Push only work that builds and passes its affected local tests, and push
  batches, not every commit, so CI runs stay meaningful.
- Commit messages have no Co-Authored-By or other AI attribution.
- npm and Cargo lockfiles are authoritative. Run `npm run codegen` and commit
  generated contracts when Rust boundary types change. Generated bindings,
  XCFrameworks and native binaries are build outputs, never committed.
- Do not commit `.mlearn/`, corpus media, profiles or secrets.

## Design critic gate

After any node that changes UI, a separate agent with fresh context (category
`unspecified-high`) judges it by the "Critic procedure" in `DESIGN-RUBRIC.md`.
It first proves that the server it captures runs the commit under review. Then
it puts each screen side by side with its approved screenshot and lists every
visual difference before measuring anything. It renders the affected screens
and the gallery at 1280 and 390 with forced hover, pressed, focus and disabled
states, and drives each screen into its failure states. It opens every image.
Blocking findings go back to the builder, at most 3 rounds, then the node is
BLOCKED. Only critic-passed screens go into the maintainer review.

No ChatGPT model builds or judges UI. When Claude is out of quota, wait for the
reset rather than switching models.

## Visual review with the maintainer

`tools/review/` is how the maintainer reviews UI from a phone or laptop: a page
showing pairs of screens (golden and current, or before and after), where they draw boxes on problems and tag
each with a type and a scope. It replaces asking UI questions in text.

**At the end of a run that changed UI**, publish a review:

1. Make `.mlearn/review/<YYYYMMDD-HHMM>-<topic>/`. For each changed surface,
   capture the real running app in the golden's state and save
   `<id>-golden.png` (a copy of the golden) and `<id>-current.png`. A surface
   without a golden gets a before/after pair instead: `<id>-before.png` (the app
   before your change) and `<id>-after.png`. Never label a before capture golden.
2. Write `manifest.json` there:
   ```json
   { "run": "<dir name>", "title": "<what changed, few words>",
     "pairs": [{ "id": "reader-epub", "title": "Reader: EPUB", "golden": "reader-epub-golden.png",
                 "current": "reader-epub-current.png", "summary": "<what changed, what is still off>" }],
     "questions": [{ "id": 1, "text": "<product decision>", "options": ["<a>", "<b>"], "default": "<your recommendation>" }] }
   ```
   A before/after pair uses `"before"` and `"after"` in place of `"golden"` and
   `"current"`; the page then labels it Before/After.
   Questions are only for product decisions you could not settle from the
   sources of truth. Always give a recommended default.
3. Start it detached: `node tools/review/serve.mjs <dir> --notify --detach`
   It moves itself into its own session (so cleaning up your background jobs
   cannot stop it), writes its link to `<dir>/server.log`, sends the link
   through ntfy (Tailscale address when available), takes the next free port if
   7790 is busy, and stops itself after 24 hours. It is the only server you may
   leave running after a run: never stop it during cleanup, and never restart
   one on resume.

**At the start of every run, and before starting each task or DAG node of a
long-running run**, read `feedback.json` in the newest `.mlearn/review/*/` that
has one (also when its status is still "draft"). Feedback that arrives during a
run is picked up at the next node boundary; never abandon a node halfway for it.
Apply review feedback that has not been applied yet (RESUME.md records which
reviews were applied).
It holds:
- `questions`: the chosen option per question; a non-empty `note` overrides it.
- `pairs.<id>.verdict`: "ok", "needs-work" or "skip".
- `pairs.<id>.regions`: boxes with `on` ("golden" or "current", or "before" or "after"), position as
  fractions of the image (`x`, `y`, `w`, `h`), `category` (missing, extra,
  position, spacing, typography, color, state, text, bug, idea), `scope` and `note`.
- `ideas`: free-text ideas for later. These, regions with category "idea", and
  an `overall` note that proposes a new feature go to `docs/product/BACKLOG.md`
  (with the screen and a crop description for marked ones). Never build them.

Crop each box from its image to see exactly what was marked. Group the marks by
category before fixing anything: several marks usually share one cause. For
scope "everywhere", fix the shared owner (text role, surface role, a
`@mlearn/ui` component, a layout owner), never the one screen, then check every
surface that uses it. Record in RESUME.md which review you applied, and publish
a new review of the result.

## When blocked, and when done

- Never stop to ask a question. Write what you need and why to
  `.mlearn/RESUME.md`, then continue with everything that does not depend on it.
  Missing model downloads, API keys, permissions or hardware are logged and
  skipped, never reported as success.
- A product decision (behavior, placement, scope) is the maintainer's. Log the
  options in RESUME.md; make ordinary implementation decisions yourself.
- Keep RESUME.md short and current: what is done, what is blocked and on what,
  what is next. It is a checkpoint, not a report archive.
- When you finish the task, or everything left is blocked on the maintainer,
  send a notification with the same report you print at the end: a title with
  the verdict, and a body readable on a watch.

  ```sh
  curl -s -H "Priority: high" \
    -H "Title: mLearn: <done | blocked | failed> - <task in a few words>" \
    --data-binary @- "ntfy.sh/${NTFY_TOPIC:?NTFY_TOPIC is not set}" <<'EOF'
  <item>: PASS|FAIL <commit> - <one line: what changed for the user>
  <item>: ...
  Needs you: <decisions or blockers, one line each, or "nothing">
  Next: <next action, or "none">
  EOF
  ```

  One line per item, plain text, under 3,000 characters. Commit hashes and
  measured numbers are fine; no code, file contents, paths outside the repo,
  secrets or private text. If the notification fails, note it in RESUME.md and
  continue.
- Legacy code worth removing: flag it in RESUME.md rather than silently deleting
  it.
