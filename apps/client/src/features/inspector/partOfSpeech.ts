/** The plain words for the abbreviations dictionaries print for a grammatical category. */
const names: Readonly<Record<string, string>> = {
    n: 'noun', v: 'verb', adj: 'adjective', adv: 'adverb', pron: 'pronoun', prep: 'preposition',
    conj: 'conjunction', interj: 'interjection', int: 'interjection', part: 'particle', aux: 'auxiliary',
    det: 'determiner', num: 'numeral', ctr: 'counter', pref: 'prefix', suf: 'suffix', expr: 'expression',
};

/** The category label as a plain word, without its qualifier ("noun (common)" and "n." are both "noun").
 * A label that is not a known abbreviation is shown as the package supplied it. */
export function shortPartOfSpeech(label: string): string {
    const base = label.split(' (')[0]?.trim() ?? label;
    return names[base.toLowerCase().replace(/\.$/, '')] ?? base;
}
