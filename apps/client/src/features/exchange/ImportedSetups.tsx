import { useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ImportedSet, ImportSetup } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { Select } from '@mlearn/ui/select';
import { Row, SettingActions, SettingRow } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { LanguageScope, WritingNotice, type LanguageOption } from '../linguistic';
import { useImportedSets, type ImportedCards } from './useImportedSets';
import {
  doubtOf, exampleOf, fieldPart, languageValue, layoutKey, layoutState, layoutSummary, layoutTitle, partOptions, withPart,
} from './importedSets';

const OTHER = 'other';
const chooseFirst = text('language.chooseFirst');
/** With more note types to check than this, each is opened by hand, and how much waits is said above the list. */
const OPEN_AT_ONCE = 3;

function Doubt({ why }: { readonly why: Phrase }) {
  return <Row><Badge label={why} state="warning" size="compact" /></Row>;
}

/** Where in a note type a change was made. */
type Place = 'language' | 'actions' | { readonly field: string };
const placeKey = (layout: ImportedSet, place: Place) =>
  JSON.stringify([layoutKey(layout), place]);

/** One note type: its language, and each field with a few real values and what it is. */
function NoteType({ layout, title, startsOpen, packages, installable, busy, unsaved, isUnsaved, onChange, onSplit }: {
  readonly layout: ImportedSet;
  readonly title: string;
  readonly startsOpen: boolean;
  readonly packages: readonly LanguageOption<Said>[];
  readonly installable: readonly LanguageOption<Said>[];
  readonly busy: boolean;
  /** What to say where a change was made that is not saved. */
  readonly unsaved: (place: Place) => ReactNode;
  readonly isUnsaved: (place: Place) => boolean;
  readonly onChange: (setup: ImportSetup, place: Place) => void;
  readonly onSplit: () => void;
}) {
  const read = useTexts();
  const needsCheck = layout.state === 'unsure';
  const [open, setOpen] = useState(startsOpen);
  const [naming, setNaming] = useState(false);
  const [name, setName] = useState('');
  const { setup } = layout;
  const state = layoutState(layout);
  const missing = installable.filter(option => !packages.some(own => own.value === option.value));
  const current = languageValue(setup, [...packages, ...missing]);
  const languages = [...packages, ...missing, ...(current && !current.known ? [{ value: current.value, label: current.label, quotes: null }] : []),
    { value: OTHER, label: text('language.other'), quotes: null }];
  const doubt = doubtOf(layout, 'language');
  const packageId = setup.language?.packageId ?? null;

  function chooseLanguage(value: string) {
    if (value === OTHER) { setNaming(true); return; }
    setNaming(false);
    const chosen = languages.find(option => option.value === value);
    if (chosen && value !== current?.value) onChange({ ...setup, language: { packageId: value, name: read(chosen.label) } }, 'language');
  }
  function saveName() {
    if (!name.trim()) return;
    setNaming(false);
    onChange({ ...setup, language: { packageId: null, name: name.trim() } }, 'language');
  }

  return <View testID="imported-set" style={styles.type}>
    <SettingRow label={title} description={<Text variant="detail" muted>{layoutSummary(layout)}</Text>}>
      <Row>
        <View testID="imported-set-state"><Badge label={state.label} state={state.state} size="compact" /></View>
        <Button label={open ? text('action.hide') : text('action.show')} accessibilityLabel={text(open ? 'imported.hideSet' : 'imported.showSet', { type: title })} variant="disclosure" size="compact"
          icon={open ? 'chevronDown' : 'chevronRight'} iconPosition="leading" accessibilityState={{ expanded: open }}
          onPress={() => setOpen(value => !value)} />
      </Row>
    </SettingRow>
    {open ? <View style={styles.setup}>
      {setup.leftOut ? null : <>
        <SettingRow label={text('language.title')} description={doubt ? <Doubt why={doubt} /> : undefined}
          notice={naming || isUnsaved('language') ? <>{naming ? <View style={styles.naming}>
            <TextField label={text('language.name')} value={name} maxLength={64} onChangeText={setName} onSubmitEditing={saveName} />
            <Button label={text('language.useThis')} variant="secondary" disabled={busy || !name.trim()} onPress={saveName} />
          </View> : null}{unsaved('language')}</> : undefined}>
          <Select label={text('imported.languageOf', { type: title })} value={naming ? OTHER : current?.value ?? ''} placeholder={text('language.choose')}
            options={languages} disabled={busy} onValueChange={chooseLanguage} />
        </SettingRow>
        {layout.columnNames.map((field, index) => {
          const part = fieldPart(setup, field);
          const unsure = doubtOf(layout, part, field);
          const examples = exampleOf(layout, index);
          return <SettingRow key={`${field}-${index}`} label={field} description={<>
            {examples ? <LanguageScope packageId={packageId}><Text variant="detail" muted numberOfLines={2}>{examples}</Text></LanguageScope> : <Text variant="detail" muted>{text('imported.emptyColumn')}</Text>}
            {unsure ? <Doubt why={unsure} /> : null}
          </>} notice={isUnsaved({ field }) ? unsaved({ field }) : undefined}>
            <Select label={text('imported.columnIs', { field })} value={part ?? 'none'} options={partOptions} disabled={busy}
              onValueChange={value => { if (value !== (part ?? 'none')) onChange(withPart(setup, field, value), { field }); }} />
          </SettingRow>;
        })}
      </>}
      <SettingActions>
        {needsCheck ? <Button label={text('imported.isRight')} accessibilityLabel={text('imported.setIsRight', { type: title })} variant="secondary"
          disabled={busy || !setup.language} accessibilityHint={setup.language ? undefined : chooseFirst} onPress={() => onChange(setup, 'actions')} /> : null}
        <Button label={setup.leftOut ? text('imported.include') : text('imported.leaveOut')} accessibilityLabel={text(setup.leftOut ? 'imported.includeSet' : 'imported.leaveOutSet', { type: title })}
          variant="secondary" disabled={busy} onPress={() => onChange({ ...setup, leftOut: !setup.leftOut }, 'actions')} />
        {layout.groups.length > 1 ? <Button label={text('anki.split')} accessibilityLabel={text('anki.splitType', { type: title })} variant="secondary"
          disabled={busy} onPress={onSplit} /> : null}
        {unsaved('actions')}
        {needsCheck && !setup.language ? <Text variant="detail" muted>{chooseFirst}</Text> : null}
        {setup.leftOut ? null : <WritingNotice variant="detail" of={layout.examples.flat().map(example => ({ packageId, text: example }))} />}
      </SettingActions>
    </View> : null}
  </View>;
}

