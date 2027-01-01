# Working on mLearn

Commands, the development profile, git and CI. `AGENTS.md` says how we think; this file says how to run things.

## Commands

```sh
npm ci
npm run prepare:language-data   # once, online: WordNet and Japanese data
npm run dev:desktop             # catalog fixture :7780, Expo web :8081, Tauri
npm run dev:web                 # browser preview, no native backend

npm test                        # architecture checks, theme, client
npm run typecheck
npm run lint                    # ownership and boundary checks (tools/checks/policy.mjs)
npm run check:gallery
npm run check:contracts         # generated TypeScript contracts match Rust
npm run check:copies            # copied blocks this change adds; -- --keep lowers the baseline
npm run codegen                 # regenerate the contracts after a Rust boundary change
npm run build:web
npm run test:web                # Playwright and axe
npm run test:native             # builds the plugin and document Wasm, then the Rust tests
node tools/check-packages.mjs   # Rust packages outside the root workspace; --list shows what runs
```

Before `npm run test:web` in a clean checkout: `npm run build:plugin`, `npm run build:documents` and `cargo build --locked -p mlearn-runtime --example runtime_browser_qa`. Before Cargo checks of the runtime: `npm run build:documents`.

Mobile: `npm run prepare:ios && npm run ios`, `npm run prepare:android && npm run android`. These are Expo development builds, never Expo Go. Frame capture on Linux and Windows needs `ffmpeg` and `ffprobe` on `PATH`.

Every language package is built and tested in CI, also the ones with a workspace of their own. A package that no longer builds against the current core is a broken build, not a later task.

## Running the desktop app

Start `npm run dev:desktop` in the background with its output in a log under `.mlearn/`. Wait for the line `MLEARN_READY` with a timeout: it appears once the window has loaded and the Rust runtime has started. Never wait with a fixed sleep or by guessing from Cargo or Expo output. On a timeout, read the log and report the cause. If a window from an earlier start is still open, use it instead of starting a second one.

The development profile is `~/Library/Application Support/net.kikan.mlearn.v3dev/`. Never change that identifier to `net.kikan.mlearn`, which is a real person's learning history, and never read or write such a profile. Imports are tested against copies or invented data.

## Git

- Work on an `agent/**` branch, in steps that can be reviewed one at a time. You may push that branch to run CI. Never push another branch, force-push, merge, change a pull request, rewrite published history or throw away uncommitted work.
- Push work that builds and passes its local checks, in batches rather than every commit.
- Commit messages carry no AI attribution.
- The npm and Cargo lockfiles are authoritative. After a change to Rust boundary types, run `npm run codegen` and commit the generated contracts in the same commit. Generated bindings, XCFrameworks and native binaries are build outputs and are never committed.
- Never commit `.mlearn/`, media, profiles, Anki collections or secrets.
- Replaced code is deleted together with its tests, adapters and documents, in the same change that replaces it. Search the whole tree, tests included, first. Nothing is kept "for later" or behind an alias.

## CI

The workflows in `.github/workflows/` run on every push to `agent/**`: unit tests, typecheck, lint, the web suite, Rust tests, the contract check, desktop builds and end-to-end tests, and mobile builds. Locally, run the cheap checks and the affected expensive tests (see `testing.md`), and push to have the rest checked.

Wait for a run with `gh run watch <run-id> --exit-status`; find it with `gh run list --branch <branch> --commit <sha>`. Never poll. On failure, read `gh run view <run-id> --log-failed` and fix the cause. Save artifacts with `gh run download <run-id> --dir .mlearn/ci-<run-id>` when you need them. A failure that your change did not cause, such as a runner outage, goes into the resume file with the link. It is not ignored and not retried without end.

## Copies

The aim is one owner for each behaviour, not a low number. `npm run check:copies` shows where a change copies something, in CI as well, and the code reviewer reads that list on every review.

- **Each copy it lists is either merged into one owner or explained** in one line in [copies.md](copies.md). It fails only when there are more copies than before and nobody said why.
- **A cleanup lowers the baseline:** `npm run check:copies -- --keep`, committed with the cleanup.
- **Hiding a copy is worse than having one.** Renaming variables, splitting a block, or turning code into data for a small interpreter, a template, a macro, another language or another file type so that the check no longer sees it all count as the copy they hide. The check finds only some of these, so the reviewer looks for them.
- **A false alarm is settled in the settings** at the top of `tools/checks/copies.mjs`, for all files of that kind, never by an exception for one place. Generated files, fixtures, lock files and vendored code are left out, and a test needs a longer block than code does.

## Performance

- Measure the normal `npm run dev:desktop` start and an optimized build, with the same package and data. Trace from the learner's action to a usable result, split into queue wait, package start, resource reads, package calls, storage, IPC and first render.
- Rerenders, pointer movement, progress ticks and unchanged subtitle lines never start a language package again or repeat an analysis. Cache what cannot change by source, content and package, with bounded memory.
- Never remove a fuel or memory limit, authentication or cancellation to win a measurement, and never move a delay to startup and call it fixed. A change that buys about 10% with lasting complexity is not worth it.
