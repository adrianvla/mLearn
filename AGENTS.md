# mLearn

mLearn is an app for learning a language by using it: watching, reading, chatting, and reviewing what came up along the way. It runs on macOS, Windows, Linux, iOS and Android from one codebase, works offline, and is free with the source available.

People who come to us have usually tried Anki plus a dictionary plus a browser extension, or a paid tool like Migaku. mLearn doesn't stop at a list of words you marked. It also works things out: what you probably know already, what you could understand next, and why you keep mixing two words up. That depth is why someone picks us, and it's the last thing to cut when something gets complicated.

## What makes mLearn special?

### 1. One brain

Everything a learner does feeds a single model of what they know, and every screen reads from it. Look a word up in a film, and the manga reader, the chat and tomorrow's review already know about it. A feature that keeps its own idea of what the learner knows breaks the product, even if it works.

Knowledge spreads through links. Knowing a few words with the same character says something about how a new one is read. Someone who reads Chinese starts Japanese with thousands of words half known, and the app should notice that by itself, on day one. This is what we built mLearn for. Treat it as the product and not as an extra: when you add something, ask what it could tell the brain and what the brain could do for it.

The model is allowed to guess, but it has to look like a guess. "Known" appears only when the learner says so. Everything mLearn concludes carries the "?", also a right answer it checked itself. We would rather show nothing than claim something we can't back up.

### 2. Any language

The app knows nothing about Japanese, German or any other language. Words, readings, scripts, levels, sounds and what counts as a word at all come from language packages, and meanings come from dictionaries that can be swapped. Somebody should be able to add a language we have never heard of without opening this repository.

### 3. The content stays in front

A learner is here for the episode or the book. We don't interrupt them, we don't quiz them mid-scene, and controls take up as little room as possible. Reviewing is where we ask questions.

That content is mostly not ours. People watch in a browser, read in some other app and chat somewhere else, and mLearn should be there too: a word anywhere on the screen can be looked up, and it counts the same as one looked up in our own reader.

### 4. People to talk to

The characters in Messenger are not tutors and not a chatbot with a costume. They live in a shared world, have their own past and their own relationships, and know only what they saw or were told. Talking to them should feel like texting someone you know, so nobody quizzes or corrects unless they were asked to. What the learner says there still tells the brain a lot, because it's the only place where we see them produce language on their own.

### 5. It belongs to the learner

Everything works without an account and without internet, on hardware people already own. What a person knows, reads and watches stays on their devices unless they send it somewhere themselves.

## How we like to work

We rewrote this app because the previous one became impossible to change. Most of that didn't come from bad code in one place. It came from good features that each solved the same problem privately. So the question to ask before writing something is less "how do I build this" and more "where does this already live, and why isn't it enough".

Prefer small functions that take values and return values, and build bigger things by combining them. If behaviour varies, pass the behaviour in. If a component needs its fifth boolean, it is probably two components, or a composition of smaller ones. Keep decisions in Rust and keep the UI a picture of them.

Let the compiler do the connecting. We use Rust so that forgetting something is a build error and not a bug report. One of a few things is an enum, matched completely, never a string. What every feature owes the rest of the app is a trait it has to answer. If you're writing a comment like "remember to also call this", or registering something by hand in a second place, stop and change the types so that it can't be left out. The same goes for TypeScript, where the types come from Rust.

One funnel for each thing, in the UI too. What depends on where something stands is worked out from where it stands, never picked by the caller: a control takes its material and height from the surface and the row it is in, a scaffold its default from the environment, text its language and writing from its source. Each concern has one owner and one path: one way to open a word, one page header, one row, one interpreter for what packages draw. Data stays typed from where it comes in to where it is shown: a string that stands for several things (a gloss with its examples and notes, a field name, a status word) is split into types where it enters. If two places choose the same thing, or a caller can pick a value that its surroundings already decide, the design is wrong, not the caller.

You'll usually be given a task, not the whole reason behind it. Read it for what the person wants to end up with. If the task and that goal disagree, or you find something nobody mentioned that will hurt later, put it at the top of your report instead of working around it.

When a name is wrong, rename the thing where it is defined and change every caller. Never wrap it in a second component or re-export it under the new name: that is how the previous app ended up with components on top of components.

We're not released yet. Change formats, delete things, rename things. Nothing needs a compatibility layer unless a real person's data depends on it.

## Vocabulary

These words have one meaning, in code, documents and reports. Don't use a synonym and don't use one of these words for something else. If you need a new word, define it here first.

