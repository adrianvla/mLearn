# Ideas for later

Maintainer ideas that are not requirements yet. Agents record ideas here and
never build from this file unless the prompt names an entry. When an idea is
accepted, move it to FEATURES.md as a requirement and delete it here.

## 2026-12-13 — General tooltip mechanism / component health menu

> a general tooltip mechanism is a good idea, that would double as a health
> menu for items and components for inexperienced users.

Source: review note in `.mlearn/review/20261213-notify-test` (Reader EPUB).

## 2026-12-13 — Watch chrome hides on mouse inactivity

> If this is hidden when the UI hides (mouse inactivity) then it's ok. If not
> then it's a bug

Watch has no inactivity hiding today; the top bar (Home and the source title)
and the player bar stay visible. Source: review note in
`.mlearn/review/20261213-review1` (Watch, mark on the title beside Home).

## 2026-12-14 — Anki: detect decks and their fields instead of one configured deck

> should autodetect. The problem is that users may have LOADS of decks, and each deck must have its own respective fields. So mLearn will instead of using 1 deck have a sensitivity list for decks, or classify them by language. Imagine the user has a chinese deck, 3 japanese decks and one chemistry deck. The one that will be excluded will be the chemistry deck. The chinese one will have its language set to "chinese" in mlearn and for the 3 japanese decks same thing. Then for each of the decks' note types (imagine 2 of the japanese decks share the same note type), you configure such a thing. Typing out fields by yourself is risky so a Select will do the job perfectly.

Today Settings > Import and export holds one AnkiConnect address, one deck and one
note type with three field names. Source: review mark (idea) in
`.mlearn/review/20261214-0448-m16`, pair "desktop-anki", on the connection form
(address, deck, note type and field inputs).

## 2026-12-14 — Package-checked assessments beside self-grading

> self-graded must also be an option. But packages should offer assessments
> (automatic mock tests, e.g. JLPT is an MCQ so grading it automatically is
> easy, some packages may even use an LLM to grade you for example so anything
> is possible)

Today every package assessment is self-graded. The idea is a package-supplied
checked form (multiple choice, or a package-chosen grader) offered next to it.
Source: answer to question 1 in `.mlearn/review/20261214-1003-m12` (Plan assessments).