/** Every set of cards with every column and what it is. Each of them can be changed, also what was proven. */
export function SetupList({ cards, packages }: { readonly cards: ImportedCards; readonly packages: readonly LanguageOption<Said>[] }) {
  const { client, source, value, busy, save, unsaved, installable } = cards;
  const sets = value?.sets ?? [];
  const waits = (layout: ImportedSet) => layout.state === 'unsure' && !layout.importable;
  const startsOpen = sets.filter(waits).length <= OPEN_AT_ONCE;
  const unsavedAt = (layout: ImportedSet) => (place: Place) => <Unsaved error={unsaved(placeKey(layout, place))} />;
  return <View style={styles.root} testID="imported-sets">
    {sets.map(layout => <NoteType key={layoutKey(layout)} layout={layout} title={layoutTitle(layout, sets)}
      startsOpen={startsOpen && waits(layout)} packages={packages} installable={installable} busy={busy !== null} unsaved={unsavedAt(layout)}
      isUnsaved={place => unsaved(placeKey(layout, place)) !== null}
      onChange={(setup, place) => void save(placeKey(layout, place), () => client.setUpImported(source, layout, setup))}
      onSplit={() => void save(placeKey(layout, 'actions'), () => client.splitImported(source, layout))} />)}
  </View>;
}

/** What a change that was not saved says, right where it was made. */
export function Unsaved({ error }: { readonly error: ReturnType<ImportedCards['unsaved']> }) {
  return error ? <FailureNotice size="bar" message={error.failure.message} detail={error.failure.detail}>
    {error.retry ? <Button label={text('action.retry')} variant="secondary" size="compact" onPress={error.retry} /> : null}
  </FailureNotice> : null;
}

export function Unread({ cards, retryLabel }: { readonly cards: ImportedCards; readonly retryLabel: Phrase }) {
  const { error, load } = cards;
  return error?.at === 'load' ? <FailureNotice message={error.failure.message} detail={error.failure.detail}>
    {error.canRetry ? <Button label={text('action.retry')} accessibilityLabel={retryLabel} variant="secondary" onPress={() => void load()} /> : null}
  </FailureNotice> : null;
}

/** The cards that are already here, whatever app they came from. Advanced changes how they are read, and works them out
 * anew without their file. */
export function ImportedSetups({ client, packages: loaded }: {
  readonly client: RuntimeClient;
  /** The installed languages. Missing while they are loading. */
  readonly packages: readonly LanguageOption<Said>[] | null;
}) {
  const packages = loaded ?? [];
  const cards = useImportedSets({ client, source: null, packages, unread: text('cards.notRead') });
  const { value, error } = cards;
  const [isAdvanced, setAdvanced] = useState(false);
  const notice = error?.at === 'load' ? <Unread cards={cards} retryLabel={text('cards.retryReading')} /> : null;
  if (!value) return notice ?? <Text variant="detail" muted accessibilityLiveRegion="polite">{text('cards.reading')}</Text>;
  if (!value.sets.length) return <Text variant="detail" muted>{text('cards.noneHere')}</Text>;
  const count = (which: (set: ImportedSet) => boolean) => value.sets.filter(which).reduce((sum, set) => sum + set.rows, 0);
  const unclear = count(set => set.state === 'unsure' && !set.importable), leftOut = count(set => set.state === 'left_out');
  return <View style={styles.root} testID="kept-cards">
    {notice}
    <SettingRow label={text('cards.here', { count: count(() => true) })} description={unclear || leftOut ? <>
      {unclear ? <Text variant="detail" muted>{text('cards.cannotTell', { count: unclear })}</Text> : null}
      {leftOut ? <Text variant="detail" muted>{text('cards.leftOut', { count: leftOut })}</Text> : null}
    </> : undefined}>
      <Button label={text('cards.advanced')} variant="disclosure" size="compact" icon={isAdvanced ? 'chevronDown' : 'chevronRight'} iconPosition="leading"
        accessibilityState={{ expanded: isAdvanced }} onPress={() => setAdvanced(open => !open)} />
    </SettingRow>
    {value.left ? <Text variant="detail" muted accessibilityLiveRegion="polite">{text('imported.updating', { count: value.left })}</Text> : null}
    {isAdvanced ? <SetupList cards={cards} packages={packages} /> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.small, minWidth: 0 },
  type: { minWidth: 0 },
  setup: { minWidth: 0, paddingLeft: theme.spacing.medium, paddingBottom: theme.spacing.medium },
  naming: { gap: theme.spacing.small, minWidth: 0, alignItems: 'flex-start' },
}));
