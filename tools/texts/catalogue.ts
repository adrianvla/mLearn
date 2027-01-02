import { categories, counted, formsOf, variables, wordingOf, type Entry, type Kind, type Wording } from '../../packages/texts/src/pattern';

export type Catalogue = Readonly<Record<string, Entry>>;
const message = (error: unknown) => error instanceof Error ? error.message : String(error);

function wordingProblems(language: string, wording: Wording): string[] {
  try {
    if (formsOf(wording).some(form => typeof form !== 'string' || !form.trim())) return ['has an empty text'];
    variables(wording);
    if (typeof wording === 'string') return [];
    counted(wording);
    const needed = new Intl.PluralRules(language).resolvedOptions().pluralCategories;
    const has = Object.keys(wording);
    return [...needed.filter(category => !has.includes(category)).map(category => `needs the form "${category}" in ${language}`),
      ...has.filter(category => !needed.some(known => known === category)).map(category =>
        categories.some(known => known === category) ? `has the form "${category}", which ${language} does not use` : `has "${category}", which is no plural form`)];
  } catch (error) { return [message(error)]; }
}
const signature = (wording: Wording) => [...variables(wording)].map(([name, kind]) => `{${name}:${kind}}`).sort().join(' ');

/** Everything that is wrong with the catalogue, in words for the person who wrote it. */
export function problems(english: Catalogue, translations: Readonly<Record<string, Catalogue>>): string[] {
  const found: string[] = [];
  const say = (language: string, key: string, what: string) => found.push(`${language}.json: ${key} ${what}.`.replace(/\.\.$/u, '.'));
  for (const [key, entry] of Object.entries(english)) {
    if (!/^[a-z][A-Za-z0-9]*(\.[a-z][A-Za-z0-9]*)+$/u.test(key)) say('en', key, 'is no key. Write what the text means, like watch.subtitleGone');
    for (const what of wordingProblems('en', wordingOf(entry))) say('en', key, what);
  }
  const keys = Object.keys(english);
  if (keys.join() !== [...keys].sort().join()) found.push('en.json: the keys are not in alphabetical order.');
  if (found.length) return found;
  for (const [language, catalogue] of Object.entries(translations)) for (const [key, entry] of Object.entries(catalogue)) {
    const source = english[key];
    if (source === undefined) { say(language, key, 'is not in en.json'); continue; }
    const own = wordingProblems(language, wordingOf(entry));
    for (const what of own) say(language, key, what);
    if (!own.length && signature(wordingOf(entry)) !== signature(wordingOf(source))) say(language, key, `has other variables than the English text: ${signature(wordingOf(source)) || 'none'}`);
    if (typeof entry === 'string' || !('text' in entry) || JSON.stringify(entry.en) !== JSON.stringify(wordingOf(source)))
      say(language, key, 'does not say which English text it translates, or that text has changed since');
  }
  return found;
}

/** Whether every catalogue on the disk is a language of the interface, and the other way round. */
export function unlisted(files: readonly string[], languages: readonly string[]): string[] {
  const onDisk = files.map(file => file.replace(/\.json$/u, ''));
  return [...onDisk.filter(language => !languages.includes(language)).map(language => `${language}.json is no language of packages/texts/src/languages.ts.`),
    ...languages.filter(language => !onDisk.includes(language)).map(language => `The language ${language} has no ${language}.json.`)];
}

const START = 'start.';
/** The texts that are needed before there is a window, as Rust, in every language that has all texts of the interface. */
export function startTextsOf(english: Catalogue, translations: Readonly<Record<string, Catalogue>>): string {
  const all = Object.keys(english);
  const complete = Object.entries({ en: english, ...translations }).filter(([, catalogue]) => all.every(key => catalogue[key] !== undefined));
  const named = (language: string) => `${language[0]!.toUpperCase()}${language.slice(1)}`;
  const functions = all.filter(key => key.startsWith(START)).map(key => {
    const name = key.slice(START.length).replace(/[A-Z]/gu, letter => `_${letter.toLowerCase()}`);
    const given = [...variables(wordingOf(english[key]!)).keys()];
    const arms = complete.map(([language, catalogue]) => {
      const wording = wordingOf(catalogue[key]!);
      if (typeof wording !== 'string') throw new Error(`${key} has forms. A text of the start has one.`);
      const said = JSON.stringify(wording.replace(/\{([a-z][A-Za-z]*):text\}/gu, '{$1}'));
      return `        Language::${named(language)} => ${given.length ? `format!(${said})` : said},`;
    });
    return `pub(super) ${given.length ? '' : 'const '}fn ${name}(language: Language${given.map(one => `, ${one}: &str`).join('')}) -> ${given.length ? 'String' : "&'static str"} {
    match language {
${arms.join('\n')}
    }
}`;
  });
  return `//! Made from packages/texts/catalogue by \`npm run texts\`.

/// The languages of the interface that have every text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Language {
${complete.map(([language]) => `    ${named(language)},`).join('\n')}
}

pub(super) const LANGUAGES: &[(&str, Language)] = &[${complete.map(([language]) => `("${language}", Language::${named(language)})`).join(', ')}];

${functions.join('\n\n')}
`;
}

const typed = (vars: ReadonlyMap<string, Kind>) => vars.size
  ? `{ ${[...vars].map(([name, kind]) => `readonly ${name}: Values['${kind}']`).join('; ')} }` : 'Record<never, never>';
/** The keys with the types of their variables, as TypeScript. */
export const keysOf = (english: Catalogue): string => `// Made from catalogue/en.json by \`npm run texts\`.
import type { Values } from './texts';

export interface Texts {
${Object.entries(english).map(([key, entry]) => `  readonly '${key}': ${typed(variables(wordingOf(entry)))};`).join('\n')}
}
`;

/** What macOS says when it asks for the microphone. */
export const permissionsOf = (english: Catalogue): string => {
  const wording = wordingOf(english['permission.microphone']!);
  if (typeof wording !== 'string' || /[<>&]/u.test(wording)) throw new Error('permission.microphone has to be one plain sentence.');
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- Made from packages/texts/catalogue/en.json by \`npm run texts\`. -->
<plist version="1.0">
<dict>
  <key>NSMicrophoneUsageDescription</key>
  <string>${wording}</string>
</dict>
</plist>
`;
};
