import { useEffect, useRef, useState } from 'react';
import type { Environment, LevelScale, Request, Snapshot, WordMark } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { failedAs } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Section, SettingRow } from '@mlearn/ui/layout';
import { Switch } from '@mlearn/ui/switch';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Said } from '@mlearn/texts';
import { useViewPreferences, useWordMarkChoice } from '../../bootstrap/ViewPreferences';
import { failure, type Failure } from '../failure';
import { environmentLabel } from '../results';

type Command = Extract<Request, { type: 'save_inline_level_scale' | 'save_star_collapse' }>;

/** Where words are drawn, and what can be drawn around them there. */
const places: { readonly [Mark in WordMark]: readonly Environment[] } = {
  level: ['reader', 'watch', 'messenger', 'knowledge'], reading: ['reader', 'watch', 'messenger'],
};

export function WordMarkSettings({ client }: { readonly client: RuntimeClient }) {
  const { value } = useViewPreferences();
  const choose = useWordMarkChoice(client);
  const [unsaved, setUnsaved] = useState<{ readonly mark: WordMark; readonly said: Failure; readonly retry: () => void } | null>(null);
  function show(environment: Environment, mark: WordMark, shown: boolean) {
    setUnsaved(null);
    void choose(environment, mark, shown).catch((cause: unknown) => setUnsaved({ mark,
      said: failure(cause, text('settings.changeNotSaved')), retry: () => show(environment, mark, shown) }));
  }
  return <>{(['level', 'reading'] as const).map(mark => <Section key={mark} title={text(`marks.${mark}`)}>
    <Text variant="detail" muted>{text(`marks.${mark}Help`)}</Text>
    {places[mark].map(environment => <SettingRow key={environment} label={environmentLabel(environment)}>
      <Switch label={text('marks.at', { mark: text(`marks.${mark}`), place: environmentLabel(environment) })} disabled={!value}
        value={value?.marks.find(marks => marks.environment === environment)?.[mark] ?? false} onValueChange={on => show(environment, mark, on)} />
    </SettingRow>)}
    {unsaved?.mark === mark ? <FailureNotice message={unsaved.said.message} detail={unsaved.said.detail}>
      <Button label={text('action.retry')} variant="quiet" onPress={unsaved.retry} /></FailureNotice> : null}
  </Section>)}</>;
}

export function InlineLevelScaleSetting({ client, snapshot, onSaved }: {
  readonly client: RuntimeClient;
  readonly snapshot: Snapshot;
  readonly onSaved: () => Promise<void>;
}) {
  const [scales, setScales] = useState<LevelScale[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<Failure | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [errorTarget, setErrorTarget] = useState<'scale' | 'collapse'>('scale');
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<Command | null>(null);
  const [reload, setReload] = useState(0);
  const admitted = useRef(false);
  const packages = snapshot.installedPackages.filter(item => item.capabilities.includes('describe'))
    .map(item => item.id).join('\n');
  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadError(null);
    async function load() {
      const available: LevelScale[] = [];
      // Language execution has a bounded shared admission owner, not one worker per option.
      for (const id of packages.split('\n').filter(Boolean)) {
        const description = await client.describeLanguage(id);
        if (!active) return;
        available.push(...description.levelScales ?? []);
      }
      if (active) setScales(available);
    }
    void load().catch((cause: unknown) => {
      if (active) setLoadError(failure(cause, text('levels.lost')));
    }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [client, packages, reload]);

  async function save(command: Command) {
    if (admitted.current) return;
    admitted.current = true;
    setBusy(true);
    setError(null);
    setErrorTarget(command.type === 'save_star_collapse' ? 'collapse' : 'scale');
    setPending(command);
    try {
      if (command.type === 'save_star_collapse') await client.saveStarCollapse(command);
      else await client.saveInlineLevelScale(command);
      await onSaved();
      setPending(null);
    } catch (cause) {
      if (failedAs(cause, 'changed', 'declined')) {
        setPending(null);
        try { await onSaved(); }
        catch (refreshError) {
          setError(failure(refreshError, text('settings.notRefreshed')));
          return;
        }
      }
      setError(failure(cause, text('settings.changeNotSaved')));
    } finally {
      admitted.current = false;
      setBusy(false);
    }
  }
  const chosen = snapshot.viewPreferences?.inlineLevelScaleChosen ?? false;
  const selected = snapshot.viewPreferences?.inlineLevelScale ?? null;
  const current = chosen ? selected ?? 'none' : 'language';
  const options: { value: string; label: Said }[] = [{ value: 'language', label: text('levels.languageDefault') }, { value: 'none', label: text('levels.none') },
    ...scales.map(scale => ({ value: scale.id, label: scale.label }))];
  if (selected && !scales.some(scale => scale.id === selected))
    options.push({ value: selected, label: text('levels.unavailable') });
  function feedback(target: 'scale' | 'collapse') {
    if (errorTarget !== target) return null;
    const retry = pending && !busy ? <Button label={target === 'scale' ? text('levels.retryMarks') : text('levels.retryDisplay')}
      variant="quiet" onPress={() => void save(pending)} /> : null;
    return error ? <FailureNotice message={error.message} detail={error.detail}>{retry}</FailureNotice> : retry;
  }
  return <><SettingRow label={text('levels.marks')} description={<Text variant="detail" muted>
      {!loading && !loadError && !scales.length ? text('levels.noScale') : text('levels.help')}</Text>}>
    <Select label={text('levels.marks')} value={current} options={options}
      disabled={loading || !!loadError || busy || pending !== null}
      onValueChange={value => {
        if (value === current) return;
        const revision = snapshot.viewPreferences?.revision ?? 0;
        void save(value === 'language'
          ? client.prepareInlineLevelScale(null, revision, true)
          : client.prepareInlineLevelScale(value === 'none' ? null : value, revision));
      }} />
    {loading ? <Text variant="detail" muted>{text('levels.loading')}</Text> : null}
    {busy ? <Text variant="detail" muted accessibilityLiveRegion="polite">{text('state.savingNow')}</Text> : null}
    {loadError ? <FailureNotice message={loadError.message} detail={loadError.detail}>
      <Button label={text('levels.reload')} variant="quiet" onPress={() => setReload(value => value + 1)} /></FailureNotice> : null}
    {feedback('scale')}
  </SettingRow>
  <SettingRow label={text('levels.display')} description={<Text variant="detail" muted>{text('levels.displayHelp')}</Text>}>
    <Select label={text('levels.display')} value={snapshot.viewPreferences?.starCollapse ?? 'auto'}
      options={[{value:'auto',label:text('levels.fit')},{value:'always',label:text('levels.compact')},{value:'never',label:text('levels.showAll')}]}
      disabled={busy || pending !== null} onValueChange={value => {
        if ((value === 'auto' || value === 'always' || value === 'never') && value !== (snapshot.viewPreferences?.starCollapse ?? 'auto'))
          void save(client.prepareStarCollapse(value, snapshot.viewPreferences?.revision ?? 0));
      }} />
    {feedback('collapse')}
  </SettingRow></>;
}
