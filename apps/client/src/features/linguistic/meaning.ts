/** The short meanings in a dictionary text, which separates them with semicolons. Quoted usage examples that some
 * dictionaries inline between them are left out, unless there is nothing else. */
export function shortMeanings(text: string): readonly string[] {
    const parts = readable(text).split(';').map(part => part.trim()).filter(Boolean);
    const meanings = parts.filter(part => !quoted.test(part));
    return meanings.length ? meanings : parts;
}

/** The meanings on one line, as every surface that names a word's meaning shows them. */
export const meaningLine = (text: string) => shortMeanings(text).join(', ');

/** Dictionary text as it reads on screen: some dictionaries mark quoted words in TeX style ("followed by `to'"),
 * which reads as typographic quotes ("followed by ‘to’"). */
export function readable(text: string): string {
    return text.replace(/`([^`']+)'/g, '‘$1’');
}

const quoted = /^["“].*["”]$/;
