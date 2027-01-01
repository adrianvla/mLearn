import { prompt, text, type Phrase } from '@mlearn/texts';

export const explanationRequest = prompt(
  'Explain the selected text using its original source context. State uncertainty; do not grade the learner.',
  'Answer in these parts, each starting with its heading on its own line:',
  'Translation: a natural translation of the context.',
  'Explanation: what the selected text means here, and why.',
  'Grammar: one line for each main grammar point, written as "form: note", with the form in the quotation marks its own language uses. Leave this part out when there is none.',
);

export interface GrammarPoint { readonly point: string; readonly note: string }
export interface AnswerRegions {
  readonly translation: string;
  readonly explanation: string;
  readonly grammar: readonly GrammarPoint[];
}

type Region = keyof AnswerRegions;
const headings: Readonly<Record<string, Region>> = {
  translation: 'translation', explanation: 'explanation',
  grammar: 'grammar', 'grammar points': 'grammar', 'main grammar points': 'grammar',
};

/** A line that is only a region heading ("## Explanation", "**Translation:** text", "GRAMMAR:"), with any text after it. */
function headingOf(line: string): { readonly region: Region; readonly rest: string } | null {
  const bare = line.replace(/^\s*#{1,6}\s*/, '').replace(/\*\*|__/g, '').trim();
  const match = /^([A-Za-z ]+?)\s*(?::\s*(.*))?$/.exec(bare);
  const region = match ? headings[match[1].toLowerCase()] : undefined;
  return match && region ? { region, rest: (match[2] ?? '').trim() } : null;
}

/** A form is a few words and always comes with its note; anything else under the heading is prose, not a point. */
const grammarBounds = { points: 12, form: 120 };

function grammarPoints(lines: readonly string[]): GrammarPoint[] {
  const points: { point: string; note: string }[] = [];
  for (const raw of lines) {
    const line = raw.trim();
    if (!line) continue;
    const bullet = /^(?:[-*•]|\d+[.)])\s+(.*)$/.exec(line);
    const item = (bullet ? bullet[1] : line).replace(/\*\*/g, '');
    const split = /^(.+?)(?::|\s[—–-])\s+(.*)$/.exec(item);
    const last = points.at(-1);
    if (!bullet && !split && last) last.note = last.note ? `${last.note} ${line}` : line;
    else points.push(split ? { point: split[1].trim(), note: split[2].trim() } : { point: item.trim(), note: '' });
  }
  return points.filter(({ point, note }) => point && point.length <= grammarBounds.form && note).slice(0, grammarBounds.points);
}

/** Text before any heading is explanation, so an unstructured answer still has its region. */
export function answerRegions(answer: string): AnswerRegions {
  const lines: Record<Region, string[]> = { translation: [], explanation: [], grammar: [] };
  let current: Region = 'explanation';
  for (const line of answer.split('\n')) {
    const heading = headingOf(line);
    if (heading) current = heading.region;
    const rest = heading ? heading.rest : line;
    if (!heading || rest) lines[current].push(rest);
  }
  return {
    translation: lines.translation.join('\n').trim(),
    explanation: lines.explanation.join('\n').trim(),
    grammar: grammarPoints(lines.grammar),
  };
}

/** The source context around its selection; the locator counts UTF-8 bytes. */
export function contextParts(text: string, selectionStart: number, selectionEnd: number) {
  const bytes = new TextEncoder().encode(text);
  const decode = (from: number, to: number) => new TextDecoder().decode(bytes.subarray(from, to));
  return { before: decode(0, selectionStart), selected: decode(selectionStart, selectionEnd), after: decode(selectionEnd, bytes.length) };
}

const loopback = (host: string) => host === 'localhost' || host.endsWith('.localhost') || host.startsWith('127.') || host === '[::1]';

/** Where the answer was generated, never which provider: a loopback endpoint is this device, any other is cloud. */
export function provenance(endpoint: string | null): Phrase {
  if (endpoint === null || !URL.canParse(endpoint)) return text('explanation.byAi');
  return loopback(new URL(endpoint).hostname) ? text('explanation.byDevice') : text('explanation.byCloud');
}
