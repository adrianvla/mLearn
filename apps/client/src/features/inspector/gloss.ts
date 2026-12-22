/** The one-line gloss for a dictionary summary: its first sense, without the quoted usage examples some
 * dictionaries inline between senses ('a young person of either sex; "she writes books for children"').
 * The full senses stay in the Inspector's details. */
export function firstSense(summary: string): string {
    const quoted = /^["“].*["”]$/;
    return summary.split(';').map(part => part.trim()).find(part => part && !quoted.test(part)) ?? summary.trim();
}
