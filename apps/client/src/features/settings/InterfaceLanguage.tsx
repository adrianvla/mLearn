import { useState } from 'react';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { coverage, endonym, interfaceLanguage, languages, quote, systemLanguages, text, type Language, type Phrase } from '@mlearn/texts';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Facts, Section, SettingRow } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Switch } from '@mlearn/ui/switch';
import { Text } from '@mlearn/ui/text';
import { useViewChoice, useViewPreferences } from '../../bootstrap/ViewPreferences';
import { failure, type Failure } from '../failure';

const own = (language: Language) => quote(endonym(language), language);
/** A language by its own name, and how much of the app it has as long as something is missing. */
function named(language: Language): Phrase {
  if (language === 'xx-long') return text('language.long');
  const { has, all } = coverage(language);
  // Not rounded up: only a language that has everything says nothing.
  return has < all ? text('language.partly', { language: own(language), share: Math.floor(100 * has / all) / 100 }) : text('language.named', { language: own(language) });
}

function useInterfaceChoice(client: RuntimeClient | null) {
  const chosen = useViewPreferences().value?.interfaceLanguage ?? null;
  const save = useViewChoice();
  const [unsaved, setUnsaved] = useState<Failure | null>(null);
  const choose = (language: string | null) => {
    if (!client) return;
    setUnsaved(null);
    save({ interfaceLanguage: language }, () => client.chooseInterfaceLanguage(language))
      .catch((cause: unknown) => setUnsaved(failure(cause, text('language.notChosen'))));
  };
  return { chosen, choose, notice: unsaved ? <FailureNotice size="row" message={unsaved.message} detail={unsaved.detail} /> : null };
}

const system = 'system';
export function InterfaceLanguageSetting({ client }: { readonly client: RuntimeClient | null }) {
  const { chosen, choose, notice } = useInterfaceChoice(client);
  const listed = languages.filter(language => language !== 'xx-long' || chosen === language);
  return <SettingRow label={text('language.app')} description={<Text variant="detail" muted>{text('language.appHelp')}</Text>} notice={notice}>
    <Select label={text('language.app')} value={listed.find(language => language === chosen) ?? system} disabled={!client}
      options={[{ value: system, label: text('language.system', { language: named(interfaceLanguage(null, systemLanguages())) }) },
        ...listed.map(language => ({ value: language, label: named(language) }))]}
      onValueChange={value => choose(value === system ? null : value)} />
  </SettingRow>;
}

/** For who writes the texts: what each language lacks, and the made-up language that shows what has no key. */
export function InterfaceTexts({ client }: { readonly client: RuntimeClient | null }) {
  const { chosen, choose, notice } = useInterfaceChoice(client);
  return <Section title={text('language.texts')}>
    <Facts testID="interface-texts" facts={languages.filter(language => language !== 'en' && language !== 'xx-long').map(language => {
      const { has, all } = coverage(language);
      return { label: text('language.named', { language: own(language) }), value: text('language.missing', { missing: all - has, all }) };
    })} />
    <SettingRow label={text('language.long')} description={<Text variant="detail" muted>{text('language.longHelp')}</Text>} notice={notice}>
      <Switch label={text('language.long')} value={chosen === 'xx-long'} disabled={!client} onValueChange={on => choose(on ? 'xx-long' : null)} />
    </SettingRow>
  </Section>;
}
