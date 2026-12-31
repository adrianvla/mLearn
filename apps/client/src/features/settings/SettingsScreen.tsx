import { useLocalSearchParams, useRouter } from 'expo-router';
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
import { builtInThemes, initialTheme, parseThemePreview } from '@mlearn/theme';
import { Select } from '@mlearn/ui/select';
import { Icon, type IconName } from '@mlearn/ui/icon';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useViewPreferences } from '../../bootstrap/ViewPreferences';
import { LanguagePackageInstall, releaseVersion } from './LanguagePackageInstall';
import { usePackageInstall } from './usePackageInstall';
import { OcrModels } from './OcrModels';
import { InlineLevelScaleSetting } from './InlineLevelScaleSetting';
import { VoiceSettings } from './VoiceSettings';
import { Backup } from './Backup';
import { Devices } from './Devices';
import { useLearningLanguage } from '../home';
import { ManagedAccounts } from './ManagedAccounts';
import { StorageHistory } from './StorageHistory';
import { AnkiConnection, ExchangeExport, ExchangeImport, packageOptions } from '../exchange';
import { OneWritingNotice, languageOption } from '../linguistic';
import { useDeveloperMode } from '../../bootstrap/presentationPreferences';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';

type FeedbackTarget = 'runtime' | 'plugin' | 'theme';
const failedAction: Record<FeedbackTarget, string> = {
  runtime: 'Settings couldn’t be reloaded.',
  plugin: 'The example plugin didn’t run.',
  theme: 'This theme wasn’t saved.',
};
type Feedback = { target: FeedbackTarget; message: string; error: boolean; detail?: string | null };

type SectionId = 'general' | 'reader' | 'ai' | 'plugins' | 'components' | 'data' | 'storage' | 'devices' | 'managed' | 'developer';
const sections: readonly { value: SectionId; label: string; icon: IconName; terms: string; developer?: true }[] = [
  { value: 'general', label: 'General', icon: 'settings', terms: 'general app language learning appearance theme colors developer mode' },
  { value: 'reader', label: 'Reader', icon: 'book', terms: 'reader reading aids level marks scale display' },
  { value: 'ai', label: 'AI', icon: 'conversation', terms: 'ai voice speech service model listening default voice session key test' },
  { value: 'plugins', label: 'Languages', icon: 'package', terms: 'languages plugins language packages install update catalog' },
  { value: 'components', label: 'Components', icon: 'settings', terms: 'components text recognition ocr models install remove' },
  { value: 'data', label: 'Data', icon: 'sync', terms: 'import and export backup profile archive anki deck apkg colpkg ankiconnect sync material' },
  { value: 'storage', label: 'Storage', icon: 'clock', terms: 'storage and history space size disk compact progress answers summaries budget' },
  { value: 'devices', label: 'Devices', icon: 'sync', terms: 'devices pair unpair pin sync nearby' },
  { value: 'managed', label: 'Institutions', icon: 'book', terms: 'managed accounts institutions school assignments policy sharing' },
  { value: 'developer', label: 'Developer', icon: 'settings', terms: 'developer runtime reload sdk example custom theme json', developer: true },
];
// Older links name the previous sections; they keep opening the section that now owns that content.
const sectionLinks: Record<string, SectionId> = {
  general: 'general', appearance: 'general', reader: 'reader', ai: 'ai', voice: 'ai',
  plugins: 'plugins', languages: 'plugins', components: 'components', developer: 'developer', runtime: 'developer',
  managed: 'managed', data: 'data', import: 'data', export: 'data', anki: 'data',
  devices: 'devices', storage: 'storage', history: 'storage',
};
const unavailableHere = 'These settings need the mLearn app.';
/** The languages the interface is written in. */
const appLanguages = [{ value: 'en', label: 'English' }];
const codePolicyLabel: Record<string, string> = {
  'desktop-downloaded': 'Downloaded from the language catalog',
  'mobile-bundled': 'Included in the app',
};

