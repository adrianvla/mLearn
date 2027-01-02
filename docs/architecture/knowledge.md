# The learner model

How mLearn works out what somebody knows, and what it does with it. What is saved, and how, is in
[learner-history.md](learner-history.md). Where another document says something else, this one is right.

The words are those of `AGENTS.md`, section Vocabulary. A rule marked *(proposed)* has not been
confirmed by the maintainer: it may be challenged with a reason or a test, in a report. Nothing here
is changed by quietly building something else.

## In one line

**mLearn is a running copy of the language in somebody's head, not a map of what they know.**

People get fluent mostly by watching, reading and talking about things they enjoy. Each of them runs
their own version of the language, with their own strengths, gaps and extras, and every episode
changes it. mLearn runs a copy and keeps correcting it:

**guess the learner → pick what is next → they watch, read or answer → see what happened → correct
the copy → guess again**

Two things are learning: the learner learns the language, and mLearn learns the learner. It does so
in the background, so it rarely has to interrupt. It is not Anki.

## The model

**1. Dots.** Anything the language package names: a spelling, a sound, a meaning, a character, a
root, a grammar rule. The core knows none of these kinds. A dot need not be a piece of text: it can
be scattered, interleaved, invisible, or no text at all.

**2. Links.** For each kind of item the package lists the few things that can be known about it.
Only these are stored, and the list stays short. For a Japanese word:

| Link | 狭い, for somebody who knows it only by ear |
|---|---|
| sound – meaning | known |
| sound – melody | known |
| spelling – meaning | missing |
| spelling – sound | missing |

German adds gender and plural, Russian adds stress and the partner of the other aspect, and an
unwritten language has no links with a spelling. Grammar rules are items with a short list of their
own.

A new kind of link is added only if it can be wrong while the rest is right, and if storing it
separately predicts real answers better.

**A link is asked from one of its ends, and that is an ability.** Hearing せまい and understanding it
is not the same as wanting to say "narrow" and finding せまい: somebody can pass the highest exam and
not speak. An ability counts only once there is evidence for it. It also has a speed: slow recall can
be enough for reading and too slow for live speech, and a situation says how fast a part is needed.

**3. Bridges, with strength.** 苗字 – みょうじ – 名字, 文体 through 文 and 体, *Papa·s·hand·schuhe*,
записать through писать.

- A bridge says which part it helps with: sound, meaning, or only as something to remember it by.
- It can say where it holds: a region, a politeness, a period. The melodies of Tokyo and Osaka are
  both right in their place.
- The package gives a strength to start with, and the learner's answers change it for them. Russian
  prefixes often help, German inseparable ones (*nehmen, vernehmen, benehmen*) may not. An unknown
  strength counts as zero.
- "These pieces are related" never means "the whole is known".

**4. Remembered or worked out.** For each ability mLearn keeps two chances: that it is remembered,
and that it can be worked out from what else is known. Working out is inference. It gives a guess.

**5. Situations.** An environment, a probe when something is asked, and the scaffolds showing. A
situation only says which abilities it needs, together or as alternatives, and which it gives away.
Furigana gives away the sound, a sentence part of the meaning. A situation is never stored as
knowledge.

| Language | Situation | What it needs |
|---|---|---|
| German | say *den Tisch* | the word and its gender, and the rule for the case |
| Russian | say *я сделал* | the partner of the other aspect, and the rules for choosing it and for the past |
| Japanese | understand 食べた by reading | spelling – meaning, or spelling – sound – meaning, and the ending of the past |

**The test for every new example: if it needs a sixth idea, the model is wrong.**

## Islands and bridges

An island is one word with all its spellings, sounds and meanings. 会う, 逢う and 遭う are one
island. Bridges connect links of one island with links of another, also across languages. The whole
language is one connected graph.

| Bridge | Example | What may cross it |
|---|---|---|
| Same sound | 橋 – 箸 | The sound may be recognised. Never the meaning. Mix-ups happen here too |
| Shared part | 文脈 – 文体 | A guess at the reading, with a hint of the meaning |
| Similar meaning | synonyms | Almost nothing. A related meaning is not a known word |
| Grammar | 増える – 増やす | A guess, through the rule |

**Inside an island, knowledge is shared where the link is the same. Across a bridge only a guess
crosses, never "Known".** A lucky guess is saved as worked out, not as remembered.

