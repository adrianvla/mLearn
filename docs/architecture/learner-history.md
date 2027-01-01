# Learner history

mLearn stores what happened, once, and never changes it. What the learner knows is
worked out from that, and can be thrown away and worked out again.

Types and rules: `crates/core/src/history`. Tables: `crates/storage`. The worked
examples are tests in `crates/core/tests/history.rs`.

## Words

| Word | Meaning |
|---|---|
| **Dot** | Anything a language package names: a spelling, a sound, a meaning, a rule, a movement. The core knows only its name |
| **Link** | One ability between two or more dots. Its places are called **ends**, and the package names them |
| **Link and end** | `link>end`: the link, and the end that was asked for. Understanding a word and finding it are two ends of one link. This is the only thing knowledge is about |
| **Event** | One thing that happened, saved once |
| **View** | Anything worked out from events. It can always be deleted |

`>` and `#` are reserved in names, and so is `@` at the start. Otherwise the core never
looks inside a name. No kind of link, script or language is known to the core.

## Events

The list is closed. A new kind, or a new meaning, gets a new number.

| Kind | What happened |
|---|---|
| `answer/1` | The learner answered something |
| `meeting/1` | Something was in front of the learner: what they met, looked up and replayed, and what the solution of a question showed |
| `say/1` | The learner told mLearn something: Known, Unknown, taking that back, "that is wrong", a hook, a mix-up, a bad question |
| `edit/1` | Something saved is undone, corrected, chosen or erased |
| `pick/1` | mLearn chose something, or chance did |
| `sync/1` | Two devices spoke, and how far their clocks were apart |
| `def/1` | What a link meant in the release that was used. Saved with every answer, tap and look-up, once for each release |

**Not everything is written yet.** These are defined, checked and passed on, but nothing in the
app records them: `sync/1`; a hook or a bad question in `say/1`; choosing
or erasing in `edit/1`; hovering in `meeting/1`; pauses in `answer/1`.

- **A missing field was not recorded. An empty list means there was none.** `null` is refused.
- **The environment** says where it happened: `review`, `practice`, `assessment`, `word_sync`, `reader`,
  `watch`, `messenger`, `knowledge`, or `outside` for another program, which the origin names. An event
  keeps a name that only a newer version knows, and counts all the same.
- **An answer names its links, what was shown, what help was there, what the learner
  really answered, how long it took and who judged it.** A judged part needs one link,
  several together (`all`) or alternatives (`any`). A link used twice has numbered uses.
- **A scaffold** says which links it gave away, wholly or in part, and when. The same type goes from
  the package through the history to the brain. An event keeps the name of a kind that only a newer
  version knows, and what it gave away counts all the same. In Review only what was there before the answer was
  shown is help. An answer that was shown helps with the same card for an hour.
- **What a learner typed about a mix-up is two events:** the text, and the word it was taken for. Undoing
  the second leaves the first.
- **A recording that was not played to its end** (`cut_short`) is no scaffold, but the answer says as
  little as one with help.
- **A meeting** lists what was there with its places. Several places are scattered, a
  place with no length is invisible, and entries can be built from other entries.
- **Places** in text count UTF-8 bytes, places in time milliseconds.
- **Letter shapes.** The same character can have another shape in another language. A package names
  the writing of its texts as a language tag, and `writing` keeps it: on everything shown (`cue`, the
  options of an answer, what a link meant) and on a meeting. It says what the device really drew.
  Missing means that nobody claims a shape: a sound, the learner's own meaning, the print of a page
  image, a package that names no writing, a device without a font for it, or a text that was drawn
  again in other shapes while it was in view, which stays one meeting. Nothing reads it yet,
  and it never makes something known: a link of another language is another link.
- **One check** (`Event::parse`) covers every way in: made here, imported or received. An
  event is at most 1 MiB. What fails is kept and passed on, but not read.
- **The text of an event is stored as it was first written** and is never written again.

### What the app records as a meeting

Watch, Reader, Messenger and Knowledge report which text is in view. It becomes one event when
it leaves the view, with its words, what was looked up and what was played again.

Until then it is kept beside the history (`kept_meeting`) and brought up to date, because an app
that is ended cannot send anything any more. When the app starts, what is still kept becomes an
event. The command names the meeting both times, so it is saved once.

- A text in view for less than half a second, without a look-up or replay, is left out.
- Going back in a film by 0.3 to 60 seconds is a replay. More is looking for another scene.
- What the learner wrote in a conversation is left out. A line of the open transcript counts
  only if a word in it was looked up.

### Reviews from Anki

Each past review is one answer, judged by another program. What the front of the card showed
decides the link: text tests reading, a sound alone tests hearing, the meaning alone tests finding
the word, both together prove neither one alone, and a front that already held the answer proves
nothing. Whatever else the front gave away is recorded as help: the sound beside the word wholly,
a sentence around it in part. What a template writes on every card is no part of the note. If
nobody knows what the front showed, the review is kept and claims no single link. A hint on the
front may have been opened or not, so the help is missing there and not empty.

Anki does not say when the look of a card changed. So each review keeps the front, with the help it gave,
that its note type had when the review first came here. A new front counts for the reviews that come
with it, and reading a review anew never gives it another one.

A note that is certainly about a word of a package counts for the links of that word, and one that
is not counts for its own card. If the word is certain and its meaning is not, the answer names the
links of all its meanings together, so it proves none of them alone.

