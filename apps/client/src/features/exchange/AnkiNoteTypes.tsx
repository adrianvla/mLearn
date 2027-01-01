import { useEffect, useRef, useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ImportedSet, ImportedSets, ImportSetup, ExchangeTally } from '@mlearn/contracts';
import { follow, type RuntimeClient } from '@mlearn/runtime-client';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { Select } from '@mlearn/ui/select';
import { Row, SettingActions, SettingRow } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import type { Failure } from '../failure';
import { LanguageScope, WritingNotice, languageOption, type LanguageOption } from '../linguistic';
import { IssueList } from './IssueList';
import { canRetry, exchangeFailure, tallyText } from './copy';
import { unnamedLanguage } from './packageOptions';
import {
  doubtOf, exampleOf, fieldPart, languageValue, layoutKey, layoutState, layoutSummary, layoutTitle, partOptions, withPart,
} from './layouts';

const OTHER = 'other';
const chooseFirst = text('language.chooseFirst');
const unread = text('anki.typesLost');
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
function NoteType({ layout, title, startsOpen, packages, installable, busy, unsaved, onChange, onSplit }: {
  readonly layout: ImportedSet;
  readonly title: string;
  readonly startsOpen: boolean;
  readonly packages: readonly LanguageOption<Said>[];
  readonly installable: readonly LanguageOption<Said>[];
  readonly busy: boolean;
  /** What to say where a change was made that is not saved. */
  readonly unsaved: (place: Place) => ReactNode;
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

  return <View testID="anki-note-type" style={styles.type}>
    <SettingRow label={title} description={<Text variant="detail" muted>{layoutSummary(layout)}</Text>}>
      <Row>
        <View testID="anki-note-type-state"><Badge label={state.label} state={state.state} size="compact" /></View>
        <Button label={open ? text('action.hide') : text('action.show')} accessibilityLabel={text(open ? 'anki.hideType' : 'anki.showType', { type: title })} variant="disclosure" size="compact"
          icon={open ? 'chevronDown' : 'chevronRight'} iconPosition="leading" accessibilityState={{ expanded: open }}
          onPress={() => setOpen(value => !value)} />
      </Row>
    </SettingRow>
    {open ? <View style={styles.setup}>
      {setup.leftOut ? null : <>
        <SettingRow label={text('language.title')} description={doubt ? <Doubt why={doubt} /> : undefined}
          notice={naming || unsaved('language') ? <>{naming ? <View style={styles.naming}>
            <TextField label={text('language.name')} value={name} maxLength={64} onChangeText={setName} onSubmitEditing={saveName} />
            <Button label={text('language.useThis')} variant="secondary" disabled={busy || !name.trim()} onPress={saveName} />
          </View> : null}{unsaved('language')}</> : undefined}>
          <Select label={text('anki.languageOf', { type: title })} value={naming ? OTHER : current?.value ?? ''} placeholder={text('language.choose')}
            options={languages} disabled={busy} onValueChange={chooseLanguage} />
        </SettingRow>
        {layout.columnNames.map((field, index) => {
          const part = fieldPart(setup, field);
          const unsure = doubtOf(layout, part, field);
          const examples = exampleOf(layout, index);
          return <SettingRow key={`${field}-${index}`} label={field} description={<>
            {examples ? <LanguageScope packageId={packageId}><Text variant="detail" muted numberOfLines={2}>{examples}</Text></LanguageScope> : <Text variant="detail" muted>{text('anki.emptyField')}</Text>}
            {unsure ? <Doubt why={unsure} /> : null}
          </>} notice={unsaved({ field })}>
            <Select label={text('anki.fieldIs', { field })} value={part ?? 'none'} options={partOptions} disabled={busy}
              onValueChange={value => { if (value !== (part ?? 'none')) onChange(withPart(setup, field, value), { field }); }} />
          </SettingRow>;
        })}
      </>}
      <SettingActions>
        {needsCheck ? <Button label={text('anki.isRight')} accessibilityLabel={text('anki.typeIsRight', { type: title })} variant="secondary"
          disabled={busy || !setup.language} accessibilityHint={setup.language ? undefined : chooseFirst} onPress={() => onChange(setup, 'actions')} /> : null}
        <Button label={setup.leftOut ? text('anki.include') : text('anki.leaveOut')} accessibilityLabel={text(setup.leftOut ? 'anki.includeType' : 'anki.leaveOutType', { type: title })}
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

/**
 * How the notes of Anki are read, from a file, from a running Anki or from what is already here.
 * With a source the notes can be taken in; without one a change works out what is here anew.
 */
export function AnkiNoteTypes({ client, source, packages: loaded, isMain = false, onImported }: {
  readonly client: RuntimeClient;
  readonly source: string | null;
  /** The installed languages. Missing while they are loading. */
  readonly packages: readonly LanguageOption<Said>[] | null;
  /** Taking these notes in is the main action of the page. */
  readonly isMain?: boolean;
  readonly onImported?: () => void;
}) {
  const packages = loaded ?? [];
  const [value, setValue] = useState<ImportedSets | null>(null);
  const [reading, setReading] = useState<{ read: number; total: number } | null>(null);
  const [installable, setInstallable] = useState<readonly LanguageOption<Said>[]>([]);
  const [busy, setBusy] = useState<'load' | 'save' | 'import' | null>('load');
  const [error, setError] = useState<{ at: 'load' | 'import'; failure: Failure; canRetry: boolean }
    | { at: 'save'; failure: Failure; place: string; retry: (() => void) | null } | null>(null);
  const [progress, setProgress] = useState<{ processed: number; total: number; next: number | null; tally: ExchangeTally } | null>(null);
  const alive = useRef(true);

  async function load(signal?: AbortSignal) {
    setBusy('load'); setError(null);
    try {
      const found = await client.importedSets(source, signal, (read, total) => { if (alive.current && !signal?.aborted) setReading({ read, total }); });
      if (alive.current && !signal?.aborted) setValue(found);
    } catch (cause) {
      if (alive.current && !signal?.aborted) setError({ at: 'load', failure: exchangeFailure(cause, unread), canRetry: canRetry(cause) });
    } finally { if (alive.current && !signal?.aborted) setBusy(null); }
  }
  // What the installed languages can read decides what is recognized, so another set of them is asked again.
  const readable = packages.map(option => option.value).sort().join(' ');
  useEffect(() => {
    const left = new AbortController();
    alive.current = true;
    void load(left.signal);
    return () => { alive.current = false; left.abort(); };
  }, [client, source, readable]);
  useEffect(() => {
    const left = new AbortController();
    client.availablePackages(left.signal).then(found => {
      if (!left.signal.aborted) setInstallable(found.map(plugin => languageOption(plugin, unnamedLanguage)));
    }, () => { /* Without a catalog only installed languages and a typed name are offered. */ });
    return () => left.abort();
  }, [client]);
  // What is left is worked out in the background.
  const hasLeft = !!value?.left;
  useEffect(() => {
    if (!hasLeft || busy) return;
    const gone = new AbortController();
    void follow(client, 'anki_notes', () => client.importedSets(source, gone.signal), {
      signal: gone.signal,
      told: found => { setValue(found); return found.left ? undefined : 'done'; },
      failed: cause => setError({ at: 'load', failure: exchangeFailure(cause, unread), canRetry: canRetry(cause) }),
      recovered: () => setError(null),
    });
    return () => gone.abort();
  }, [client, source, hasLeft, busy]);

  async function save(place: string, change: () => Promise<ImportedSets>) {
    if (busy) return;
    setBusy('save'); setError(null);
    try {
      const found = await change();
      if (alive.current) { setValue(found); setProgress(null); }
    } catch (cause) {
      if (alive.current) setError({ at: 'save', place, failure: exchangeFailure(cause, text('settings.changeNotSaved')),
        retry: canRetry(cause) ? () => void save(place, change) : null });
    } finally { if (alive.current) setBusy(null); }
  }

  async function take() {
    if (busy || source === null) return;
    setBusy('import'); setError(null);
    const resumed = progress?.next ?? null;
    let offset: number | null = resumed ?? 0;
    let tally: ExchangeTally = resumed !== null && progress ? progress.tally : { created: 0, reused: 0, updated: 0, reviews: 0, issues: [] };
    try {
      while (offset !== null) {
        const step = await client.importRows(source, offset);
        tally = { created: tally.created + step.tally.created, reused: tally.reused + step.tally.reused,
          updated: tally.updated + step.tally.updated, reviews: tally.reviews + step.tally.reviews,
          issues: [...tally.issues, ...step.tally.issues].slice(0, 200) };
        offset = step.next;
        if (!alive.current) return;
        setProgress({ processed: step.processed, total: step.total, next: step.next, tally });
      }
      onImported?.();
    } catch (cause) {
      if (alive.current) setError({ at: 'import', failure: exchangeFailure(cause, text('anki.importStopped')), canRetry: canRetry(cause) });
    } finally { if (alive.current) setBusy(null); }
  }

  const unreadNotice = error?.at === 'load' ? <FailureNotice message={error.failure.message} detail={error.failure.detail}>
    {error.canRetry ? <Button label={text('action.retry')} accessibilityLabel={text('anki.retryTypes')} variant="secondary" onPress={() => void load()} /> : null}
  </FailureNotice> : null;
  if (!value) return unreadNotice ?? <Text variant="detail" muted accessibilityLiveRegion="polite">{reading ? text('anki.readingOf', { done: reading.read, all: reading.total }) : text('anki.readingTypes')}</Text>;
  if (!value.sets.length) return source === null ? null : <Text variant="detail" muted>{text('anki.noNotes')}</Text>;

  const count = (which: (layout: ImportedSet) => boolean) => value.sets.filter(which).reduce((sum, layout) => sum + layout.rows, 0);
  const ready = count(layout => layout.importable);
  const waits = (layout: ImportedSet) => layout.state === 'unsure' && !layout.importable;
  const open = count(waits);
  const startsOpen = value.sets.filter(waits).length <= OPEN_AT_ONCE;
  const waiting = open && source !== null ? <Text variant="detail" muted>{text('anki.notesWait', { count: open })}</Text> : null;
  const unsavedAt = (layout: ImportedSet) => (place: Place) => error?.at === 'save' && error.place === placeKey(layout, place)
    ? <FailureNotice size="bar" message={error.failure.message} detail={error.failure.detail}>
      {error.retry ? <Button label={text('action.retry')} variant="secondary" size="compact" onPress={error.retry} /> : null}
    </FailureNotice> : null;
  const done = !!progress && progress.next === null;
  const stopped = error?.at === 'import' ? error : null;
  return <View style={styles.root} testID="anki-note-types">
    {unreadNotice}
    {startsOpen ? null : waiting}
    {value.sets.map(layout => <NoteType key={layoutKey(layout)} layout={layout} title={layoutTitle(layout, value.sets)}
      startsOpen={startsOpen && waits(layout)} packages={packages} installable={installable} busy={busy !== null} unsaved={unsavedAt(layout)}
      onChange={(setup, place) => void save(placeKey(layout, place), () => client.setUpImported(source, layout, setup))}
      onSplit={() => void save(placeKey(layout, 'actions'), () => client.splitImported(source, layout))} />)}
    {source === null ? value.left ? <Text variant="detail" muted accessibilityLiveRegion="polite">{text('anki.updating', { count: value.left })}</Text> : null : <View style={styles.actions}>
      <Row>
        <Button label={stopped?.canRetry ? text('exchange.retryImport') : done ? text('exchange.importAgain') : text('anki.import', { count: ready })} variant={isMain ? 'primary' : 'secondary'} busy={busy === 'import'}
          disabled={busy !== null || !ready || stopped?.canRetry === false} accessibilityHint={ready ? undefined : text('anki.checkFirst')} onPress={() => void take()} />
        {startsOpen ? waiting : null}
      </Row>
      {stopped ? <FailureNotice message={stopped.failure.message} detail={stopped.failure.detail} /> : null}
      {busy === 'import' && progress ? <Text variant="detail" accessibilityLiveRegion="polite">{text('exchange.progress', { done: progress.processed, all: progress.total })}</Text> : null}
      {progress && busy !== 'import' ? <Text variant="detail" tone={done ? 'success' : undefined} accessibilityLiveRegion="polite">{tallyText(progress.tally)}</Text> : null}
      {progress ? <IssueList issues={progress.tally.issues} /> : null}
    </View>}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.small, minWidth: 0 },
  type: { minWidth: 0 },
  setup: { minWidth: 0, paddingLeft: theme.spacing.medium, paddingBottom: theme.spacing.medium },
  naming: { gap: theme.spacing.small, minWidth: 0, alignItems: 'flex-start' },
  actions: { gap: theme.spacing.small, minWidth: 0, paddingTop: theme.spacing.small },
}));
