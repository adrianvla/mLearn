/** The one-line gloss for a dictionary summary: its first sense, without the quoted usage examples some
 * dictionaries inline between senses ('a young person of either sex; "she writes books for children"').
 * The full senses stay in the Inspector's details. */
export function firstSense(summary: string): string {
    return meanings(summary)[0] ?? readable(summary).trim();
}

/** The full gloss: its meaning, and apart from it the quoted usage examples inlined between senses. A summary that is
 * only examples keeps them as its meaning, so the entry never reads empty. */
export function glossParts(summary: string): { readonly meaning: string; readonly examples: readonly string[] } {
    const found = meanings(summary);
    if (!found.length) return { meaning: readable(summary).trim(), examples: [] };
    return { meaning: found.join('; '), examples: parts(summary).filter(part => quoted.test(part)) };
}

/** Dictionary text as it reads on screen: some dictionaries mark quoted words in TeX style ("followed by `to'"),
 * which reads as typographic quotes ("followed by ‘to’"). */
export function readable(text: string): string {
    return text.replace(/`([^`']+)'/g, '‘$1’');
}

const quoted = /^["“].*["”]$/;
const parts = (summary: string) => readable(summary).split(';').map(part => part.trim()).filter(Boolean);
const meanings = (summary: string) => parts(summary).filter(part => !quoted.test(part));