**A review can be read anew**, because the learner sets a note type up in another way or a package
arrives or changes. The answer keeps its name, its date, its rating and its card, and gets a new
text. `read` in its origin says which reading it is: a number that grows, and a name for the setup and
the package. The later reading counts on every device; if two devices read anew at the same time,
the name decides, for all answers of a note alike. The setup itself travels as a decision of the
learner. The later decision counts for all notes of the type in that deck, so answers that came from
another device with a different setup are read anew. A review that a reading leaves out stays with its
rating and counts as not judged. What Anki gave is kept as it was, so nothing has to be imported
a second time.

### Identity

An ID is 128 bits made from the event's origin. The same origin always gives the same
ID, so these are each stored once:

- a command that is tried again,
- a review imported twice, from a file and from a running Anki, or on two devices,
- a definition that two devices wrote.

If two devices hold different texts under one ID, the text with the smaller hash counts
on both. Only a review from another program has an order before that: its later reading.

## How events are read

1. **Order.** Events about a link go by their time. An event made here counts later than
   everything this device already had about the same link, whatever its clock says: `w`
   holds that moment, for each link that needs it. An import keeps its own date. Equal
   moments go by installation, number and ID.
2. **Changes.** The last undo or correction of an event wins, whichever device made it. A
   correction starts from the original answer and keeps its moment, its time and its help.
   So a corrected slip stays in the history and never counts. Changing one's mind is a new
   event, not a correction. Erasing always wins, and the erased content is deleted.
3. **What a part proves.** Links that were given away are removed from what the part
   needed. If nothing is left, nothing is proved. If one link is left, it gets the result.
   If several are left, the result belongs to them together and to none of them alone.
4. **Clear evidence** about a link is a right or wrong answer without help. "Only just" and
   "partly" are near misses. An answer that does not say whether there was help is not clear
   either, and neither is a right answer that was worked out or lucky. If the package and the
   learner judged the same answer, the package counts.
5. **The newest clear evidence wins**, for that link only. Every answer shows the solution, so
   within an hour of an answer about the same link only a miss is evidence. A right answer that
   soon counts as helped: it neither sets nor renews a state. "How long ago" is told by the own
   time of both events, never by the order they arrived in. So a word that was missed and then
   answered right in the same Review stays Unknown until a later answer. The answer is saved as
   it is, and the brain counts it with its true time. The hour says what an answer is worth. It
   never says when Review asks again: see [knowledge.md](knowledge.md#forgetting).
6. **Meetings** never change what the learner knows.

### The five states

| State | Shown as | Where it comes from |
|---|---|---|
| Untracked | grey | no clear evidence |
| Known, Unknown | Known, Unknown | the learner said so, or rated their own answer |
| Inferred known, inferred unknown | Known?, Unknown? | the package checked the answer, or another program brought it |

The "?" means "from mLearn, not from you", and never how sure mLearn is. Taking a word
back leaves the state the answers give. "That is wrong" leaves Untracked until something
new happens.

**Whether something is known now is never stored.** The views hold what happened last and
when. How much has faded since is worked out for today, by whoever asks.

## Names over time

Events keep the names they were saved with. A package lists which names mean exactly the
same (`Lineage`), and those are read as one link. The store learns such a pair when the
package first mentions it, and joins what the views hold under both names. A meaning that splits is not listed: the
old link keeps its state, and each half is Untracked until the learner meets it. A name
never changes its meaning and is never used again.

A question on a saved item without a dictionary entry gets a link named after that item.
Its definition holds only the name of the item, so that erasing the item leaves nothing behind.

## Tables

| Table | Permanent | What it is for |
|---|---|---|
| `event` | **yes** | Arrival number on this device, ID, text |
| `about` | no | Finds the events about a link, a dot, another event or a session |
| `state` | no | The newest word and the newest clear answer for each link |
| `last` | no | The latest moment anything counts for a link, needed to save the next event |
| `answered`, `result` | no | Each answer and what it showed for each link, for Review and Progress. Answers copied from another program are among them |
| `copied` | no | Finds the answers another program brought for a saved item |
| `alias` | from packages | Which names mean the same link |
| `here` | one row | This installation's name, its next number, and which rules made the views |

What the learner probably manages now, and what is worth asking, is worked out in memory from the
events by one owner (`crates/runtime/src/learner.rs`). It has no table here. What packages said
about cards is kept beside the profile in `brain-cache.sqlite3`, which may be deleted at any
time and is in no backup and no sync. No date is planned for any question.

**There is one writer.** An event, its index rows and its effect on `state` are saved in one
transaction. The newest event on a link needs only one row of `state`. Anything else, such
as an undo or a late arrival, works the link out again from its events. Both ways use the
same functions and must give the same result.

A profile made by another storage version is not opened. The app says that a new one is
needed.

## Two devices

Devices exchange events and nothing else about the learner. Each sends what the other has
not received, by its own arrival number. The direct route and the relay count separately. What
was left with the relay counts only when the other device has confirmed it; what the relay lost,
for example after 14 days, is sent again. Nothing compares the two whole histories yet. An event is usable as soon as it arrives. If the target of
a change is missing, only the change waits.

A restored or copied profile takes a new installation name before it saves anything, so two
installations never share numbers.

**What no rule can decide:** when two devices that have not spoken say opposite things, only
their clocks can tell which was later.
