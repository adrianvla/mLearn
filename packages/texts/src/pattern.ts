/** What a variable can be. The type stands in the text, `{count:number}`, and decides how the value is written. `plural` picks
 * the form and writes nothing, for a word whose number stands beside it. `facts` stand beside each other with a dot between. */
export const kinds = ['text', 'number', 'plural', 'numeral', 'tenths', 'hundredths', 'percent', 'size', 'filesize', 'duration', 'date', 'datetime', 'time', 'clock', 'day', 'month', 'ago', 'list', 'series', 'facts', 'language', 'quote'] as const;
export type Kind = typeof kinds[number];
export type Piece = string | { readonly name: string; readonly kind: Kind };
export const categories = ['zero', 'one', 'two', 'few', 'many', 'other'] as const;
export type Plural = { readonly other: string } & { readonly [category in typeof categories[number]]?: string };
export type Wording = string | Plural;
/** A text as the catalogue holds it. A note is for translators, a translation also says which English it is of. */
export type Entry = Wording | { readonly text: Wording; readonly note?: string; readonly en?: Wording; readonly origin?: string };

const isKind = (kind: string): kind is Kind => kinds.some(known => known === kind);
export const wordingOf = (entry: Entry): Wording => typeof entry !== 'string' && 'text' in entry ? entry.text : entry;
export const formsOf = (wording: Wording): readonly string[] => typeof wording === 'string' ? [wording] : Object.values(wording);

const read = new Map<string, readonly Piece[]>();
/** Reads `Saved {at:datetime}`. Anything in braces that is no variable is a mistake in the catalogue. */
export function pieces(text: string): readonly Piece[] {
  const known = read.get(text);
  if (known) return known;
  const found: Piece[] = [];
  let end = 0;
  for (const match of text.matchAll(/\{([^{}]*)\}/gu)) {
    const [, name = '', kind = ''] = /^([a-z][A-Za-z]*):([a-z]+)$/u.exec(match[1] ?? '') ?? [];
    if (!name || !isKind(kind)) throw new Error(`${match[0]} is no variable. Write {name:type}, with one of ${kinds.join(', ')}.`);
    if (match.index > end) found.push(text.slice(end, match.index));
    found.push({ name, kind });
    end = match.index + match[0].length;
  }
  if (end < text.length) found.push(text.slice(end));
  if (found.some(piece => typeof piece === 'string' && /[{}]/u.test(piece))) throw new Error(`A brace in "${text}" is not closed.`);
  read.set(text, found);
  return found;
}

export function variables(wording: Wording): ReadonlyMap<string, Kind> {
  const found = new Map<string, Kind>();
  for (const form of formsOf(wording)) for (const piece of pieces(form)) {
    if (typeof piece === 'string') continue;
    if ((found.get(piece.name) ?? piece.kind) !== piece.kind) throw new Error(`{${piece.name}} has two types.`);
    found.set(piece.name, piece.kind);
  }
  return found;
}

/** The number that picks the form of a plural: the only one, or `count` where there are several. */
export function counted(wording: Plural): string {
  const numbers = [...variables(wording)].filter(([, kind]) => kind === 'number' || kind === 'numeral' || kind === 'plural').map(([name]) => name);
  const [name] = numbers.length === 1 ? numbers : numbers.filter(number => number === 'count');
  if (!name) throw new Error('A plural needs one number, or one that is called count.');
  return name;
}