**A bridge has two separate strengths, because it can help and it can confuse.** Knowing 文脈 helps
to guess 文体. And mLearn can see that two words are easily mixed up before it happens, and show the
difference. The package gives the first guess for both, and the learner's own mix-ups change it.

## The same functions, other numbers

Everything can influence what it is linked to, in both directions, and mLearn learns how much for
each person. Hearing a word can help one learner to spell it and do nothing for another.

- **One model, personal numbers.** Everybody runs the same functions. What differs is how much each
  kind of link helps or confuses, in each direction, and how fast it is forgotten.
- **For a kind of link, not for each one.** There are too many to learn every one separately.
- **Start from the average, move with evidence.** The fewer answers, the closer to the start.
- **Nothing is final.** What somebody knows changes with every answer and every day. How they learn
  drifts slowly: older answers count a little less, as much less as predicts later answers best. The
  default is slow.
- **The change can be seen.** A graph shows how learning itself changes, not only how many words are
  known. It says so when there is too little data.
- **Never a label.** mLearn does not ask about, guess or show conditions or types of learners. It
  only learns numbers from answers, and they stay on the learner's devices.
- **No echoes.** If A supports B and B supports A, they do not push each other up. Only real answers
  travel along links, never a guess made from a guess. *(proposed)*
- **An influence is not a cause.** Two things may only tend to be known together. It is used if it
  predicts later answers better. *(proposed)*

## What watching and reading do

They change the learner, although they prove nothing. So a meeting is saved, separately from what is
known: what was there, looked up and replayed, and which scaffolds were showing. It is kept in full,
because it cannot be recovered later.

**A look-up is ambiguous.** It can be habit, a check of something known, not knowing, or the pointer
passing by.

- Alone, it never raises or lowers what mLearn thinks is known. *(proposed)*
- mLearn never decides "that was only a check" because it already believed that the word is known.
  Then it could never find out that it was wrong. *(proposed)*
- Later answers show what the look-ups of this learner usually mean. If they look up everything, one
  says almost nothing. *(proposed)*
- Switching windows, stepping away or an accident never counts as struggling. Speed is compared with
  what is normal for this learner, never with others.
- Once the meaning was shown, an answer soon after counts as helped. *(proposed)*
- Not looking something up proves nothing either. It may have been guessed, or not have mattered.

**Predicting answers well does not show what teaches.** When two choices look equally good, mLearn
sometimes picks at random and compares later. It never picks what it expects to be worse just to try
it. *(proposed)*

## Choosing what is next

One chooser serves Review, Reader, Watch and conversations. They differ only in environment. There
are no due dates, no scheduler and no pile.

**One encounter, not many small questions.** Everything that fits together is asked together, and
each ability is still saved separately. An encounter is split only when one part gives away another,
such as hearing 感じ and then being asked how it is read. A weak ability can be the reason why a word
is chosen. It does not shrink the question to that ability.

**No weights to tune and no panel of settings.** Everything is measured in one unit, study time
*(proposed)*:

> How much study time does this encounter save later, for each minute it takes now?

- **Teaching** saves time when it brings the goal closer or opens up other words.
- **Finding out** counts only if the answer would change what mLearn does next.
- **Costs** are minutes too: answering, the interruption, and the risk that the learner stops.
- It is a prediction, so it is checked against what happened. An early one is rough and is never
  shown as precise.

**Rules**

- "Ask nothing" is always a candidate. While watching, it should usually win.
- Choose again after every answer. The order is never fixed in advance.
- An encounter does not spoil the next one.
- A right answer with a scaffold proves only what the scaffold did not give away.
- A new or missed word can come back in the same Review, with other questions between, until it is
  answered well. Nobody sets steps or times. A right answer a minute after seeing the solution says
  little about next week: it moves the chance little and never gives "Known?".
- The learner always chooses what to watch or read.

**Difficulty is personal and depends on where a word was met.** Frequency and exam level are only a
first guess.

**Goals are said in plain words,** also several at once: an exam in December, chapter 4 by Friday.

- A deadline changes what is worth asking, never what mLearn believes is known. Moving it back undoes
  the rush and loses nothing.
- With weeks to go, unknown words that will come up are first. In the last days, only what can still
  stick is worth it. *(proposed)*
- Passing an exam is not the goal by itself. People pass and cannot say a word.

### What is learned here, and what stays fixed

Learned from each learner, with its doubt: how fast every kind of ability fades, what another try soon
after a miss and after a right answer brings, how far their own rating can be trusted, and how long a
question takes them. No number says when something is asked.

