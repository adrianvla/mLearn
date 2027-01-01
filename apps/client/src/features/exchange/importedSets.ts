import type { ImportColumns, ColumnFinding, ImportedSet, ColumnPart, ImportSetup } from '@mlearn/contracts';
import type { BadgeState } from '@mlearn/ui/badge';
import { text, type Phrase, type Said } from '@mlearn/texts';
import type { LanguageOption } from '../linguistic';

export type FieldPart = keyof ImportColumns;
const parts: readonly FieldPart[] = ['word', 'reading', 'meaning', 'sound', 'sentence', 'picture'];

export const partOptions: readonly { readonly value: FieldPart | 'none'; readonly label: Phrase }[] = [
  { value: 'word', label: text('card.word') }, { value: 'reading', label: text('card.reading') }, { value: 'meaning', label: text('knowledge.meaning') },
  { value: 'sound', label: text('imported.sound') }, { value: 'sentence', label: text('imported.sentence') }, { value: 'picture', label: text('imported.picture') }, { value: 'none', label: text('imported.notUsed') },
];

export const layoutKey = (layout: ImportedSet) => [layout.kind, ...layout.groups.map(group => group.id)].join(' ');

/** The note type, with its deck where another deck of it stands in a row of its own. */
export const layoutTitle = (layout: ImportedSet, all: readonly ImportedSet[]) =>
  all.some(other => other !== layout && other.kind === layout.kind)
    ? `${layout.name} · ${layout.groups.map(group => group.name).join(', ')}` : layout.name;

/** What a field is in this setup. */
export const fieldPart = (setup: ImportSetup, field: string): FieldPart | null =>
  parts.find(part => setup.columns[part] === field) ?? null;

/** The setup after a field became something else. Whatever was that before is not used any more. */
export function withPart(setup: ImportSetup, field: string, value: string): ImportSetup {
  const columns = { ...setup.columns };
  for (const part of parts) if (columns[part] === field) columns[part] = null;
  const part = parts.find(known => known === value);
  if (part) columns[part] = field;
  return { ...setup, columns };
}

/** The choice that stands for the language, and whether it is one of the options. */
export function languageValue(setup: ImportSetup, options: readonly LanguageOption<Said>[]) {
  const { language } = setup;
  if (!language) return null;
  const value = language.packageId ?? `name:${language.name}`;
  return { value, label: language.name, known: options.some(option => option.value === value) };
}

export function layoutState(layout: ImportedSet): { readonly label: Phrase; readonly state: BadgeState } {
  switch (layout.state) {
    // Its notes come in as they are now. What is unsure stands beside the field.
    case 'unsure': return layout.importable ? { label: text('state.ready'), state: 'positive' } : { label: text('imported.notSure'), state: 'warning' };
    case 'ready': return { label: text('state.ready'), state: 'positive' };
    case 'waiting': return { label: layout.setup.language ? text('imported.waitsFor', { language: layout.setup.language.name }) : text('imported.waitsForLanguage'), state: 'info' };
    case 'left_out': return { label: text('imported.isLeftOut'), state: 'neutral' };
  }
}

const partNames: Record<ColumnPart, Phrase> = { language: text('language.title'), word: text('card.word'), reading: text('card.reading'), meaning: text('knowledge.meaning'), sound: text('imported.sound'), sentence: text('imported.sentence'), picture: text('imported.picture') };

/** How many notes and decks there are, and what is unsure though the notes are taken in. */
export function layoutSummary(layout: ImportedSet): Phrase {
  const unsure = layout.state === 'unsure' && layout.importable
    ? layout.findings.filter(one => !one.sure).map(one => partNames[one.part]) : [];
  return text('facts.line', { facts: [text('anki.notes', { count: layout.rows }),
    ...layout.groups.length > 1 ? [text('anki.decks', { count: layout.groups.length })] : [],
    ...unsure.length ? [text('imported.unsureParts', { parts: unsure })] : []] });
}

/** Whether the learner can settle it by looking at this one choice. Too few notes make every part unsure alike, and a
 * part that holds if the language does is settled there. */
const canSettle = ({ sure, reason }: ColumnFinding) =>
  !sure && ['close', 'partly', 'only_one_left', 'unexplained', 'unread', 'holds_more'].includes(reason);

/**
 * What to look at in a choice that is unsure, or nothing. A field that is not used is asked about if it may be the
 * part that is missing. Without a language that is what to choose first, and notes whose language has no package yet
 * cannot be read, so nothing is asked.
 */
export function doubtOf(layout: ImportedSet, part: ColumnPart | null, field?: string): Phrase | null {
  if (layout.state === 'waiting' || layout.state === 'left_out' || !layout.setup.language) return null;
  if (part) {
    const finding = layout.findings.find(one => one.part === part);
    if (!finding || !canSettle(finding)) return null;
    return finding.reason === 'holds_more' ? text('imported.holdsMore') : text('imported.isThisRight');
  }
  const isFilled = field !== undefined && layout.examples.some(values => !!values[layout.columnNames.indexOf(field)]);
  const missing = layout.findings.find(one => canSettle(one) && one.part !== 'language' && layout.setup.columns[one.part] === null);
  return isFilled && missing ? text('imported.isThisPart', { part: partNames[missing.part] }) : null;
}

/** The values of a field in a few real notes, on one line. */
export const exampleOf = (layout: ImportedSet, index: number) =>
  layout.examples.map(values => (values[index] ?? '').replace(/\s*\n\s*/g, ' / ')).filter(Boolean).join('  ·  ');
