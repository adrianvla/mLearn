import { useCallback, useState } from 'react';
import { useRouter, useFocusEffect } from 'expo-router';
import { Image, View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import { AppShell, Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { Button } from '@mlearn/ui/button';
import { CapsuleDivider, ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { ActivityTile } from '@mlearn/ui/activity-tile';
import { logoSource } from '@mlearn/ui/brand';
import { SourceRow } from '@mlearn/ui/source-row';
import { Select } from '@mlearn/ui/select';
import type { DocumentRecord, SourceRecord, Snapshot } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text, type Said } from '@mlearn/texts';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useViewPreferences } from '../../bootstrap/ViewPreferences';
import { nativeTabBar } from '../../bootstrap/tabBar';
import { useSourceImport } from '../source-entry';
import { NextStep } from '../learner';
import { conversationPreviewText } from '../messenger';
import { useLearningLanguage } from './learningLanguage';
import { LanguageScope, WritingNotice, languageName, languageOption } from '../linguistic';

const sourcesLost = text('source.recentLost');
const conversationLost = text('conversation.latestLost');

async function readSources(client: RuntimeClient, signal?: AbortSignal) {
  const snapshot = await client.snapshot(signal);
  const sources = await client.recentSources(signal);
  return { snapshot, sources, documents: await client.recentDocuments(signal) };
}

export function HomeScreen() {
  const read = useTexts();
  const host = useRuntime();
  const router = useRouter();
  const { width } = useWindowDimensions();
  const columns = width >= 1100 ? 3 : width >= 700 ? 2 : 1;
  // Touch: Home is the hub. Every activity fits one screen and the collections sit in the capsule.
  const touch = useFormFactor() !== 'desktop';
  const paired = touch && columns === 1;
  const [sources, setSources] = useState<SourceRecord[]>([]);
  const [documents, setDocuments] = useState<DocumentRecord[]>([]);
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const viewPreferences = useViewPreferences();
  const { languages, learning, missing, unsaved, choose } = useLearningLanguage(host.available ? host.client : null, snapshot?.installedPlugins);
  const selected = learning?.id ?? '';
  const [error, setError] = useState<Failure | null>(null);
  const [conversation, setConversation] = useState<Awaited<ReturnType<RuntimeClient['latestConversation']>>>(null);
  const [conversationPending, setConversationPending] = useState(false);
  const [conversationError, setConversationError] = useState<Failure | null>(null);
  // The activities are drawn once, when every local answer about them is there or has failed: what can be pressed never
  // moves away from a finger.
  const [settled, setSettled] = useState(false);
  const sourceImport = useSourceImport(selected);
  const busy = sourceImport.busy;

  function showSources(read: Awaited<ReturnType<typeof readSources>>) {
    setSnapshot(read.snapshot);
    viewPreferences.publish(read.snapshot.viewPreferences ?? null);
    setSources(read.sources);
    setDocuments(read.documents);
    setError(null);
  }
  function retrySources() {
    if (host.available) void readSources(host.client).then(showSources, (cause: unknown) => setError(failure(cause, sourcesLost)));
  }
  function retryConversation() {
    if (!host.available) return;
    setConversationPending(true);
    setConversationError(null);
    void host.client.latestConversation().then(setConversation, (cause: unknown) => setConversationError(failure(cause, conversationLost)))
      .finally(() => setConversationPending(false));
  }
  useFocusEffect(useCallback(() => {
    if (!host.available) return;
    const left = new AbortController();
    const { signal } = left;
    void Promise.allSettled([readSources(host.client, signal), host.client.latestConversation(signal)]).then(([recent, latest]) => {
      if (signal.aborted) return;
      if (recent.status === 'fulfilled') showSources(recent.value);
      else setError(failure(recent.reason, sourcesLost));
      if (latest.status === 'fulfilled') { setConversation(latest.value); setConversationError(null); }
      else setConversationError(failure(latest.reason, conversationLost));
      setSettled(true);
    });
    return () => left.abort();
  }, [host]));

  function resume(source: SourceRecord) {
    if (process.env.EXPO_PUBLIC_MLEARN_METRICS === '1')
      console.info(`annotation-ui phase=resume_action timestamp_ms=${Date.now()}`);
    router.push({ pathname: '/watch', params: { id: source.id } });
  }
  const openRead = () => router.push({ pathname: '/reader', params: { packageId: selected } });
  const openWatch = () => router.push({ pathname: '/watch', params: { packageId: selected } });
  // "Open document" and "Open video" open the picker in one press; the tile itself leads to every way in.
  const pickDocument = () => void sourceImport.openDocument();
  const pickVideo = () => void sourceImport.openVideo();
  const openReview = () => router.push({ pathname: '/review', params: selected ? { packageId: selected } : {} });
  const openSync = () => router.push({ pathname: '/review', params: { packageId: selected, activity: 'calibration' } });
  const openPlan = () => router.navigate({ pathname: '/plan', params: selected ? { packageId: selected } : {} });
  const openKnowledge = () => router.navigate({ pathname: '/knowledge', params: selected ? { packageId: selected } : {} });
  const openSettings = () => router.push('/settings');
  const opener = (label: Said, onPress: () => void, disabled = false, testID?: string) => <Button testID={testID} label={label}
    icon="chevronRight" iconOnly variant="quiet" size="compact" disabled={disabled} onPress={onPress} />;
  function documentRow(source: DocumentRecord) {
    return <LanguageScope key={source.id} packageId={source.packageId}><SourceRow title={source.title} icon="book" disabled={busy}
      detail={text('source.documentFacts', { format: source.format.toUpperCase(),
        language: languages.find(language => language.id === source.packageId)?.displayName ?? text('language.packageUnavailable') })}
      onPress={() => router.push({ pathname: '/reader', params: { id: source.id } })} /></LanguageScope>;
  }
  function videoRow(source: SourceRecord) {
    const seconds = Math.floor(source.positionMs / 1000);
    const language = languages.find(plugin => plugin.id === source.packageId);
    return <LanguageScope key={source.id} packageId={source.packageId}><SourceRow title={source.title} icon="video" disabled={busy}
      detail={text('source.videoFacts', { at: `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`,
        language: language?.displayName ?? text('language.packageUnavailable') })}
      {...(source.subtitlePath ? { meta: text('source.subtitles') } : {})}
      progress={source.durationMs > 0 ? source.positionMs / source.durationMs * 100 : undefined}
      onPress={() => resume(source)} /></LanguageScope>;
  }

  const offered = languages[0] && languageName(languages[0], languages[0].id);
  const needsPackages = !!snapshot && !busy && !languages.length;
  // An activity that needs a language says so in place rather than only greying out.
  const languageReason = snapshot && !selected ? <Text variant="caption" muted>{languages.length ? text('language.needed') : text('language.packageNeeded')}</Text> : null;
  const sourceTools = <>
    {!needsPackages ? <View key="language" style={touch ? styles.touchLanguages : styles.languages}><Select label={text('language.ofSource')} testID="source-language-select" value={selected}
      options={languages.map(plugin => ({ ...languageOption(plugin), testID: `language-${plugin.id}` }))}
      onValueChange={choose} disabled={busy} placeholder={text('language.ofSource')} /></View> : null}
    <Button key="packages" label={text('language.getPackages')} icon="package" iconOnly={!needsPackages} size={needsPackages && columns > 1 ? 'default' : 'compact'} variant={needsPackages ? 'primary' : 'quiet'}
      onPress={() => router.push({ pathname: '/settings', params: { section: 'languages' } })} />
  </>;
  const titled = [...[...documents, ...sources].map(({ packageId, title }) => ({ packageId, text: title })),
    ...conversation ? [{ packageId: conversation.chat.packageId, text: [conversation.chat.title, conversation.chat.purpose,
      conversation.preview ? conversationPreviewText(conversation.preview) : ''].join(' ') }] : []];
  return <LanguageScope packageId={selected}><AppShell capsule={touch ? <ControlCapsule label={text('place.all')}>
    {/* The platform tab bar already carries Plan, Knowledge and Material. */}
    {nativeTabBar ? null : <>
      <Button label={text('place.plan')} variant="capsule" size="compact" onPress={openPlan} />
      <Button label={text('place.knowledge')} variant="capsule" size="compact" onPress={openKnowledge} />
      <Button label={text('place.material')} variant="capsule" size="compact" onPress={() => router.navigate('/materials')} />
      <CapsuleDivider />
    </>}
    <Button label={text('place.settings')} icon="settings" iconOnly variant="capsule" size="compact" onPress={openSettings} />
  </ControlCapsule> : undefined} header={<View style={styles.header}>
    <View style={[styles.topRow, touch && styles.touchTopRow]}>
      <View style={styles.brand}>
        <Image source={logoSource} style={styles.logo} accessibilityLabel={read(text('app.logo'))} />
        <Text variant="shellTitle" accessibilityRole="header" accessibilityLabel={text('place.home')}>{text('app.name')}</Text>
      </View>
      {touch ? <View style={styles.touchTools}>{sourceTools}</View> : <Row>{sourceTools}</Row>}
    </View>
    {touch ? null : <Row>
      {/* Narrow windows keep the four destinations on one row. */}
      <Button label={text('place.settings')} icon="settings" iconOnly={width < 700} variant="quiet" size="compact" onPress={openSettings} />
      <Button label={text('place.plan')} variant="quiet" size="compact" onPress={openPlan} />
      <Button label={text('place.knowledge')} variant="quiet" size="compact" onPress={openKnowledge} />
      <Button label={text('place.material')} variant="quiet" size="compact" onPress={() => router.navigate('/materials')} />
    </Row>}
  </View>}>
    {!host.available ? <Text accessibilityRole="alert">{host.reason}</Text> : null}
    {missing ? <View style={styles.feedback}><FailureNotice testID="learning-language-missing"
      message={text('language.learnedGone')}>
      {offered ? <Button label={text('language.learn', { language: offered.label })} quotes={offered.quotes} variant="secondary"
        onPress={() => choose(languages[0].id)} /> : null}
    </FailureNotice></View> : null}
    {unsaved ? <FailureNotice message={unsaved.message} detail={unsaved.detail} /> : null}
    {snapshot?.packageIssues?.length ? <Text accessibilityRole="alert">
      {text('language.packagesUnavailable')}
    </Text> : null}
    {sourceImport.opening ? <Row>
      <Text accessibilityLiveRegion="polite">{text('source.openingDropped')}</Text>
      <Button label={text('source.cancelOpening')} variant="secondary" onPress={sourceImport.cancel} />
    </Row> : null}
    {sourceImport.error ? <FailureNotice message={sourceImport.error.message} detail={sourceImport.error.detail} /> : null}
    {error ? <View style={styles.feedback}><FailureNotice message={error.message} detail={error.detail}>
      <Button label={text('source.retryRecent')} variant="secondary" disabled={busy}
        onPress={retrySources} />
    </FailureNotice></View> : null}
    {settled || !host.available ? <View style={styles.content(touch)}>
      {host.available && selected ? <NextStep key={selected} client={host.client} packageId={selected} outcomeId={null} origin="home" /> : null}
      <View style={styles.activities(touch)}>
        <View style={styles.activity(columns)}>
          <ActivityTile title={text('activity.read')} icon="book" onPress={openRead} disabled={busy || !selected} dense={touch}
            action={touch ? opener(text('source.openDocument'), pickDocument, busy || !selected, 'home-open-read') : undefined}>
            {documents[0] ? documentRow(documents[0]) : null}
            {languageReason}
            {touch ? null : <Button testID="home-open-read" label={text('source.openDocument')} icon="book"
              variant="secondary" size="compact" disabled={busy || !selected}
              busy={sourceImport.opening === 'document'} onPress={pickDocument} />}
          </ActivityTile>
        </View>
        <View style={styles.activity(columns)}>
          <ActivityTile title={text('activity.watch')} icon="video" onPress={openWatch} disabled={busy || !selected} dense={touch}
            action={touch ? opener(text('source.openVideo'), pickVideo, busy || !selected, 'home-open-watch') : undefined}>
            {sources[0] ? videoRow(sources[0]) : null}
            {languageReason}
            {touch ? null : <Button testID="home-open-watch" label={text('source.openVideo')} icon="video"
              variant="secondary" size="compact" disabled={busy || !selected}
              busy={sourceImport.opening === 'video'} onPress={pickVideo} />}
          </ActivityTile>
        </View>
        <View style={styles.activity(columns)}>
          <ActivityTile title={text('activity.messenger')} icon="conversation" onPress={() => router.push('/messenger')} dense={touch}
            action={touch ? opener(text('place.conversation'), () => router.push('/messenger'), false, 'home-open-conversation') : undefined}>
            {conversation ? <LanguageScope packageId={conversation.chat.packageId}><Button testID="home-continue-conversation" label={conversation.chat.title}
              accessibilityLabel={text('source.continue', { title: conversation.chat.title })} variant="navigation" size="row"
              description={conversation.chat.purpose || undefined}
              detail={conversation.preview ? conversationPreviewText(conversation.preview) : undefined}
              onPress={() => router.push({ pathname: '/messenger', params: { id: conversation.chat.id } })} /></LanguageScope>
              : host.available && !conversationPending && !conversationError ? <Text muted>{text('conversation.none')}</Text> : null}
            {host.available && conversationPending ? <Text muted accessibilityLiveRegion="polite">{text('conversation.loading')}</Text> : null}
            {conversationError ? <FailureNotice message={conversationError.message} detail={conversationError.detail}>
              <Button label={text('conversation.retryLatest')} variant="quiet" disabled={conversationPending}
                onPress={retryConversation} />
            </FailureNotice> : null}
            {touch ? null : <Button testID="home-open-conversation" label={text('place.conversation')} icon="conversation"
              variant="secondary" size="compact" onPress={() => router.push('/messenger')} />}
          </ActivityTile>
        </View>
        <View style={styles.activity(columns, paired)}>
          <ActivityTile title={text('place.review')} icon="clock" testID="home-open-review" onPress={openReview} dense={touch}
            action={touch && !paired ? opener(text('review.open'), openReview) : undefined}>
            {touch ? null : <Button label={text('review.open')} icon="clock" variant="secondary" size="compact" onPress={openReview} />}
          </ActivityTile>
        </View>
        <View style={styles.activity(columns, paired)}>
          <ActivityTile title={text('activity.wordSync')} icon="sync" testID="home-open-sync" onPress={openSync} disabled={!selected} dense={touch}
            action={touch && !paired ? opener(text('wordSync.open'), openSync, !selected) : undefined}>
            {languageReason}
            {touch ? null : <Button label={text('wordSync.open')} icon="sync" variant="secondary" size="compact"
              disabled={!selected} onPress={openSync} />}
          </ActivityTile>
        </View>
      </View>
      {documents.length > 1 || sources.length > 1 ? <View style={styles.recent}>
        <Text variant="section" accessibilityRole="header">{text('source.recent')}</Text>
        {documents.length > 1 ? <View style={styles.group}>
          <Text variant="groupTitle">{text('source.documents')}</Text>{documents.slice(1).map(documentRow)}
        </View> : null}
        {sources.length > 1 ? <View style={styles.group}>
          <Text variant="groupTitle">{text('source.videos')}</Text>{sources.slice(1).map(videoRow)}
        </View> : null}
      </View> : null}
      {/* It waits for the fonts of this device, so it stands where it moves nothing. */}
      <WritingNotice of={titled} />
    </View> : null}
  </AppShell></LanguageScope>;
}

const styles = StyleSheet.create(theme => ({
  header: { gap: theme.spacing.small },
  topRow: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center',
    justifyContent: 'space-between', gap: theme.spacing.medium },
  brand: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  logo: { width: 24, height: 24 },
  languages: { width: 220, maxWidth: '100%', minWidth: 0, flexShrink: 1 },
  // Touch: brand, language and packages share one row; the language gives way first.
  touchTopRow: { flexWrap: 'nowrap' },
  touchTools: { flex: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', justifyContent: 'flex-end', gap: theme.spacing.small },
  touchLanguages: { flexShrink: 1, flexGrow: 1, minWidth: 0, maxWidth: 220 },
  content: (touch: boolean) => ({ width: '100%', maxWidth: 1200, alignSelf: 'center', gap: touch ? theme.spacing.large : theme.spacing.section }),
  activities: (touch: boolean) => ({ flexDirection: 'row', flexWrap: 'wrap', alignItems: 'stretch',
    gap: touch ? theme.spacing.compact : theme.spacing.section }),
  // On a phone two activities without a source to continue share a row.
  activity: (columns: number, paired = false) => ({ flexGrow: 1, flexBasis: paired ? '40%' : columns === 1 ? '100%' : 300,
    maxWidth: columns === 3 ? '32%' : columns === 2 ? '48%' : '100%', minWidth: 0 }),
  group: { flex: 1, minWidth: 0, gap: theme.spacing.compact },
  recent: { gap: theme.spacing.medium },
  feedback: { alignItems: 'flex-start', gap: theme.spacing.small },
}));