What stays fixed in the chooser, and why:

| Number | Why it is not learned |
|---|---|
| Nothing is tried out in the last 14 days of a goal | What a try shows comes days later, so the learner would pay for it and get nothing back |
| Within one sitting, another try has to bring 6 chances in 100, close to a test 2 in 1,000 | It is where Review ends, and it takes the time of a question that could bring more on another day. With a bar of 1 in 100 the made-up learners needed up to twice the minutes to their goals |
| A gain under 1 in 1,000 is none | Smaller than anything an answer could ever show |
| Two answers are "soon" after one another by half after two hours | It only says which tries are compared. What a soon try is worth is learned |
| A question is judged with up to two more answers after it, one and three days later | It is a way to look ahead, not a plan: the choice is made anew after every answer |
| Values closer than 1 in 100 are equal, and chance decides | Nobody can tell them apart |
| After a right answer, a soon try is expected to bring nothing at first, and half of what is learned about tries after a miss counts there too | Only where the learning starts. Their own answers move it |
| Nothing is asked twice in a row, unless ten seconds or the time of a question went by | Its answer is still before the learner. This is the only time that counts here, and it only matters when nothing else is left to ask |
| For an hour after its solution, a right answer proves nothing | It says what an answer is worth, not when to ask. An answer that was kept in mind looks like any other |

## Characters

They are people to talk to, not tutors. They give somebody shy an easy way to meet the language and
to produce it.

- **mLearn teaches, not the character.** One can be a tutor when asked. Otherwise nobody quizzes or
  corrects.
- mLearn may shape the situation so that a half-known word comes up naturally. The character does not
  mention it. *(proposed)*
- **This is where producing is seen.** Media shows what is understood, a conversation shows what can
  be said, which is the other end of each link. *(proposed)*
- Repeating a word that the character just used counts as helped. Not using a word proves nothing.
  *(proposed)*
- A character is no native speaker. Its sentences can be wrong, so they never become facts about the
  language. *(proposed)*
- Writing first, voice when the learner wants it. *(proposed)*

## Grammar

**Knowing a rule means being able to use it,** not to recite it. It is asked in sentences: choosing
between similar rules, filling a gap, saying it.

**A failed sentence has a cause:** a word, the rule, or the phrase as a whole. They are kept apart,
and a rule is not blamed for an unknown word.

A rule is a dot of its own, linked to the words that follow it. It can be known, half known or
misused.

**Rules are functions, and exceptions and fixed expressions are tables inside them.**

- **The table first, then the rule.** 増える gives 増やす, 衰える gives nothing. A more specific entry
  always wins.
- **Speaking runs the function forwards, understanding runs it backwards.** Backwards there can be
  several answers: かった may come from 買う, 勝つ, 飼う or 刈る. The sentence decides. If it cannot,
  mLearn asks.
- **A generator says what it accepts and what it gives back:**

| Generator | Accepts | Gives back |
|---|---|---|
| 〜たい | the stem of a verb | something that behaves like an い-adjective |
| 〜ている | the て-form | a new verb |
| 〜って言う | almost any sentence | a new verb |

- So they chain, って言って + は → って言っては → って言っちゃ, and they loop,
  行っていいって言っていいって言ってた.
- **The combinations have no end, so they are never listed.** mLearn takes apart what is really met.
  The pieces let the learner work out the whole, and a common whole can also be remembered.
- **Fixed expressions** are stored whole, because their pieces do not add up: わけにはいかない,
  気をつける. Some have slots: 〜ば〜ほど, しか〜ない.
- **The pair is a fact, the pattern only a guess.** 増える – 増やす is stored as a pair. "-える becomes
  -やす" is a pattern, and 衰える breaks it: 衰やす does not exist.
- **The package measures how far each pattern can be trusted,** from its own dictionary. Among common
  intransitive verbs with one character:

| Pattern | Holds for |
|---|---|
| 始まる → 始める | 52 of 61 |
| 変わる → 変える | 11 of 16 |
| 壊れる → 壊す | 26 of 111 |
| 増える → 増やす | 9 of 48 |

- **A form that the dictionary does not have is never shown or taught.**
- **Using a rule where it does not apply is a mistake of its own kind.** Whoever says 衰やす knows the
  word and the rule, and not the exception. The exception is what to show.
