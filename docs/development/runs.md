# Long unattended runs

How a run works on the build machine without a person watching. A run gets its goal from a brief; this file is the part that is the same for every run.

## The machine

The build machine is a MacBook Air with 16 GB of memory and little disk space.

- Read, edit and plan in parallel. Heavy work goes through **one build lane**: `~/dev/mlearn-lanes/lane-lock.sh`, one build, test suite, inference or device run at a time. Cargo may use its usual parallelism inside the lane while memory pressure stays normal.
- Before adding a parallel agent, check free memory and swap. Stop adding when either is under pressure.
- Keep at least 30 GB of disk free. Below that, pause and remove build caches and test profiles between passes. Never delete `target/`, build outputs or test binaries while something builds.
- Never start or restart emulators, simulators or servers when a run resumes. Shut device runs down afterwards. Stop only processes you started, by their PID, never by name.
- Keep command output bounded.

## Judging UI

After any step that changes UI, a separate agent with a fresh context judges it by the critic procedure in `DESIGN-RUBRIC.md`.

1. It first proves that what it captures runs the commit under review.
2. It puts each screen next to its approved screenshot and lists every visible difference before measuring anything.
3. It renders the affected screens and the gallery at 1280 and 390 pixels, with hover, pressed, focus and disabled states forced, and drives each screen into its failure states. It opens every image it made.

Blocking findings go back to the builder, at most three rounds; after that the step is blocked. Only screens that passed go to the maintainer.

No ChatGPT model builds or judges UI. When the Claude quota is used up, wait for the reset instead of switching models.

## Reviews with the maintainer

`tools/review/` is how the maintainer reviews UI from a phone or a laptop. It shows pairs of screens, and he draws boxes on problems and tags each with a kind and a scope. This replaces UI questions in text.

**At the end of a run that changed UI**, publish a review:

1. Make `.mlearn/review/<YYYYMMDD-HHMM>-<topic>/`. For each changed surface, capture the real app in the state of its approved screenshot: `<id>-golden.png` (a copy of the approved one) and `<id>-current.png`. A surface without an approved screenshot gets `<id>-before.png` and `<id>-after.png` instead. A before picture is never labelled golden.
2. Write `manifest.json`:
   ```json
   { "run": "<folder>", "title": "<what changed>",
     "pairs": [{ "id": "reader-epub", "title": "Reader: EPUB", "golden": "reader-epub-golden.png",
                 "current": "reader-epub-current.png", "summary": "<what changed, what is still off>" }],
     "questions": [{ "id": 1, "text": "<product decision>", "options": ["<a>", "<b>"], "default": "<your recommendation>" }] }
   ```
   A before/after pair uses `"before"` and `"after"`. Questions are only for product decisions the sources of truth do not settle, always with a recommended default.
3. Start it detached: `node tools/review/serve.mjs <dir> --notify --detach`. It sends its link, picks a free port, and stops after 24 hours. It is the only server you may leave running: never stop it during cleanup, and never restart one on resume.

**At the start of a run, and before each step of a long one,** read `feedback.json` in the newest `.mlearn/review/*/` that has one, also while its status is "draft". Apply what has not been applied yet, and note in the resume file which review you applied. It holds:
- `questions`: the chosen option for each question; a non-empty `note` overrides it.
- `pairs.<id>.verdict`: "ok", "needs-work" or "skip".
- `pairs.<id>.regions`: boxes with `on`, a position as fractions of the image (`x`, `y`, `w`, `h`), a `category` (missing, extra, position, spacing, typography, color, state, text, bug, idea), a `scope` and a `note`.
- `ideas`: ideas for later. These, boxes of category "idea", and an overall note that proposes a feature go into `docs/product/BACKLOG.md`. Never build them.

Crop each box to see exactly what was marked. Group the marks before fixing anything, because several usually share one cause. For scope "everywhere", fix the shared owner, never the one screen, and then check every surface that uses it.

## When something is unclear, and when you are done

- **Don't stop to wait for an answer, and don't work around a contradiction either.** If the brief, the plan and the code disagree, take the choice closest to the plan, mark it DEFAULT in the resume file and the report, and go on with everything that does not depend on it. A contradiction in the design goes to the top of the report.
- Missing downloads, keys, permissions or hardware are written down and skipped, never reported as success.
- A product decision, meaning behavior, placement or scope, belongs to the maintainer. Write down the options. Ordinary implementation decisions are yours.
- Keep the resume file short and current: done, blocked and on what, next. It is a checkpoint, not an archive.
- When the run is finished, or everything left waits for the maintainer, send one notification with the same report you print at the end:

  ```sh
  curl -s -H "Priority: high" \
    -H "Title: mLearn: <done | blocked | failed> - <task in a few words>" \
    --data-binary @- "ntfy.sh/${NTFY_TOPIC:?NTFY_TOPIC is not set}" <<'EOF'
  <item>: PASS|FAIL <commit> - <one line: what changed for the learner>
  Needs you: <decisions or blockers, one line each, or "nothing">
  Next: <next action, or "none">
  EOF
  ```

  Plain text, one line per item, under 3,000 characters. Commits and measured numbers are fine. No code, file contents, paths outside the repository, secrets or private text. If it fails, note that in the resume file and go on.
