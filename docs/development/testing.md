# Testing and verifying

## Which tests to run

- **The cheap checks run every time**, before every push: `npm test`, `npm run typecheck`, `npm run lint`, `npm run check:gallery`, `npm run check:contracts`, and the Rust tests of the crates you touched.
- **The expensive tests are chosen**: the Playwright suite in `tests/web` (each native test starts a real runtime), desktop end-to-end and mobile flows. Locally, run the ones your change affects. CI runs all of them.
- Every expensive test has surface tags in its title (`@reader`, `@watch`, `@inspector`, `@messenger`, `@review`, `@knowledge`, `@material`, `@settings`, `@home`, ...). `tests/web/affected.json` maps source paths to tags: `npx playwright test --grep "@reader|@watch"`.
- **A change to a shared owner affects every surface that uses it.** That includes `packages/ui`, `packages/theme`, `crates/core`, `crates/runtime`, `crates/storage`, the text with words that can be opened, and the Inspector. Run every tag that uses it. The most common defect here is a fix that works on the screen where it was made and nowhere else, so when unsure, run more.
- A new expensive test gets its tags and its line in the map in the same commit.
- Measurements, visual captures and tests that are being fixed are tagged `@nonblocking`. They run in a separate job that reports but cannot fail. A flaky test is fixed or deleted within the run that found it.

## What to test

- A test earns its place by protecting a contract, a reproduced bug or a boundary that matters. There are no targets for coverage or numbers of tests. Merge tests that protect the same thing.
- **For a bug, see it fail first.** Write the test, watch it fail without the fix, then fix.
- Assert what can be observed: behavior and state. Not call counts, copied logic, source text or whether a file exists. Architecture checks in `tools/checks` are the exception, and they need an allowed and a forbidden example each.
- At persistence boundaries, use real temporary storage and the real serializers. Mock only providers outside our control. Fixed clocks and seeds. Wait for an event or a bounded condition, never for a fixed time. No public CDN, paid model or private profile in normal tests.
- Layout tests check visibility, containment, focus, keyboard and input methods, scrolling and touch targets, not pixel values.
- Where the compiler can catch something, prefer a test that must fail to compile over a runtime test.
- **Never skip, weaken or rebaseline a test to get green.** A later green run of something else does not erase a failure.

## Before calling something done

| Change | While working | Before done |
|---|---|---|
| Documents | paths and references | nothing else |
| Rust domain or storage | the crate's tests | a real flow through storage, including a restart |
| Shared UI | typecheck, lint, affected interaction tests | wide and narrow layouts, native where the platform matters |
| Contracts, FFI, build | codegen, check:contracts, affected builds | iOS and Android builds and the affected native flow |
| Hot path or lifecycle | a measurement before and after | a long session watched for leaks |

- Done means the learner's path works from start to end on the real Rust runtime, natively where it is UI, with saving, restart, cancellation and failure, no console errors and no known open bug.
- **UI is checked by looking.** Capture the real app in the same state as the approved screenshot, with realistic content, before and after, at the same width, text size and state. A passing functional test is not a picture.
- Browser tests do not prove native behavior, and a simulator does not prove a device.
- Somebody else judges the work: a different model from the one that wrote it, starting from the goal and not from your summary. Code reviews and the gate use ChatGPT models. How the UI looks is judged by a Claude model.
