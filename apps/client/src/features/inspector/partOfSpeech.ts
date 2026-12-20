/** Short forms of the grammatical category names dictionaries use; any other label is shown as the package supplied it. */
const abbreviations: Readonly<Record<string, string>> = {
    noun: 'n.', verb: 'v.', adjective: 'adj.', adverb: 'adv.', pronoun: 'pron.', preposition: 'prep.',
    conjunction: 'conj.', interjection: 'interj.', particle: 'part.', auxiliary: 'aux.', determiner: 'det.',
    numeral: 'num.', counter: 'ctr.', prefix: 'pref.', suffix: 'suf.', expression: 'expr.',
};

/** The category label without its qualifier ("noun (common)" is "n."). */
export function shortPartOfSpeech(label: string): string {
    const base = label.split(' (')[0]?.trim() ?? label;
    return abbreviations[base.toLowerCase()] ?? base;
}
