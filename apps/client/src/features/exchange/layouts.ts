import type { AnkiFields, AnkiFinding, AnkiLayout, AnkiPart, AnkiSetup } from '@mlearn/contracts';
import type { BadgeState } from '@mlearn/ui/badge';
import { text, type Phrase, type Said } from '@mlearn/texts';
import type { LanguageOption } from '../linguistic';

export type FieldPart = keyof AnkiFields;
const parts: readonly FieldPart[] = ['word', 'reading', 'meaning', 'sound', 'sentence'];

export const partOptions: readonly { readonly value: FieldPart | 'none'; readonly label: Phrase }[] = [
  { value: 'word', label: text('card.word') }, { value: 'reading', label: text('card.reading') }, { value: 'meaning', label: text('knowledge.meaning') },
  { value: 'sound', label: text('anki.sound') }, { value: 'sentence', label: text('anki.sentence') }, { value: 'none', label: text('anki.notUsed') },
];

export const layoutKey = (layout: AnkiLayout) => [layout.noteType, ...layout.decks.map(deck => deck.id)].join(' ');

/** The note type, with its deck where another deck of it stands in a row of its own. */
export const layoutTitle = (layout: AnkiLayout, all: readonly AnkiLayout[]) =>
  all.some(other => other !== layout && other.noteType === layout.noteType)
    ? `${layout.noteTypeName} · ${layout.decks.map(deck => deck.name).join(', ')}` : layout.noteTypeName;

/** What a field is in this setup. */
export const fieldPart = (setup: AnkiSetup, field: string): FieldPart | null =>
  parts.find(part => setup.fields[part] === field) ?? null;

/** The setup after a field became something else. Whatever was that before is not used any more. */
export function withPart(setup: AnkiSetup, field: string, value: string): AnkiSetup {
  const fields = { ...setup.fields };
  for (const part of parts) if (fields[part] === field) fields[part] = null;
  const part = parts.find(known => known === value);
  if (part) fields[part] = field;
  return { ...setup, fields };
}

/** The choice that stands for the language, and whether it is one of the options. */
export function languageValue(setup: AnkiSetup, options: readonly LanguageOption<Said>[]) {
  const { language } = setup;
  if (!language) return null;
  const value = language.packageId ?? `name:${language.name}`;
  return { value, label: language.name, known: options.some(option => option.value === value) };
}

export function layoutState(layout: AnkiLayout): { readonly label: Phrase; readonly state: BadgeState } {
  switch (layout.state) {
    // Its notes come in as they are now. What is unsure stands beside the field.
    case 'unsure': return layout.importable ? { label: text('state.ready'), state: 'positive' } : { label: text('anki.notSure'), state: 'warning' };
    case 'ready': return { label: text('state.ready'), state: 'positive' };
    case 'waiting': return { label: layout.setup.language ? text('anki.waitsFor', { language: layout.setup.language.name }) : text('anki.waitsForLanguage'), state: 'info' };
    case 'left_out': return { label: text('anki.isLeftOut'), state: 'neutral' };
  }
}

const partNames: Record<AnkiPart, Phrase> = { language: text('language.title'), word: text('card.word'), reading: text('card.reading'), meaning: text('knowledge.meaning'), sound: text('anki.sound'), sentence: text('anki.sentence') };

/** How many notes and decks there are, and what is unsure though the notes are taken in. */
export function layoutSummary(layout: AnkiLayout): Phrase {
  const unsure = layout.state === 'unsure' && layout.importable
    ? layout.findings.filter(one => !one.sure).map(one => partNames[one.part]) : [];
  return text('facts.line', { facts: [text('anki.notes', { count: layout.notes }),
    ...layout.decks.length > 1 ? [text('anki.decks', { count: layout.decks.length })] : [],
    ...unsure.length ? [text('anki.unsureParts', { parts: unsure })] : []] });
}

/** Whether the learner can settle it by looking at this one choice. Too few notes make every part unsure alike, and a
 * part that holds if the language does is settled there. */
const canSettle = ({ sure, reason }: AnkiFinding) =>
  !sure && ['close', 'partly', 'only_one_left', 'unexplained', 'unread'].includes(reason);

/**
 * What to look at in a choice that is unsure, or nothing. A field that is not used is asked about if it may be the
 * part that is missing. Without a language that is what to choose first, and notes whose language has no package yet
 * cannot be read, so nothing is asked.
 */
export function doubtOf(layout: AnkiLayout, part: AnkiPart | null, field?: string): Phrase | null {
  if (layout.state === 'waiting' || layout.state === 'left_out' || !layout.setup.language) return null;
  if (part) {
    const finding = layout.findings.find(one => one.part === part);
    return finding && canSettle(finding) ? text('anki.isThisRight') : null;
  }
  const isFilled = field !== undefined && layout.examples.some(values => !!values[layout.fieldNames.indexOf(field)]);
  const missing = layout.findings.find(one => canSettle(one) && one.part !== 'language' && layout.setup.fields[one.part] === null);
  return isFilled && missing ? text('anki.isThisPart', { part: partNames[missing.part] }) : null;
}

/** The values of a field in a few real notes, on one line. */
export const exampleOf = (layout: AnkiLayout, index: number) =>
  layout.examples.map(values => (values[index] ?? '').replace(/\s*\n\s*/g, ' / ')).filter(Boolean).join('  ·  ');