**What can be known**

- **Dot**: anything a language package names. A spelling, a sound, a meaning, a character, a root, a grammar rule. It doesn't have to be text.
- **Link**: dots that belong together. A link can be asked from each of its **ends**, and a link asked from one end is an **ability**. Abilities are what a learner has or doesn't have. Nobody "knows a word" as a whole: reading 狭い and recognising it by ear are different links.
- **Island**: one word with all its spellings, sounds and meanings. 会う, 逢う and 遭う are one island.
- **Bridge**: connects a link of one island with a link of another, also across languages. It can help and it can confuse, and those are two separate strengths.
- **Inference**: working out one ability from others, for example a new reading from known characters. It gives a guess, never "Known".

**What happened**

- **Event**: something that happened, saved once and never changed or shortened. Everything else about the learner is a **view**, worked out from events, and can be deleted at any time.
- **Meeting**: something was in front of the learner while they read, watched or chatted, including what they looked up. It never proves anything.
- **Encounter**: the learner was asked something. One or more probes shown together, split only when one part would give away another.
- **Remembered, worked out, helped**: three different right answers. Only the first says that the ability itself is there.

**Asking**

- **Environment**: where the learner is, such as Reader, Watch, Review, a conversation or another app. It decides what is possible and what an interruption costs. It stores no knowledge.
- **Probe**: one thing tested. What is shown, what is asked for, and which abilities the answer says something about. The language package makes them, nobody writes them by hand.
- **Scaffold**: help on the screen that gives part of the answer away, such as furigana, a translation, sound or a picture.
- **Situation**: which abilities something needs, for example reading this sentence aloud. The package describes it.
- **Chooser**: the one place that decides what to ask next, or to ask nothing. There are no due dates and no pile of overdue cards.

**What we say about it**

- **Known, Unknown**: the learner said so. **Known?, Unknown?**: mLearn thinks so. **Untracked**: no data, which is not the same as unknown. The newest clear evidence wins.
- **Leech**: an ability where our guess keeps being wrong. A reason to change the approach, not to ask more often.
- **Mix-up**: two things this learner takes for each other.

**Who supplies what**

- **Language package**: how a language works. Its **plugin** is the program inside. **Dictionary pack**: what the words mean, in some other language. **Curriculum**: what somebody wants to learn and by when. It points at links and never changes them.
- **Capability**: something a package or a device can do, never something a person can do.

**The characters' world**

- **Sea**: the one world all characters live in. It goes on when nobody is chatting.
- **Room**: a lasting place in the Sea, for two or for a group. What happens there has happened, for everyone who was present.
- **Thread**: a side trip for practising or trying something out. It is gone afterwards, unless the learner **integrates** part of it into a Room.
- **Character**: one person, the same in every Room. Ending a chat doesn't end them, and a second chat doesn't make a second one.
- **Witness**: whoever was present when something happened. A character knows what they witnessed, what somebody told them, and nothing else.
- **Canon**: what the original film or book says about a character, up to where the learner has got. It is kept apart from what they lived through with the learner.
- **Director**: sets the scene. Who is there, what is going on, what everybody wants. Choosing who speaks next is not directing, call that the **next speaker**.
- **Dreamer**: works in the background and turns what a character lived through into memories and relationships, each with the event it comes from. It never makes things up.

A character's memory and the learner's knowledge are two different things. Neither is evidence for the other.

**Parts of the app**

- **Inspector**: the panel about one word. **Material**: what the learner saved, such as a word with its sentence, sound and picture. Review works without it. **Review**: the app chooses. **Practice**: the learner chooses. **Word Sync**: going through many words quickly to tell mLearn what is known. **Overlay**: our subtitles and Inspector over other apps.

Most of these words are for us. On the screen we say what a person would say: "question", not "probe".

## Make it work everywhere

Our most common defect is something that works where it was built and nowhere else. A word menu fixed in Reader stays broken in Watch; a list says one thing and the panel next to it another. Before calling anything done, walk this list:

- **Places a word appears.** Reader, Watch, Messenger, Review, Knowledge, and the Inspector that opens from all of them. A fix in one usually belongs in the shared owner.
- **Outside our windows.** The same Inspector and subtitles also appear over other apps and players, through one overlay that uses our normal components. Don't build a second version for it.
- **Kinds of source.** EPUB, PDF, images with text recognition, subtitles, transcripts, chat messages.
- **Languages.** Try Japanese and German, not only English. They differ in spaces, readings, inflection, word order and length. Then try `language-plugins/tide`, an invented sign language with no script, no sound and no words in the usual sense. It catches most of what we assume without noticing.
- **Interface language.** Every text a person can read comes from the text catalogue, including errors from Rust, tooltips and accessibility labels. German labels are long.
- **Platforms.** Desktop with a pointer, phone with a thumb. 390 px wide is the narrow check. Both themes.
- **The unhappy half.** Nothing there yet, still loading, failed, offline, not installed, cancelled halfway. Each one says what happened and what to do, right where the person is looking.
- **After a restart, and on the second device.** If it was saved, it's still there. If it syncs, it arrives, including the undo.
- **The way back.** Whatever can be turned on, added or claimed can be undone.

If your task drops or postpones one of these, or a whole unit of the plan, write down what the learner loses because of it. We once skipped a settings milestone and found out weeks later that translation, backup and recovery had been part of it.

## Four ways to hurt yourself

1. **Touching a real profile.** Development uses `net.kikan.mlearn.v3dev`. `net.kikan.mlearn` is somebody's actual learning history. Never open, migrate or clean it, and never put anyone's Anki collection into tests, logs or screenshots. Import tests use copies or invented decks.
2. **Trusting this Mac.** It has every font and draws Japanese shapes even when we forgot to ask for them, it is fast, and it is always online. If your change depends on fonts, speed, permissions or network, prove it in CI on another system.
3. **Merging schema numbers.** Two branches can both add schema 55 with different tables, and git will merge them without a word. After every merge that touches `crates/storage`, check the number and the migrations yourself.
4. **Running everything at once.** The build machine has 16 GB. One heavy build or test run at a time, through the lane lock. Stop only processes you started, by PID, and never delete caches while something builds.

## Where code lives

| Looking for | Go to |
|---|---|
| Who owns a concern | `OWNERSHIP.md`. Read it before you add anything, and add a line when you create something others will need |
| What the learner knows and what to ask next | `crates/brain` |
| Saved data | `crates/storage`. SQLite, owned by Rust |
| An action the app can perform | `crates/runtime`, with its contract in `crates/core`, then `npm run codegen` |
| Running a language package | `crates/language-host` for the limits, `crates/language-sdk` for authors, `language-plugins/` for the packages |
| Talking to the operating system | `apps/client/src/host`, and nowhere else |
| A screen | `apps/client/src/features/<name>`. Features see each other only through their `index` |
| A button, menu, panel or text style | `packages/ui`. If it's missing there, add it there |
| Colours, type sizes, surfaces | `packages/theme` |

## Read before you change

| Area | Document |
|---|---|
| What a feature must do | `docs/product/SPEC.md`, `docs/product/FEATURES.md`. If they contradict a newer document or decision, that is a finding: report it and fix the document |
| The learner model | `docs/architecture/knowledge.md`, and `docs/architecture/learner-history.md` for what is saved |
| Language packages and dictionaries | `docs/architecture/language-packages.md` |
| Anything visible | `DESIGN-RUBRIC.md`, `docs/product/screenshots/` |
| Tests | `docs/development/testing.md` |
| Commands, builds, git, CI | `docs/development/working.md` |
| Long unattended runs | `docs/development/runs.md` |

## Verifying

- Run the cheap checks before every push: `npm test`, `npm run typecheck`, `npm run lint`, `npm run check:gallery`, `npm run check:contracts`, and the Rust tests of the crates you touched. CI does the rest.
- For a bug, see it fail before you fix it. Keep the test only if it protects something no other test does.
- Look at what you built. Open the app, do what a learner would do, and look at the result at both widths. Fix what bothers you before handing it over.
- Someone else reviews it: a different model from the one that wrote it, starting from the goal rather than from your summary.

## Taste

- The brain may be as clever as it needs to be. Everything around it should be plain: adapters translate, storage stores, the UI shows. Easy to use means the brain did the work, not that the feature is gone.
- Power users are welcome here. When something is hard to find or hard to use, move it to where it's needed or let the app decide by default. Don't remove the ability.
- Interface text is short and names things the learner knows. No library errors, package IDs or engine names.
- Slow work happens when something is saved, not when it's shown.
- Fix the order of events instead of adding a timer.
- No comments that repeat the code. Explain a constraint the code can't show, in a line or two.
- If a rule here is wrong for what you're doing, say so in the report and explain why. Don't quietly break it, and don't quietly follow it into a worse result.
