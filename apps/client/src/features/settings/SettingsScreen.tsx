import { useLocalSearchParams, useNavigation, useRouter } from 'expo-router';
import { useEffect, useRef, useState } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { Snapshot, ThemeDocument } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { WritingScope } from '@mlearn/ui/writing';
import { AppShell, Section, Row, SettingRow } from '@mlearn/ui/layout';
import { ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { TextField } from '@mlearn/ui/text-field';
import { Dialog } from '@mlearn/ui/dialog';
import { Switch } from '@mlearn/ui/switch';
import { applyTheme } from '@mlearn/theme/runtime';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { builtInThemes, initialTheme, parseThemePreview } from '@mlearn/theme';
import { Select } from '@mlearn/ui/select';
import type { IconName } from '@mlearn/ui/icon';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useViewPreferences } from '../../bootstrap/ViewPreferences';
import { LanguagePackageInstall, releaseVersion } from './LanguagePackageInstall';
import { usePackageInstall } from './usePackageInstall';
import { OcrModels } from './OcrModels';
import { InlineLevelScaleSetting, WordMarkSettings } from './InlineLevelScaleSetting';
import { VoiceSettings } from './VoiceSettings';
import { Backup } from './Backup';
import { Devices } from './Devices';
import { useLearningLanguage } from '../home';
import { ManagedAccounts } from './ManagedAccounts';
import { StorageHistory } from './StorageHistory';
import { AnkiConnection, ExchangeExport, ExchangeImport, ImportedSetups, packageOptions } from '../exchange';
import { OneWritingNotice, languageOption } from '../linguistic';
import { InterfaceLanguageSetting, InterfaceTexts } from './InterfaceLanguage';
import { useDeveloperMode } from '../../bootstrap/presentationPreferences';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { explained, failure, type Failure } from '../failure';

type FeedbackTarget = 'runtime' | 'plugin' | 'theme';
const failedAction: Record<FeedbackTarget, Phrase> = {
  runtime: text('settings.notReloaded'),
  plugin: text('developer.exampleFailed'),
  theme: text('theme.notSaved'),
};
type Feedback = { target: FeedbackTarget; message: Said; error: boolean; detail?: Said | null };

type SectionId = 'general' | 'reader' | 'ai' | 'plugins' | 'components' | 'data' | 'storage' | 'devices' | 'managed' | 'developer';
const sections: readonly { value: SectionId; label: Phrase; icon: IconName; terms: Phrase; developer?: true }[] = [
  { value: 'general', label: text('settings.general'), icon: 'settings', terms: text('settings.generalTerms') },
  { value: 'reader', label: text('settings.readingAids'), icon: 'book', terms: text('settings.readingTerms') },
  { value: 'ai', label: text('settings.ai'), icon: 'conversation', terms: text('settings.aiTerms') },
  { value: 'plugins', label: text('settings.languages'), icon: 'package', terms: text('settings.languagesTerms') },
  { value: 'components', label: text('settings.components'), icon: 'settings', terms: text('settings.componentsTerms') },
  { value: 'data', label: text('settings.data'), icon: 'sync', terms: text('settings.dataTerms') },
  { value: 'storage', label: text('settings.storage'), icon: 'clock', terms: text('settings.storageTerms') },
  { value: 'devices', label: text('settings.devices'), icon: 'sync', terms: text('settings.devicesTerms') },
  { value: 'managed', label: text('settings.institutions'), icon: 'book', terms: text('settings.institutionsTerms') },
  { value: 'developer', label: text('settings.developer'), icon: 'settings', terms: text('settings.developerTerms'), developer: true },
];
// Older links name the previous sections; they keep opening the section that now owns that content.
const sectionLinks: Record<string, SectionId> = {
  general: 'general', appearance: 'general', reader: 'reader', ai: 'ai', voice: 'ai',
  plugins: 'plugins', languages: 'plugins', components: 'components', developer: 'developer', runtime: 'developer',
  managed: 'managed', data: 'data', import: 'data', export: 'data', anki: 'data',
  devices: 'devices', storage: 'storage', history: 'storage',
};
const unavailableHere = text('settings.needsApp');
const codePolicyLabel: Record<string, Phrase> = {
  'desktop-downloaded': text('package.fromCatalog'),
  'mobile-bundled': text('package.included'),
};

