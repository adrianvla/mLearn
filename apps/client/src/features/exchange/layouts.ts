import type { AnkiFields, AnkiLayout, AnkiPart, AnkiReason, AnkiSetup } from '@mlearn/contracts';
import type { BadgeState } from '@mlearn/ui/badge';
import type { PackageOption } from './copy';

export type FieldPart = keyof AnkiFields;
const parts: readonly FieldPart[] = ['word', 'reading', 'meaning', 'sound', 'sentence'];

export const partOptions: readonly { readonly value: FieldPart | 'none'; readonly label: string }[] = [
  { value: 'word', label: 'Word' }, { value: 'reading', label: 'Reading' }, { value: 'meaning', label: 'Meaning' },
  { value: 'sound', label: 'Sound' }, { value: 'sentence', label: 'Sentence' }, { value: 'none', label: 'Not used' },
];

export const notes = (count: number) => `${count} ${count === 1 ? 'note' : 'notes'}`;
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
export function languageValue(setup: AnkiSetup, options: readonly PackageOption[]) {
  const { language } = setup;
  if (!language) return null;
  const value = language.packageId ?? `name:${language.name}`;
  return { value, label: language.name, known: options.some(option => option.value === value) };
}

export function layoutState(layout: AnkiLayout): { readonly label: string; readonly state: BadgeState } {
  switch (layout.state) {
    // Its notes come in as they are now. What is unsure stands beside the field.
    case 'unsure': return layout.importable ? { label: 'Ready', state: 'positive' } : { label: 'Check this', state: 'warning' };
    case 'ready': return { label: 'Ready', state: 'positive' };
    case 'waiting': return { label: `Waits for ${layout.setup.language?.name ?? 'its language'}`, state: 'info' };
    case 'left_out': return { label: 'Left out', state: 'neutral' };
  }
}

const partNames: Record<AnkiPart, string> = { language: 'Language', word: 'Word', reading: 'Reading', meaning: 'Meaning', sound: 'Sound', sentence: 'Sentence' };

/** How many notes and decks there are, and what is unsure though the notes are taken in. */
export function layoutSummary(layout: AnkiLayout): string {
  const unsure = layout.state === 'unsure' && layout.importable
    ? layout.findings.filter(one => !one.sure).map(one => partNames[one.part]) : [];
  return [notes(layout.notes), layout.decks.length > 1 ? `${layout.decks.length} decks` : '',
    unsure.length ? `${unsure.join(', ')} unsure` : ''].filter(Boolean).join(' · ');
}

function why(reason: AnkiReason): string | null {
  switch (reason) {
    case 'close': return 'Something else fits as well.';
    case 'partly': return 'Only a part of it could be read.';
    case 'few': return 'Too few notes to be sure.';
    case 'only_one_left': return 'Nothing confirms this.';
    case 'unexplained': return 'No installed language can read all of the fields.';
    case 'unread': return 'No installed language could read this.';
    // It holds if the language does, and the doubt stands there.
    default: return null;
  }
}

/**
 * Why a part is unsure, or nothing if it is sure. A field that is not used is unsure if it may be the
 * part that is missing, once there is a language that could tell. Notes whose language has no package yet
 * cannot be read, so nothing is asked.
 */
export function doubtOf(layout: AnkiLayout, part: AnkiPart | null, field?: string): string | null {
  if (layout.state === 'waiting' || layout.state === 'left_out') return null;
  if (part) {
    const finding = layout.findings.find(one => one.part === part);
    return finding && !finding.sure ? why(finding.reason) : null;
  }
  const isFilled = layout.setup.language && field !== undefined && layout.examples.some(values => !!values[layout.fieldNames.indexOf(field)]);
  const missing = layout.findings.find(one => !one.sure && one.part !== 'language' && layout.setup.fields[one.part] === null);
  return isFilled && missing ? why(missing.reason) : null;
}

/** The values of a field in a few real notes, on one line. */
export const exampleOf = (layout: AnkiLayout, index: number) =>
  layout.examples.map(values => (values[index] ?? '').replace(/\s*\n\s*/g, ' / ')).filter(Boolean).join('  ·  ');
