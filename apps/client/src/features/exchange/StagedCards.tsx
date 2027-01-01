import { useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ImportQuestion, ImportedSet } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Select } from '@mlearn/ui/select';
import { Panel, Row } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { quote, text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { LanguageScope, WritingNotice, useWritingOf, type LanguageOption } from '../linguistic';
import { IssueList } from './IssueList';
import { SetupList, Unread, Unsaved } from './ImportedSetups';
import { useImportedSets, type ImportedCards } from './useImportedSets';
import { tallyText } from './copy';

const QUESTION = 'question';
const onOneLine = (value: string) => value.replace(/\s*\n\s*/g, ' / ');

/** One question about one real card. The card stands above it as it is, and nothing here speaks of columns. */
function CardQuestion({ cards, question, packages }: {
  readonly cards: ImportedCards; readonly question: ImportQuestion; readonly packages: readonly LanguageOption<Said>[];
}) {
  const { client, source, value, busy, save, installable } = cards;
  const read = useTexts();
  const packageId = question.language?.packageId ?? null;
  const writing = useWritingOf()(packageId ?? '') ?? null;
  const [isOther, setOther] = useState(false);
  const learned = (said: string) => quote(onOneLine(said), writing);
  const set = value?.sets.find(one => one.kind === question.kind && one.groups.some(group => group.id === question.groups[0]));
  // The name of a language can be written in its own letters.
  const named = question.part === 'language' ? [...packages, ...installable].find(one => one.value === packageId) : undefined;
  const names = question.part === 'language' && (isOther || !question.language);
  const languages = [...packages, ...installable.filter(option => !packages.some(own => own.value === option.value))];
  const change = (setup: (from: ImportedSet) => ImportedSet['setup']) => {
    if (set) void save(QUESTION, () => client.setUpImported(source, set, setup(set)));
  };
  const answer = (right: boolean) => { if (source !== null) void save(QUESTION, () => client.answerImported(source, question, right)); };

  function asks(): Phrase {
    // A meaning is in the language that the learner already speaks.
    const value = question.part === 'meaning' ? quote(onOneLine(question.value), null) : learned(question.value);
    const vars = { value, word: learned(question.word ?? '') };
    switch (question.part) {
      case 'language': return question.language && !isOther ? text('cards.isLanguage', { language: question.language.name }) : text('cards.whichLanguage');
      case 'word': return text('cards.isWord', { value: vars.value });
      case 'reading': return text('cards.isReading', vars);
      case 'meaning': return text('cards.isMeaning', vars);
      case 'sentence': return question.word === null ? text('cards.isText', { value: vars.value }) : text('cards.isSentence', vars);
      // Rust asks about neither: a row of text does not show which one it is.
      case 'sound': case 'picture': return text('imported.isThisRight');
    }
  }

  return <View style={styles.question} testID="card-question">
    <LanguageScope packageId={packageId}><Panel look="tile"><View style={styles.card} testID="card-shown">
      {question.card.map((line, at) => <Text key={at} variant={at ? 'body' : 'groupTitle'} numberOfLines={4}>{onOneLine(line)}</Text>)}
    </View></Panel></LanguageScope>
    <Text variant="groupTitle" accessibilityLiveRegion="polite" quotes={named?.quotes}>{asks()}</Text>
    {question.reason === 'holds_more' ? <Text variant="detail" muted>{text('cards.holdsMore')}</Text> : null}
    {names ? <View style={styles.languages}><Select label={text('cards.whichLanguage')} value="" placeholder={text('language.choose')} options={languages} disabled={busy !== null}
      onValueChange={chosen => {
        const option = languages.find(one => one.value === chosen);
        if (option) change(from => ({ ...from.setup, language: { packageId: chosen, name: read(option.label) } }));
      }} /></View> : null}
    <Row>
      {names ? null : <>
        <Button label={text('action.yes')} disabled={busy !== null} onPress={() => answer(true)} />
        <Button label={text('action.no')} variant="secondary" disabled={busy !== null}
          onPress={() => { if (question.part === 'language') setOther(true); else answer(false); }} />
      </>}
      <Button label={text('cards.leaveOut')} variant="quiet" disabled={busy !== null} onPress={() => change(from => ({ ...from.setup, leftOut: true }))} />
    </Row>
    <Unsaved error={cards.unsaved(QUESTION)} />
    <WritingNotice variant="detail" of={question.card.map(line => ({ packageId, text: line }))} />
  </View>;
}

/** Staged cards on their way in: what mLearn has to know, one question at a time, then all of them. */
export function StagedCards({ client, source, packages: loaded, isMain = false, onImported }: {
  readonly client: RuntimeClient;
  readonly source: string;
  /** The installed languages. Missing while they are loading. */
  readonly packages: readonly LanguageOption<Said>[] | null;
  /** Taking these cards in is the main action of the page. */
  readonly isMain?: boolean;
  readonly onImported?: () => void;
}) {
  const packages = loaded ?? [];
  const cards = useImportedSets({ client, source, packages, unread: text('cards.notRead'), onImported });
  const { value, reading, busy, error, progress, take } = cards;
  const [isAdvanced, setAdvanced] = useState(false);
  if (!value) return error ? <Unread cards={cards} retryLabel={text('cards.retryReading')} />
    : <Text variant="detail" muted accessibilityLiveRegion="polite">{reading ? text('cards.readingOf', { done: reading.read, all: reading.total }) : text('cards.reading')}</Text>;
  if (!value.sets.length) return <Text variant="detail" muted>{text('cards.none')}</Text>;

  const count = (which: (set: ImportedSet) => boolean) => value.sets.filter(which).reduce((sum, set) => sum + set.rows, 0);
  const ready = count(set => set.importable);
  const unclear = count(set => set.state === 'unsure' && !set.importable);
  const isHere = (set: ImportedSet) => packages.some(option => option.value === set.setup.language?.packageId);
  const waiting = count(set => set.state === 'waiting' && !isHere(set));
  const unreadable = count(set => set.state === 'waiting' && isHere(set));
  const leftOut = count(set => set.state === 'left_out');
  const { question } = value;
  const done = !!progress && progress.next === null;
  const stopped = error?.at === 'import' ? error : null;
  return <View style={styles.root} testID="staged-cards">
    {question ? <CardQuestion key={JSON.stringify([question.kind, question.groups, question.part, question.value])} cards={cards} question={question} packages={packages} /> : null}
    <View style={styles.actions}>
      {unclear ? <Text variant="detail" muted>{question ? text('cards.waitForAnswer', { count: unclear }) : text('cards.cannotTell', { count: unclear })}</Text> : null}
      {leftOut ? <Text variant="detail" muted>{text('cards.leftOut', { count: leftOut })}</Text> : null}
      {unreadable ? <Text variant="detail" muted>{text('cards.languageCannotRead', { count: unreadable })}</Text> : null}
      {waiting ? <Text variant="detail" muted>{text('cards.waitForLanguage', { count: waiting })}</Text> : null}
      <Row>
        {ready || done ? <Button label={stopped?.canRetry ? text('exchange.retryImport') : done ? text('exchange.importAgain') : text('cards.add', { count: ready })}
          variant={isMain && !question && !done ? 'primary' : 'secondary'} busy={busy === 'import'} disabled={busy !== null || !ready || stopped?.canRetry === false} onPress={() => void take()} /> : null}
        <Button label={text('cards.advanced')} variant="disclosure" size="compact" icon={isAdvanced ? 'chevronDown' : 'chevronRight'} iconPosition="leading"
          accessibilityState={{ expanded: isAdvanced }} onPress={() => setAdvanced(open => !open)} />
      </Row>
      {stopped ? <FailureNotice message={stopped.failure.message} detail={stopped.failure.detail} /> : null}
      {busy === 'import' && progress ? <Text variant="detail" accessibilityLiveRegion="polite">{text('exchange.progress', { done: progress.processed, all: progress.total })}</Text> : null}
      {progress && busy !== 'import' ? <Text variant="detail" tone={done ? 'success' : undefined} accessibilityLiveRegion="polite">{tallyText(progress.tally)}</Text> : null}
      {progress ? <IssueList issues={progress.tally.issues} /> : null}
    </View>
    {isAdvanced ? <SetupList cards={cards} packages={packages} /> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.medium, minWidth: 0 },
  question: { gap: theme.spacing.small, minWidth: 0, alignItems: 'stretch' },
  card: { gap: theme.spacing.tiny, minWidth: 0 },
  languages: { maxWidth: 320 },
  actions: { gap: theme.spacing.small, minWidth: 0 },
}));