export function SettingsScreen() {
  const read = useTexts();
  const host = useRuntime();
  const viewPreferences = useViewPreferences();
  const router = useRouter();
  const navigation = useNavigation();
  const params = useLocalSearchParams<{ section?: string }>();
  const { theme } = useUnistyles();
  const { width } = useWindowDimensions();
  const touch = useFormFactor() !== 'desktop';
  const [developerMode, setDeveloperMode] = useDeveloperMode();
  // The section lives in the URL, so a reload or a shared link reopens it.
  const chosen: SectionId = sectionLinks[params.section ?? ''] ?? 'general';
  const section: SectionId = chosen === 'developer' && !developerMode ? 'general' : chosen;
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const busyRef = useRef(false);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [loadError, setLoadError] = useState<Failure | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [name, setName] = useState('world');
  const [editing, setEditing] = useState(false);
  const [themeJson, setThemeJson] = useState(JSON.stringify(initialTheme, null, 2));
  const [search, setSearch] = useState('');
  // Counts what was taken in, so that the cards that are here are read again.
  const [taken, setTaken] = useState(0);
  const [previewTheme, setPreviewTheme] = useState((host.available ? host.initialTheme : undefined) ?? initialTheme);
  const packageInstall = usePackageInstall(host.available ? host.client : null,
    section === 'plugins' && snapshot?.codePolicy === 'desktop-downloaded', refresh);

  useEffect(() => {
    if (!host.available) return;
    let active = true;
    setLoadError(null);
    host.client.snapshot().then((value) => {
      if (!active) return;
      setSnapshot(value);
      viewPreferences.publish(value.viewPreferences ?? null);
      setThemeJson(JSON.stringify(value.theme, null, 2));
      applyTheme(value.theme);
    }).catch((cause: unknown) => { if (active) setLoadError(failure(cause, text('settings.lost'))); });
    return () => { active = false; };
  }, [host, loadAttempt]);

  async function refresh() {
    if (!host.available) return;
    const value = await host.client.snapshot();
    setSnapshot(value);
    viewPreferences.publish(value.viewPreferences ?? null);
    setThemeJson(JSON.stringify(value.theme, null, 2));
    applyTheme(value.theme);
  }
  function report(target: FeedbackTarget, message: Said) {
    setFeedback({ target, message, error: false });
  }
  function fail(target: FeedbackTarget, { message, detail }: Failure) {
    setFeedback({ target, message, error: true, detail });
  }
  function feedbackAt(target: FeedbackTarget) {
    if (!feedback || feedback.target !== target) return null;
    if (feedback.error) return <FailureNotice testID="runtime-message" message={feedback.message} detail={feedback.detail} />;
    return <Text testID="runtime-message" variant={target === 'theme' ? 'detail' : 'body'} muted={target === 'theme'}
      accessibilityLiveRegion="polite">{feedback.message}</Text>;
  }
  async function perform(target: FeedbackTarget, operation: () => Promise<void>) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setFeedback(null);
    try { await operation(); }
    catch (cause) { fail(target, failure(cause, failedAction[target])); }
    finally { busyRef.current = false; setBusy(false); }
  }
  async function saveTheme(theme: ThemeDocument) {
    if (!host.available || !snapshot) return;
    await host.client.saveTheme(theme, snapshot.revision);
    await refresh();
    setEditing(false);
  }
  const { languages, learning, missing, unsaved, choose } = useLearningLanguage(host.available ? host.client : null, snapshot?.installedPackages);
  const learningReady = learning !== undefined && !snapshot?.packageIssues?.some(issue => issue.packageId === learning.id);
  const installed = snapshot?.installedPackages.find((item) => item.id === 'example.hello');
  const canSave = host.available && snapshot !== null && !busy;
  const displayedTheme = snapshot?.theme ?? previewTheme;
  const selectedPreset = builtInThemes.find(preset =>
    preset.id === displayedTheme.id && preset.name === displayedTheme.name
    && preset.schemaVersion === displayedTheme.schemaVersion && preset.radius === displayedTheme.radius
    && preset.textScale === displayedTheme.textScale && preset.spacingScale === displayedTheme.spacingScale
    && Object.keys(displayedTheme.extensions).length === 0
    && (['background', 'surface', 'text', 'muted', 'accent', 'onAccent', 'border'] as const)
      .every(key => preset.colors[key] === displayedTheme.colors[key]));
  const themeOptions: { value: string; label: Said }[] = builtInThemes.map(preset => ({ value: preset.id, label: preset.name }));
  // A custom document may keep a preset ID. Its view-only value must still
  // let choosing that preset replace the custom document through native save.
  if (!selectedPreset) themeOptions.push({ value: 'custom', label: text('theme.custom', { theme: displayedTheme.name }) });
  const query = search.trim().toLowerCase();
  const visible = sections.filter(item => (!item.developer || developerMode) && read(item.terms).toLowerCase().includes(query));
  const current = sections.find(item => item.value === section)!;
  // Below the AppShell sidebar width the sections become one row: search beside a section switcher.
  const compact = width < 700;
  const switchable = visible.some(item => item.value === section) ? visible : [current, ...visible];
  const searchField = <TextField label={text('settings.search')} variant="search" value={search} maxLength={128}
    onChangeText={setSearch} placeholder={text('settings.searchPlaceholder')} autoCorrect={false} />;
  const noMatch = !visible.length ? <Row><Text muted variant="caption" selectable={false}>{text('settings.noMatch')}</Text>
    <Button label={text('action.clearSearch')} variant="secondary" size="compact" onPress={() => setSearch('')} /></Row> : null;
  const unavailable = !host.available ? <Text muted>{unavailableHere}</Text> : null;

  const leave = () => router.canGoBack() ? router.back() : router.replace('/');
  // The button leads to the page before this one and says so, unless that is Home.
  const state = navigation.getState();
  const before = state?.routes[state.index - 1], within = before?.state;
  const leadsHome = !before || before.name === '(management)' && (within?.routes[within.index ?? 0]?.name ?? 'index') === 'index';
  const leaveLabel = leadsHome ? text('place.home') : text('action.back');
  return <AppShell capsule={touch ? <ControlCapsule label={text('place.settings')}>
    <Button label={leaveLabel} icon="arrowLeft" iconOnly variant="capsule" size="compact" onPress={leave} />
  </ControlCapsule> : undefined} header={{ title: section === 'general' ? text('place.settings') : current.label, icon: current.icon,
    ...(section === 'general' ? { note: text('settings.subtitle') } : {}),
    ...(touch ? {} : { actions: <Button label={leaveLabel} icon="arrowLeft" iconOnly={compact} size="compact" variant="secondary" onPress={leave} /> }) }} navigation={compact ? <View style={[styles.chrome, styles.compactNavigation]}>
    <View style={styles.compactRow}>
      <View style={styles.compactItem}>{searchField}</View>
      <View style={styles.compactItem}><Select label={text('settings.section')} value={section}
        options={switchable.map(item => ({ value: item.value, label: item.label }))}
        onValueChange={value => router.setParams({ section: value })} /></View>
    </View>
    {noMatch}
  </View> : <View style={[styles.chrome, styles.sidebar]}>
    <View style={styles.search}>{searchField}</View>
    {visible.map(item =>
      <Button key={item.value} label={item.label} icon={item.icon}
        accessibilityState={{ selected: section === item.value }}
        variant="navigation" onPress={() => router.setParams({ section: item.value })} />)}
    {noMatch}
  </View>}>
      <View style={[styles.content, styles.chrome]}>
      {loadError ? <FailureNotice testID="settings-load-failure" message={loadError.message} detail={loadError.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('settings.retry')} variant="secondary"
          onPress={() => setLoadAttempt(value => value + 1)} />
      </FailureNotice> : null}
      {section === 'general' ? <Section title={text('language.title')}>
        <InterfaceLanguageSetting client={host.available ? host.client : null} />
        <SettingRow label={text('language.learning')} description={<Text variant="detail" muted>
          {host.available ? text('language.learningHelp') : unavailableHere}</Text>}>
          <View style={styles.learningPlace(compact)}><View style={styles.learning}>
            {snapshot && !languages.length ? <Button label={text('language.get')} variant="select" icon="chevronRight" iconPosition="trailing"
              onPress={() => router.setParams({ section: 'plugins' })} />
              : <Select label={text('language.learning')} value={learning?.id ?? ''} disabled={!learning && !missing}
                placeholder={missing ? text('language.choose') : host.available && !loadError ? text('state.loading') : text('state.unavailable')}
                options={languages.map(item => languageOption(item, text('language.unnamed')))}
                onValueChange={choose} />}
            {/* It has its place before the languages are known, so the settings below stay under a finger. */}
            <View style={styles.installed}>
              {learningReady ? <Text variant="detail" tone="success" selectable={false} numberOfLines={1}>{text('language.installed')}</Text>
                : missing ? <Text variant="detail" muted numberOfLines={1} accessibilityRole="alert">{text('language.gone')}</Text> : null}
            </View>
            {unsaved ? <FailureNotice size="row" message={unsaved.message} detail={unsaved.detail} /> : null}
          </View></View>
        </SettingRow>
      </Section> : null}
      {section === 'general' ? <Section title={text('settings.appearance')}>
        <SettingRow label={text('theme.title')} description={<Text variant="detail" muted>
          {!host.available ? text('theme.previewOnly') : loadError && !snapshot ? text('theme.notUntilLoaded') : text('theme.help')}</Text>}>
          <Select label={text('theme.select')} value={selectedPreset?.id ?? 'custom'}
            options={themeOptions}
            disabled={busy} onValueChange={id => {
              const preset = builtInThemes.find(value => value.id === id);
              if (!preset) return;
              if (canSave) void perform('theme', () => saveTheme(preset));
              else { setPreviewTheme(preset); applyTheme(preset); }
            }} />
        </SettingRow>
        {busy && feedback === null ? <Text variant="detail" muted accessibilityLiveRegion="polite">{text('state.savingNow')}</Text> : null}
        {!editing && feedbackAt('theme')}
        <SettingRow label={text('developer.mode')} description={<Text variant="detail" muted>{text('developer.modeHelp')}</Text>}>
          <Switch label={text('developer.mode')} value={developerMode} onValueChange={setDeveloperMode} />
        </SettingRow>
      </Section> : null}
      {section === 'reader' ? <Section title={text('settings.appearance')}>
        {!host.available ? unavailable : (snapshot
          ? <InlineLevelScaleSetting client={host.client} snapshot={snapshot} onSaved={refresh} />
          : <Text variant="detail" muted>{text('state.loading')}</Text>)}
      </Section> : null}
      {section === 'reader' && host.available ? <WordMarkSettings client={host.client} /> : null}
      {section === 'managed' ? host.available ? <ManagedAccounts client={host.client} /> : unavailable : null}
      {section === 'ai' ? <Section title={text('settings.voiceSection')}>
        {!host.available ? unavailable : <VoiceSettings client={host.client} speech={host.speech} />}
      </Section> : null}
      {section === 'plugins' ? <Section title={text('package.many')}>
        {!host.available ? unavailable : <>
          {snapshot?.packageIssues?.map(issue => <SettingRow key={issue.packageId} label={issue.name ?? issue.packageId} description={
              <FailureNotice {...explained(issue.failure, text('package.unusable'))} />}>
            {snapshot.codePolicy === 'desktop-downloaded' ? <Button label={text('package.installNamed', { package: issue.name ?? text('package.oneInside') })} variant="secondary"
              disabled={!snapshot.catalogConfigured || !packageInstall.canStart} onPress={() => packageInstall.start(issue.packageId)} /> : null}
          </SettingRow>)}
          {snapshot?.codePolicy !== 'desktop-downloaded' ? snapshot?.installedPackages.filter(item => item.capabilities.includes('read')).map(item =>
            <WritingScope.Provider key={item.id} value={item.writing ?? null}><SettingRow label={item.displayName ?? text('package.one')} description={
                <Text variant="detail" muted>{text('package.version', { version: releaseVersion(item.version) ?? '' })}</Text>
            }>
              <Text variant="detail" tone="success">{text('package.installed')}</Text>
            </SettingRow></WritingScope.Provider>) : null}
          {snapshot?.codePolicy === 'desktop-downloaded'
            ? <LanguagePackageInstall client={host.client} snapshot={snapshot} install={packageInstall} onRemoved={refresh} />
            : snapshot ? <Text muted>{snapshot.codePolicy === 'mobile-bundled'
              ? text('package.languagesIncluded') : text('package.noDownloads')}</Text>
            : <Text testID="language-packages-pending" variant="detail" muted>
              {loadError ? text('package.onceLoaded') : text('state.loading')}</Text>}
        </>}
      </Section> : null}
      {section === 'components' ? <Section title={text('ocr.title')}>
        {!host.available ? unavailable : host.ocrModels ? <OcrModels client={host.client} models={host.ocrModels} />
          : <Text muted>{text('ocr.builtIn')}</Text>}
      </Section> : null}
      {section === 'storage' ? host.available ? <StorageHistory client={host.client} /> : unavailable : null}
      {section === 'devices' ? host.available ? <Devices client={host.client} /> : unavailable : null}
      {section === 'data' ? <OneWritingNotice>
        {!host.available ? <Section title={text('backup.title')}>{unavailable}</Section> : host.exchange
          ? <Backup client={host.client} host={host.exchange} reload={host.reload} /> : null}
        <Section title={text('exchange.import')}>
          {!host.available ? unavailable : host.exchange
            ? <ExchangeImport client={host.client} host={host.exchange} packages={snapshot ? packageOptions(snapshot.installedPackages) : null}
              onImported={() => setTaken(value => value + 1)} />
            : <Text muted>{text('exchange.noImport')}</Text>}
        </Section>
        <Section title={text('cards.fromElsewhere')}>
          {!host.available ? unavailable : <ImportedSetups key={taken} client={host.client} packages={snapshot ? packageOptions(snapshot.installedPackages) : null} />}
        </Section>
        <Section title={text('exchange.export')}>
          {!host.available ? unavailable : host.exchange
            ? <ExchangeExport client={host.client} host={host.exchange} />
            : <Text muted>{text('exchange.noExport')}</Text>}
        </Section>
        <Section title={text('exchange.anki')}>
          {!host.available ? unavailable : <AnkiConnection client={host.client} packages={snapshot ? packageOptions(snapshot.installedPackages) : null}
            onImported={() => setTaken(value => value + 1)} />}
        </Section>
      </OneWritingNotice> : null}
      {section === 'developer' ? <>
      <Section title={text('developer.runtime')}>
      {!host.available ? <><Text>{host.label}</Text><Text muted>{host.reason}</Text></> : <>
        <SettingRow label={text('package.many')} description={<Text variant="detail" muted>
          {snapshot ? codePolicyLabel[snapshot.codePolicy] ?? text('package.fromDevice') : text('state.loading')}</Text>}>
          <Button label={text('settings.reload')} variant="secondary" disabled={busy} onPress={() => void perform('runtime', refresh)} />
        </SettingRow>
        {feedbackAt('runtime')}
      </>}
      </Section>
      <InterfaceTexts client={host.available ? host.client : null} />
      <Section title={text('developer.example')}>
      <View style={styles.runtimeExample}>
      <TextField label={text('developer.yourName')} value={name} onChangeText={setName} maxLength={128} autoCapitalize="none" editable={!busy} />
      <Row>
        {snapshot?.codePolicy === 'desktop-downloaded' && <Button label={text('developer.installExample')} variant="secondary" disabled={!snapshot.catalogConfigured || busy} onPress={() => void perform('plugin', async () => {
          if (!host.available) return;
          await host.client.installPackage(host.client.prepareInstall('example.hello')); await refresh();
        })} />}
        <Button label={text('developer.runExample')} disabled={!installed || busy || !name.trim()} onPress={() => void perform('plugin', async () => {
          if (!host.available) return;
          const result = await host.client.invokePlugin('example.hello', 'example::hello', { name });
          report('plugin', typeof result === 'object' && result !== null && 'message' in result && typeof result.message === 'string' ? result.message : JSON.stringify(result));
        })} />
        {feedbackAt('plugin')}
      </Row>
      {!host.available ? <Text variant="caption" muted>{text('developer.needsRuntime')}</Text>
        : !installed && snapshot?.codePolicy === 'desktop-downloaded' && snapshot.catalogConfigured ? <Text variant="caption" muted>{text('developer.installFirst')}</Text>
        : !installed && snapshot && snapshot.codePolicy !== 'desktop-downloaded' ? <Text variant="caption" muted>{text('developer.notBundled')}</Text> : null}
      {snapshot?.codePolicy === 'desktop-downloaded' && !snapshot.catalogConfigured && <Text variant="caption" muted>{text('developer.noCatalog')}</Text>}
      </View>
      </Section>
      <Section title={text('theme.customTitle')}>
        <SettingRow label={text('theme.document')} description={<Text variant="detail" muted>{text('theme.documentHelp')}</Text>}>
          <Dialog open={editing} onOpenChange={setEditing} title={text('theme.customTitle')}
            trigger={<Button label={text('theme.edit')} variant="secondary" />}>
            <TextField testID="theme-json-input" label={text('theme.json')} value={themeJson} onChangeText={setThemeJson} multiline maxLength={24000} autoCapitalize="none" autoCorrect={false} />
            <Button label={text('theme.save')} disabled={!canSave} onPress={() => void perform('theme', () => saveTheme(parseThemePreview(themeJson)))} />
            {!canSave && <Text variant="caption" muted>{text('theme.needsRuntime')}</Text>}
            {editing && feedback?.target === 'theme' && feedback.error ? feedbackAt('theme') : null}
          </Dialog>
        </SettingRow>
        {!editing && feedbackAt('theme')}
      </Section>
      </> : null}
      </View>
  </AppShell>;
}

const styles = StyleSheet.create(theme => ({
  chrome: { _web: { userSelect: 'none' } },
  sidebar: { gap: theme.spacing.tiny },
  search: { width: '100%', marginBottom: theme.spacing.small },
  compactNavigation: { width: '100%', gap: theme.spacing.tiny },
  compactRow: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.compact },
  compactItem: { flex: 1, minWidth: 0 },
  content: { minWidth: 0, gap: theme.spacing.large, paddingTop: theme.spacing.compact },
  // As wide whatever stands in it, so its text never decides whether the row wraps.
  learningPlace: (compact: boolean) => ({ width: 220 * theme.textScale, maxWidth: '100%', alignItems: compact ? 'flex-start' : 'flex-end' }),
  learning: { maxWidth: '100%', gap: theme.spacing.small },
  installed: { minHeight: theme.typography.detail.lineHeight },
  runtimeExample: { gap: theme.spacing.medium },
}));