- **Lists set the order, not the truth.** Grammar lists for exams, like frequencies, say what to meet
  first. They never say what is known.

## Who supplies what

| | Language package | Curriculum |
|---|---|---|
| Says | how the language works: words, links, rules, exceptions | what to learn, in which order, by when |
| Made by | mLearn and people who know the language, once for each | teachers, schools, exam lists, or the learner |
| Example | *der Tisch*, plural *Tische* | the words of chapter 4, the dative, a test on Friday |

- **A curriculum only points at links.** It never changes a fact about the language and never says
  what is known.
- One language can have many, and they can overlap.
- A teacher needs no code. If a word of the list is not found, mLearn says so and does not guess.
- A school can add words and expressions in a layer of its own, without touching the package.
- There can be more than one standard. Swiss Standard German writes *Strasse* and says *Velo*. That
  is where a link holds, not a second language.

A package is made of tables for the facts and Rust compiled to WebAssembly for the work. On phones,
packages come with the app and are never downloaded as code. There is no Python in the app.
Generators are declared through the Rust toolkit, so the core knows what each accepts and gives back.
See [language-packages.md](language-packages.md).

## What a word is

**Spellings, sounds and meanings that belong together, with the combinations that the language
allows.** 遭う goes with "have an accident", 逢う does not.

- **One word:** 会う / 逢う / 遭う, 苗字 / 名字, 話し中 / 話中, 申込む / 申し込む. A new spelling adds only its
  own links and never comes back as a new word.
- **Different words:** 辛い (*karai* / *tsurai*), 橋 / 箸, *der See* / *die See*, 増える / 増やす.
- **The package decides,** and a wrong boundary does no harm, because answers belong to links and not
  to words.
- **Names** and their readings are left out by default.

| Hard example | How it fits |
|---|---|
| やる, *run* | One word, many meanings, each with its own links |
| *fahre … um*, *pick it up*, 见了一面 | One word in separate pieces of text |
| *umfahren*, *замок* | Two words. The stress tells them apart |
| *уделать*, 手紙, 目をやる | There are links to the parts, with a strength near zero |
| コンセント, *галстук* | Linked by origin. The sound helps, the meaning may not |
| 学 / 學, 約束 / 약속 / 约束 | Links across scripts and languages, each saying what it helps with |

## Edge cases

All of them fit the five ideas.

| Case | Example | How it fits |
|---|---|---|
| Endless words | 食べさせられたくなかった, Turkish, Inuktitut | Generators in a chain |
| Irregular forms | *go / went*, *человек / люди*, 行く → 行って | Stored facts. They beat the pattern |
| Forms people avoid | *победить* has no accepted "I will" form | An exception with nothing in its place, like 衰やす |
| One ending, many jobs | 〜られる: passive, can, respect | One spelling, several rules. Ask when unsure |
| Readings of a whole word | 大人, 今日, 二十歳 | The characters have zero strength for the sound |
| Sounds that change next to others | 一本 / 三本, 你好, French liaison, 手 + 紙 | Generators that act on sound |
| Interleaved parts | Arabic k-t-b: *kitāb*, *kataba* | The root is a dot, scattered through the word |
| Spelling that hides the sound | vowels in Arabic and Hebrew, *замок* | The spelling gives away only part of the sound |
| Pieces far apart | しか … ない, *ne … pas*, *fahre … um* | One item in several places |
| Invisible grammar | the dropped subject in Japanese, no "is" in Russian | A dot without text at a place in the sentence, written ø |
| Word order | "dog bites man", the German verb at the end | A generator with ordered slots |
| Words that go together | 傘をさす, 風邪をひく, *make / do* | A fixed expression with slots |
| Politeness | お前, 召し上がる, *tu / vous* | The link says where it holds |
| Dialects and variants | ええ / いい, melody of a region | Both right, each in its place |
| False friends | 手紙 / 手纸, *Gift* | A bridge that mostly confuses |
| Grammar of another language | Russian cases help with German ones | A bridge between two rules |
| Two languages in one sentence | English in an anime | Each item belongs to its own language |
| Wrong but certain | a wrong reading learned years ago | A personal mix-up, not "Unknown" |
| Vague knowledge | "some kind of fish" | Partly known, never rounded either way |
| Can read it, cannot say it | passive vocabulary | The two ends of a link |
| Knows it, but too slowly | understood on paper, lost in speech | Speed |
| Signed or whistled languages | several things at once, no text | Dots need not be text or come in order |