export function SettingsScreen() {
  const host = useRuntime();
  const viewPreferences = useViewPreferences();
  const router = useRouter();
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
  // Counts the files taken in, so that the notes from Anki that are here are read again.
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
    }).catch((cause: unknown) => { if (active) setLoadError(failure(cause, 'Settings couldn’t be loaded. Changes aren’t saved until they load.')); });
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
  function report(target: FeedbackTarget, message: string) {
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
  const { languages, learning, missing, unsaved, choose } = useLearningLanguage(host.available ? host.client : null, snapshot?.installedPlugins);
  const learningReady = learning !== undefined && !snapshot?.packageIssues?.some(issue => issue.packageId === learning.id);
  const installed = snapshot?.installedPlugins.find((plugin) => plugin.id === 'example.hello');
  const canSave = host.available && snapshot !== null && !busy;
  const displayedTheme = snapshot?.theme ?? previewTheme;
  const selectedPreset = builtInThemes.find(preset =>
    preset.id === displayedTheme.id && preset.name === displayedTheme.name
    && preset.schemaVersion === displayedTheme.schemaVersion && preset.radius === displayedTheme.radius
    && preset.textScale === displayedTheme.textScale && preset.spacingScale === displayedTheme.spacingScale
    && Object.keys(displayedTheme.extensions).length === 0
    && (['background', 'surface', 'text', 'muted', 'accent', 'onAccent', 'border'] as const)
      .every(key => preset.colors[key] === displayedTheme.colors[key]));
  const themeOptions = builtInThemes.map(preset => ({ value: preset.id, label: preset.name }));
  // A custom document may keep a preset ID. Its view-only value must still
  // let choosing that preset replace the custom document through native save.
  if (!selectedPreset) themeOptions.push({ value: 'custom', label: `${displayedTheme.name} (custom)` });
  const query = search.trim().toLowerCase();
  const visible = sections.filter(item => (!item.developer || developerMode) && item.terms.includes(query));
  const current = sections.find(item => item.value === section)!;
  // Below the AppShell sidebar width the sections become one row: search beside a section switcher.
  const compact = width < 700;
  const switchable = visible.some(item => item.value === section) ? visible : [current, ...visible];
  const searchField = <TextField label="Search settings" variant="search" value={search} maxLength={128}
    onChangeText={setSearch} placeholder="Search settings…" autoCorrect={false} />;
  const noMatch = !visible.length ? <Row><Text muted variant="caption" selectable={false}>No matching settings.</Text>
    <Button label="Clear search" variant="secondary" size="compact" onPress={() => setSearch('')} /></Row> : null;
  const unavailable = !host.available ? <Text muted>{unavailableHere}</Text> : null;

  const leave = () => router.canGoBack() ? router.back() : router.replace('/');
  return <AppShell capsule={touch ? <ControlCapsule label="Settings">
    <Button label="Home" icon="arrowLeft" iconOnly variant="capsule" size="compact" onPress={leave} />
  </ControlCapsule> : undefined} header={<>
    <View style={styles.header}>
      <View style={styles.heading}>
        <View style={styles.title}><Icon name={current.icon} size={20} color={theme.colors.text} />
          <Text variant="heading" accessibilityRole="header" selectable={false}>
            {section === 'general' ? 'Settings' : current.label}</Text></View>
        {section === 'general' ? <View style={styles.subtitle}><Text variant="caption" muted selectable={false}>Configure mLearn to your preferences</Text></View> : null}
      </View>
      {touch ? null : <View style={styles.home}><Button label="Home" icon="arrowLeft" iconOnly={compact} size="compact" variant="secondary"
        onPress={leave} /></View>}
    </View>
  </>} navigation={compact ? <View style={[styles.chrome, styles.compactNavigation]}>
    <View style={styles.compactRow}>
      <View style={styles.compactItem}>{searchField}</View>
      <View style={styles.compactItem}><Select label="Settings section" value={section}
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
        <Button label="Retry" accessibilityLabel="Retry loading settings" variant="secondary"
          onPress={() => setLoadAttempt(value => value + 1)} />
      </FailureNotice> : null}
      {section === 'general' ? <Section title="Language">
        <SettingRow label="App Language" description={<Text variant="detail" muted>Select the language for the user interface</Text>}>
          <Select label="App Language" value="en" options={appLanguages} onValueChange={() => { /* The only value is already chosen. */ }} />
        </SettingRow>
        <SettingRow label="Learning Language" description={<Text variant="detail" muted>
          {host.available ? 'Select the language you are learning' : unavailableHere}</Text>}>
          <View style={styles.learningPlace(compact)}><View style={styles.learning}>
            {snapshot && !languages.length ? <Button label="Get a language" variant="select" icon="chevronRight" iconPosition="trailing"
              onPress={() => router.setParams({ section: 'plugins' })} />
              : <Select label="Learning Language" value={learning?.id ?? ''} disabled={!learning && !missing}
                placeholder={missing ? 'Choose a language' : host.available && !loadError ? 'Loading…' : 'Unavailable'}
                options={languages.map(plugin => languageOption(plugin, 'Unnamed language'))}
                onValueChange={choose} />}
            {/* It has its place before the languages are known, so the settings below stay under a finger. */}
            <View style={styles.installed}>
              {learningReady ? <Text variant="detail" tone="success" selectable={false} numberOfLines={1}>Language data installed</Text>
                : missing ? <Text variant="detail" muted numberOfLines={1} accessibilityRole="alert">No longer installed</Text> : null}
            </View>
            {unsaved ? <FailureNotice size="row" message={unsaved.message} detail={unsaved.detail} /> : null}
          </View></View>
        </SettingRow>
      </Section> : null}
      {section === 'general' ? <Section title="Appearance">
        <SettingRow label="Theme" description={<Text variant="detail" muted>
          {!host.available ? 'Preview only. Changes are not saved.' : loadError && !snapshot ? 'Not saved until settings load.' : 'Select the visual theme for the application'}</Text>}>
          <Select label="Select theme" value={selectedPreset?.id ?? 'custom'}
            options={themeOptions}
            disabled={busy} onValueChange={id => {
              const preset = builtInThemes.find(value => value.id === id);
              if (!preset) return;
              if (canSave) void perform('theme', () => saveTheme(preset));
              else { setPreviewTheme(preset); applyTheme(preset); }
            }} />
        </SettingRow>
        {busy && feedback === null ? <Text variant="detail" muted accessibilityLiveRegion="polite">Saving…</Text> : null}
        {!editing && feedbackAt('theme')}
        <SettingRow label="Developer Mode" description={<Text variant="detail" muted>Enable developer tools and debugging features</Text>}>
          <Switch label="Developer Mode" value={developerMode} onValueChange={setDeveloperMode} />
        </SettingRow>
      </Section> : null}
      {section === 'reader' ? <Section title="Reading aids">
        {!host.available ? unavailable : (snapshot
          ? <InlineLevelScaleSetting client={host.client} snapshot={snapshot} onSaved={refresh} />
          : <Text variant="detail" muted>Loading…</Text>)}
      </Section> : null}
      {section === 'managed' ? host.available ? <ManagedAccounts client={host.client} /> : unavailable : null}
      {section === 'ai' ? <Section title="Voice">
        {!host.available ? unavailable : <VoiceSettings client={host.client} speech={host.speech} />}
      </Section> : null}
      {section === 'plugins' ? <Section title="Language packages">
        {!host.available ? unavailable : <>
          {snapshot?.packageIssues?.map(issue => <SettingRow key={issue.packageId} label="Package unavailable" description={
              <FailureNotice message="This language package can’t be used." detail={developerMode
                ? `${issue.packageId}: ${issue.message}` : issue.message} />} />)}
          {snapshot?.codePolicy !== 'desktop-downloaded' ? snapshot?.installedPlugins.filter(plugin => plugin.capabilities.includes('read')).map(plugin =>
            <WritingScope.Provider key={plugin.id} value={plugin.writing ?? null}><SettingRow label={plugin.displayName ?? 'Language package'} description={
                <Text variant="detail" muted>Version {releaseVersion(plugin.version)}</Text>
            }>
              <Text variant="detail" tone="success">Installed</Text>
            </SettingRow></WritingScope.Provider>) : null}
          {snapshot?.codePolicy === 'desktop-downloaded'
            ? <LanguagePackageInstall client={host.client} snapshot={snapshot} install={packageInstall} onRemoved={refresh} />
            : snapshot ? <Text muted>{snapshot.codePolicy === 'mobile-bundled'
              ? 'Languages are included with this app.' : 'Language downloads aren’t available here.'}</Text>
            : <Text testID="language-packages-pending" variant="detail" muted>
              {loadError ? 'Language packages appear once settings load.' : 'Loading…'}</Text>}
        </>}
      </Section> : null}
      {section === 'components' ? <Section title="OCR models">
        {!host.available ? unavailable : host.ocrModels ? <OcrModels client={host.client} models={host.ocrModels} />
          : <Text muted>Text recognition is built into this device.</Text>}
      </Section> : null}
      {section === 'storage' ? host.available ? <StorageHistory client={host.client} /> : unavailable : null}
      {section === 'devices' ? host.available ? <Devices client={host.client} /> : unavailable : null}
      {section === 'data' ? <OneWritingNotice>
        {!host.available ? <Section title="Backup">{unavailable}</Section> : host.exchange
          ? <Backup client={host.client} host={host.exchange} reload={host.reload} /> : null}
        <Section title="Import">
          {!host.available ? unavailable : host.exchange
            ? <ExchangeImport client={host.client} host={host.exchange} packages={snapshot ? packageOptions(snapshot.installedPlugins) : null}
              onImported={() => setTaken(value => value + 1)} />
            : <Text muted>Importing files isn’t available on this device.</Text>}
        </Section>
        <Section title="Export">
          {!host.available ? unavailable : host.exchange
            ? <ExchangeExport client={host.client} host={host.exchange} />
            : <Text muted>Exporting files isn’t available on this device.</Text>}
        </Section>
        <Section title="Anki">
          {!host.available ? unavailable : <AnkiConnection client={host.client} taken={taken} packages={snapshot ? packageOptions(snapshot.installedPlugins) : null} />}
        </Section>
      </OneWritingNotice> : null}
      {section === 'developer' ? <>
      <Section title="Runtime">
      {!host.available ? <><Text>{host.label}</Text><Text muted>{host.reason}</Text></> : <>
        <SettingRow label="Language packages" description={<Text variant="detail" muted>
          {snapshot ? codePolicyLabel[snapshot.codePolicy] ?? 'Provided by this device' : 'Loading…'}</Text>}>
          <Button label="Reload settings" variant="secondary" disabled={busy} onPress={() => void perform('runtime', refresh)} />
        </SettingRow>
        {feedbackAt('runtime')}
      </>}
      </Section>
      <Section title="SDK example">
      <View style={styles.runtimeExample}>
      <TextField label="Your name" value={name} onChangeText={setName} maxLength={128} autoCapitalize="none" editable={!busy} />
      <Row>
        {snapshot?.codePolicy === 'desktop-downloaded' && <Button label="Install SDK example" variant="secondary" disabled={!snapshot.catalogConfigured || busy} onPress={() => void perform('plugin', async () => {
          if (!host.available) return;
          await host.client.installPackage(host.client.prepareInstall('example.hello')); await refresh();
        })} />}
        <Button label="Run hello" disabled={!installed || busy || !name.trim()} onPress={() => void perform('plugin', async () => {
          if (!host.available) return;
          const result = await host.client.invokePlugin('example.hello', 'example::hello', { name });
          report('plugin', typeof result === 'object' && result !== null && 'message' in result && typeof result.message === 'string' ? result.message : JSON.stringify(result));
        })} />
        {feedbackAt('plugin')}
      </Row>
      {!host.available ? <Text variant="caption" muted>Needs the native runtime.</Text>
        : !installed && snapshot?.codePolicy === 'desktop-downloaded' && snapshot.catalogConfigured ? <Text variant="caption" muted>Install the example before running it.</Text>
        : !installed && snapshot && snapshot.codePolicy !== 'desktop-downloaded' ? <Text variant="caption" muted>The example isn’t bundled with this app.</Text> : null}
      {snapshot?.codePolicy === 'desktop-downloaded' && !snapshot.catalogConfigured && <Text variant="caption" muted>No trusted catalog is set up, so the example can’t be installed.</Text>}
      </View>
      </Section>
      <Section title="Custom theme">
        <SettingRow label="Theme document" description={<Text variant="detail" muted>Edit the active theme as JSON.</Text>}>
          <Dialog open={editing} onOpenChange={setEditing} title="Custom theme"
            trigger={<Button label="Edit theme JSON" variant="secondary" />}>
            <TextField testID="theme-json-input" label="Theme JSON" value={themeJson} onChangeText={setThemeJson} multiline maxLength={24000} autoCapitalize="none" autoCorrect={false} />
            <Button label="Save custom theme" disabled={!canSave} onPress={() => void perform('theme', () => saveTheme(parseThemePreview(themeJson)))} />
            {!canSave && <Text variant="caption" muted>Native runtime required to save.</Text>}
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
  header: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', gap: theme.spacing.medium },
  heading: { flex: 1, minWidth: 0, gap: theme.spacing.tiny },
  home: { flexShrink: 0 },
  title: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.compact },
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
  subtitle: { paddingLeft: 20 + theme.spacing.compact },
  runtimeExample: { gap: theme.spacing.medium },
}));