## What counts as knowing

1. **"?" means that this comes from mLearn and not from the learner.** It does not say how sure
   mLearn is, and no percentage decides when it appears. There are five states: **Untracked** (no
   data), **Known** and **Unknown** (the learner said so), **Known?** and **Unknown?** (mLearn thinks
   so).
   - **The newest clear evidence wins,** so an old Known never survives a later miss.
   - **Who judged decides about the "?".** Somebody who rates themselves gives their word: no "?".
     When mLearn checks what was typed or picked, it is its judgement: "?". So a checked right answer
     without help gives "Known?".
   - Help that was showing, or a slip, never sets a state without "?". *(proposed)*
2. **Not asked is not unknown.** Meeting, passing or finishing something proves nothing.
3. **Every answer is saved with what was on the screen:** furigana, translation, sound, picture,
   sentence. "Known" with furigana showing does not prove that the characters can be read.
4. **Pressing Known covers one link:** from what was seen to the meaning shown, in that context. The
   rating matrix is there for precision, by hovering or, on a phone, by a long press.
5. **A miss blames the shakiest ability most,** and that one is asked next time.
6. **If mLearn is not sure which word or meaning a sentence uses, it says so,** and the learner taps
   the right one.
7. **An update of a dictionary loses nothing.** If a meaning is split, the Known stays with the word
   itself, and each half is Untracked until it is met.
8. **The full history is kept and never shortened,** what was met and looked up included, and it goes
   to all devices of the learner. If two devices disagree, the later tap wins. The learner can delete
   anything themselves.
   - **Undo covers the whole session.** Somebody who rates fast notices a slip several questions
     later: back to it, correct it, then straight to where they were. The answers in between stay. A
     corrected answer replaces the slip, is no second test, and its time is no measure of speed. The
     slip is kept as a slip and never held against anybody.
   - **A slip and a change of mind are different.** "I don't really know this one" is new
     information, and both answers stay.
9. **It must always be obvious which button to press.**

## Forgetting

What is known fades while nothing happens.

- The chance drops fast at first and then slower, and every success after a longer gap makes the next
  drop slower. The curve is the brain's work, never the storage's.
- **"Is this known now?" is never stored.** It depends on today's date. What happened and when is
  stored, the rest is worked out when it is needed.
- **There is no threshold.** Nothing flips on a certain day. What mLearn believes slides down
  smoothly, and what is shown fades with it.
- **Asking again comes from the chooser.** The less sure mLearn is, the more a check is worth, until
  it is worth more than anything else that minute could be used for. There is no "ask after X days".
- **Whether a missed word comes back in the same Review is learned from this learner,** for each kind of
  ability, from what answers on later days say about it. It helps some people a lot, does nothing for
  others, and can harm. A new word that was missed for the first time is tried again, because it has the
  most to gain and what comes of it says the most. Other missed words are tried now and then, by chance.
  Both become rarer the surer mLearn is, and neither happens when a goal is about to end. Repeating what
  was just right is taken to bring little until the learner's own answers say otherwise.
- **What came with the solution of another question** is worth asking about more with every hour since.
  A new word that was only looked up is asked at once: who never answered it has all of it to gain.
  Nothing waits for a fixed time.
- **Time never overrides what the learner called Known. A clear failure does.** The tap stays in the
  history. Only the ability that failed loses it: missing the reading says nothing about the meaning.
  A slip, a near miss or an answer with help only makes mLearn less sure. After that, checked right
  answers give "Known?", and Known comes back when the learner says so.
- **A break is no proof of forgetting.** Nobody knows what happened in those months. It makes mLearn
  less sure of everything, instead of declaring words lost. A few checks across strong and weak words
  show how much really faded, and the guess moves for all of them. *(proposed)*
- **Forgotten is not new.** A word that was known once usually comes back faster, so the old history
  still counts. *(proposed)*

## Showing meanings

- The meaning in this sentence comes first and is one press. The others are optional.
- The package groups meanings, with at most five groups in view. For words like やる the groups follow
  the links: spelling first, then related meanings. Slang and unrelated meanings have a labelled
  group of their own.
- Rating a meaning that can be seen is the learner's word, not a test. *(proposed)*
- A known word in a new meaning is pointed out. *(proposed)*

## How far each kind of answer is trusted

| Source | What it proves |
|---|---|
| Checked answer | The most |
| Own rating | Good, and it can be wrong or dishonest |
| A press on Known | The learner said so. Shown as Known, checked now and then |
| An old Anki card | Only from its front to its back, judged by what the front really showed |

- A card with only sound on the front is no evidence for reading.
- The gap before an answer counts. Overdue cards are never taken over as a pile of work.
- A very fast "yes" is a weaker answer, not a lie. It counts for less, and nobody is blamed or slowed
  down.
- Ratings by the same person cannot show that the ratings are dishonest. Only a checked question now
  and then can. *(proposed)*

## When something does not stick

**A leech is an ability where the guess of mLearn keeps being wrong.** It is a sign to change
something, not to repeat more. *(proposed)*

1. **Notice early,** after about two misses of something learned, long before Anki would.
2. **Find out why, in this order:** the question is bad (unclear, wrong meaning, an error in the
   dictionary); it is mixed up with something else; nothing holds it in place, so it needs a hook.
3. **Change one thing** that fits the reason: repair the question, show the two side by side with the
   difference marked, or offer another way in, such as sound, melody, a sentence, a picture or the
   learner's own hook.
4. **Otherwise let it rest** until it is met again. No pile, no guilt.

**A mix-up is personal.** When two things are taken for each other, it is saved, also when no
dictionary would connect them, and nobody has to know why. A learner can add a hook. Both stay with
the learner and never change the package.

**When the model is wrong about somebody**

- One link: their own answers outweigh every guess from other links.
- A whole kind of link: its weight falls for them, down to zero.
- Everything: if it predicts worse than a simple curve of forgetting, the simple curve is used.
- "That's wrong" can always be said, and counts at once.

**Most leeches recover anyway, so any trick will look as if it worked.** A method counts as helpful
only if it does better than leeches that got nothing special, over many of them. *(proposed)*

## What bridges may do

1. **Choose** what to ask and **explain** why: always.
2. **Help to remember** a new word with a true hook: yes, when the package is sure.
3. **Change a guess:** only for kinds of bridges that improve predictions on real answers.

## How we know that it works

Every example above is a test, in the real package or in a small stand-in, and passes without a
special case in the core. Besides:

- Examples are checked against a dictionary or real text by whoever adds them. Impossible forms are
  labelled.
- お前は[ø]だれぇ[ø] is a test sentence: two invisible dots, a drawn-out 誰, and a word that is right
  only with some people.
- An invented form such as だるぇい makes mLearn say that it is unsure. It is never forced into a
  similar word and never saved as a real one.
- Made-up learners have known, very different numbers, and some change halfway. mLearn recovers them
  from the answers alone and invents no difference between two that are the same.
- A chain is taken apart correctly at any length, and no impossible form is ever made.
- Knowing 増える, 増やす and 衰える never makes mLearn suggest 衰やす.
- An invented language without writing, words or known grammar loads and works with no change to the
  core.
- Predictions are judged on later answers only. They clearly beat always guessing the average and are
  no worse than FSRS with default settings.
- **Honest chances:** of all words for which mLearn believes 70 %, about 70 % are answered correctly,
  also after half a year without them.
- After half a year away, a few checks tell apart who forgot and who used the language elsewhere, and
  neither finds a pile.
- Packages are scored on sentences labelled by linguists. Where a form is truly ambiguous, as in "Ich
  will den Baum umfahren", the right answer is "both".
- Somebody who looks up everything and somebody who looks up only what they do not know are told
  apart by later answers, and a wrong belief is still corrected.
- What fits together is asked together, an encounter never spoils the next, "ask nothing" wins during
  most of an episode, and moving a deadline back restores the old choices without changing what is
  known.
- A normal conversation has no quizzes or corrections, and a repeated word is saved as helped.
- A planted mix-up is found, and the methods are compared with doing nothing.
- With 140,000 answers, 99 % are saved within 100 ms, and memory levels off in a session of 30
  minutes.
- Somebody from outside answers two questions: is there a special case in the core, and did this
  become more like Anki?

## Decided by the maintainer only

New screens and questions, when to interrupt, wording, new ways of studying, and every change to this
document.

**Still open**

1. How melody is tested.
2. After an episode: no questions, or two or three that can be skipped.
3. Whether difficulty can be set at all, and easy encounters are mixed between hard ones so that
   misses do not pile up, or whether mLearn finds the right mix from when somebody stops or slows
   down.
4. Whether mLearn may also suggest what to watch, or picks only inside what was chosen.
