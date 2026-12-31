import { useCallback, useState } from 'react';
import { useRouter, useFocusEffect } from 'expo-router';
import { Image, View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { AppShell, Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { Button } from '@mlearn/ui/button';
import { CapsuleDivider, ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { ActivityCard } from '@mlearn/ui/activity-card';
import { logoSource } from '@mlearn/ui/brand';
import { SourceRow } from '@mlearn/ui/source-row';
import { Select } from '@mlearn/ui/select';
import type { DocumentRecord, SourceRecord, Snapshot } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useViewPreferences } from '../../bootstrap/ViewPreferences';
import { nativeTabBar } from '../../bootstrap/tabBar';
import { useSourceImport } from '../source-entry';
import { NextStep } from '../learner';
import { conversationPreviewText } from '../messenger';
import { useLearningLanguage } from './learningLanguage';
import { LanguageScope, WritingNotice, languageName, languageOption } from '../linguistic';

const sourcesLost = 'Your recent sources couldn’t be loaded.';
const conversationLost = 'Your latest conversation couldn’t be loaded.';

async function readSources(client: RuntimeClient, signal?: AbortSignal) {
  const snapshot = await client.snapshot(signal);
  const sources = await client.recentSources(signal);
  return { snapshot, sources, documents: await client.recentDocuments(signal) };
}
async function readConversation(client: RuntimeClient, signal?: AbortSignal) {
  const page = await client.conversations('', null, signal);
  const chat = page.items[0];
  return chat ? { chat, preview: page.previews.find(item => item.conversationId === chat.id) } : null;
}

export function HomeScreen() {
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
  const [conversation, setConversation] = useState<Awaited<ReturnType<typeof readConversation>>>(null);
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
    void readConversation(host.client).then(setConversation, (cause: unknown) => setConversationError(failure(cause, conversationLost)))
      .finally(() => setConversationPending(false));
  }
  useFocusEffect(useCallback(() => {
    if (!host.available) return;
    const left = new AbortController();
    const { signal } = left;
    void Promise.allSettled([readSources(host.client, signal), readConversation(host.client, signal)]).then(([recent, latest]) => {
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
  // "Open document" and "Open video" open the picker in one press; the card itself leads to every way in.
  const pickDocument = () => void sourceImport.openDocument();
  const pickVideo = () => void sourceImport.openVideo();
  const openReview = () => router.push({ pathname: '/review', params: selected ? { packageId: selected } : {} });
  const openSync = () => router.push({ pathname: '/review', params: { packageId: selected, activity: 'calibration' } });
  const openPlan = () => router.navigate({ pathname: '/plan', params: selected ? { packageId: selected } : {} });
  const openKnowledge = () => router.navigate({ pathname: '/knowledge', params: selected ? { packageId: selected } : {} });
  const openSettings = () => router.push('/settings');
  const opener = (label: string, onPress: () => void, disabled = false, testID?: string) => <Button testID={testID} label={label}
    icon="chevronRight" iconOnly variant="quiet" size="compact" disabled={disabled} onPress={onPress} />;
  function documentRow(source: DocumentRecord) {
    return <LanguageScope key={source.id} packageId={source.packageId}><SourceRow title={source.title} icon="book" disabled={busy}
      detail={`${source.format.toUpperCase()} · ${languages.find(language => language.id === source.packageId)?.displayName ?? 'Language package unavailable'}`}
      onPress={() => router.push({ pathname: '/reader', params: { id: source.id } })} /></LanguageScope>;
  }
  function videoRow(source: SourceRecord) {
    const seconds = Math.floor(source.positionMs / 1000);
    const language = languages.find(plugin => plugin.id === source.packageId);
    return <LanguageScope key={source.id} packageId={source.packageId}><SourceRow title={source.title} icon="video" disabled={busy}
      detail={`${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')} · ${language?.displayName ?? 'Language package unavailable'}`}
      {...(source.subtitlePath ? { meta: 'Subtitles' } : {})}
      progress={source.durationMs > 0 ? source.positionMs / source.durationMs * 100 : undefined}
      onPress={() => resume(source)} /></LanguageScope>;
  }

  const offered = languages[0] && languageName(languages[0], languages[0].id);
  const needsPackages = !!snapshot && !busy && !languages.length;
  // An activity that needs a language says so in place rather than only greying out.
  const languageReason = snapshot && !selected ? <Text variant="caption" muted>{languages.length ? 'Needs a language.' : 'Needs a language package.'}</Text> : null;
  const sourceTools = <>
    {!needsPackages ? <View key="language" style={touch ? styles.touchLanguages : styles.languages}><Select label="Source language" testID="source-language-select" value={selected}
      options={languages.map(plugin => ({ ...languageOption(plugin), testID: `language-${plugin.id}` }))}
      onValueChange={choose} disabled={busy} placeholder="Source language" /></View> : null}
    <Button key="packages" label="Get language packages" icon="package" iconOnly={!needsPackages} size={needsPackages && columns > 1 ? 'default' : 'compact'} variant={needsPackages ? 'primary' : 'quiet'}
      onPress={() => router.push({ pathname: '/settings', params: { section: 'languages' } })} />
  </>;
  const titled = [...[...documents, ...sources].map(({ packageId, title }) => ({ packageId, text: title })),
    ...conversation ? [{ packageId: conversation.chat.packageId, text: [conversation.chat.title, conversation.chat.purpose,
      conversation.preview ? conversationPreviewText(conversation.preview) : ''].join(' ') }] : []];
  return <LanguageScope packageId={selected}><AppShell capsule={touch ? <ControlCapsule label="Destinations">
    {/* The platform tab bar already carries Plan, Knowledge and Material. */}
    {nativeTabBar ? null : <>
      <Button label="Plan" variant="capsule" size="compact" onPress={openPlan} />
      <Button label="Knowledge" variant="capsule" size="compact" onPress={openKnowledge} />
      <Button label="Material" variant="capsule" size="compact" onPress={() => router.navigate('/materials')} />
      <CapsuleDivider />
    </>}
    <Button label="Settings" icon="settings" iconOnly variant="capsule" size="compact" onPress={openSettings} />
  </ControlCapsule> : undefined} header={<View style={styles.header}>
    <View style={[styles.topRow, touch && styles.touchTopRow]}>
      <View style={styles.brand}>
        <Image source={logoSource} style={styles.logo} accessibilityLabel="mLearn Logo" />
        <Text variant="shellTitle" accessibilityRole="header" accessibilityLabel="Home">mLearn</Text>
      </View>
      {touch ? <View style={styles.touchTools}>{sourceTools}</View> : <Row>{sourceTools}</Row>}
    </View>
    {touch ? null : <Row>
      {/* Narrow windows keep the four destinations on one row. */}
      <Button label="Settings" icon="settings" iconOnly={width < 700} variant="quiet" size="compact" onPress={openSettings} />
      <Button label="Plan" variant="quiet" size="compact" onPress={openPlan} />
      <Button label="Knowledge" variant="quiet" size="compact" onPress={openKnowledge} />
      <Button label="Material" variant="quiet" size="compact" onPress={() => router.navigate('/materials')} />
    </Row>}
  </View>}>
    {!host.available ? <Text accessibilityRole="alert">{host.reason}</Text> : null}
    {missing ? <View style={styles.feedback}><FailureNotice testID="learning-language-missing"
      message="The language you are learning is no longer installed.">
      {offered ? <Button label={`Learn ${offered.label}`} quotes={offered.quotes} variant="secondary"
        onPress={() => choose(languages[0].id)} /> : null}
    </FailureNotice></View> : null}
    {unsaved ? <FailureNotice message={unsaved.message} detail={unsaved.detail} /> : null}
    {snapshot?.packageIssues?.length ? <Text accessibilityRole="alert">
      Some language packages are unavailable. Open Settings to repair them.
    </Text> : null}
    {sourceImport.opening ? <Row>
      <Text accessibilityLiveRegion="polite">Opening dropped source…</Text>
      <Button label="Cancel opening" variant="secondary" onPress={sourceImport.cancel} />
    </Row> : null}
    {sourceImport.error ? <FailureNotice message={sourceImport.error.message} detail={sourceImport.error.detail} /> : null}
    {error ? <View style={styles.feedback}><FailureNotice message={error.message} detail={error.detail}>
      <Button label="Retry sources" variant="secondary" disabled={busy}
        onPress={retrySources} />
    </FailureNotice></View> : null}
    {settled || !host.available ? <View style={styles.content(touch)}>
      {host.available && selected ? <NextStep key={selected} client={host.client} packageId={selected} outcomeId={null} origin="home" /> : null}
      <View style={styles.activities(touch)}>
        <View style={styles.activity(columns)}>
          <ActivityCard title="Read" icon="book" onPress={openRead} disabled={busy || !selected} dense={touch}
            action={touch ? opener('Open document', pickDocument, busy || !selected, 'home-open-read') : undefined}>
            {documents[0] ? documentRow(documents[0]) : null}
            {languageReason}
            {touch ? null : <Button testID="home-open-read" label="Open document" icon="book"
              variant="secondary" size="compact" disabled={busy || !selected}
              busy={sourceImport.opening === 'document'} onPress={pickDocument} />}
          </ActivityCard>
        </View>
        <View style={styles.activity(columns)}>
          <ActivityCard title="Watch" icon="video" onPress={openWatch} disabled={busy || !selected} dense={touch}
            action={touch ? opener('Open video', pickVideo, busy || !selected, 'home-open-watch') : undefined}>
            {sources[0] ? videoRow(sources[0]) : null}
            {languageReason}
            {touch ? null : <Button testID="home-open-watch" label="Open video" icon="video"
              variant="secondary" size="compact" disabled={busy || !selected}
              busy={sourceImport.opening === 'video'} onPress={pickVideo} />}
          </ActivityCard>
        </View>
        <View style={styles.activity(columns)}>
          <ActivityCard title="Messenger" icon="conversation" onPress={() => router.push('/messenger')} dense={touch}
            action={touch ? opener('Conversation', () => router.push('/messenger'), false, 'home-open-conversation') : undefined}>
            {conversation ? <LanguageScope packageId={conversation.chat.packageId}><Button testID="home-continue-conversation" label={conversation.chat.title}
              accessibilityLabel={`Continue ${conversation.chat.title}`} variant="navigation" size="row"
              description={conversation.chat.purpose || undefined}
              detail={conversation.preview ? conversationPreviewText(conversation.preview) : undefined}
              onPress={() => router.push({ pathname: '/messenger', params: { id: conversation.chat.id } })} /></LanguageScope>
              : host.available && !conversationPending && !conversationError ? <Text muted>No conversations.</Text> : null}
            {host.available && conversationPending ? <Text muted accessibilityLiveRegion="polite">Loading conversations…</Text> : null}
            {conversationError ? <FailureNotice message={conversationError.message} detail={conversationError.detail}>
              <Button label="Retry conversation preview" variant="quiet" disabled={conversationPending}
                onPress={retryConversation} />
            </FailureNotice> : null}
            {touch ? null : <Button testID="home-open-conversation" label="Conversation" icon="conversation"
              variant="secondary" size="compact" onPress={() => router.push('/messenger')} />}
          </ActivityCard>
        </View>
        <View style={styles.activity(columns, paired)}>
          <ActivityCard title="Review" icon="clock" testID="home-open-review" onPress={openReview} dense={touch}
            action={touch && !paired ? opener('Open Review', openReview) : undefined}>
            {touch ? null : <Button label="Open Review" icon="clock" variant="secondary" size="compact" onPress={openReview} />}
          </ActivityCard>
        </View>
        <View style={styles.activity(columns, paired)}>
          <ActivityCard title="Word Sync" icon="sync" testID="home-open-sync" onPress={openSync} disabled={!selected} dense={touch}
            action={touch && !paired ? opener('Open Word Sync', openSync, !selected) : undefined}>
            {languageReason}
            {touch ? null : <Button label="Open Word Sync" icon="sync" variant="secondary" size="compact"
              disabled={!selected} onPress={openSync} />}
          </ActivityCard>
        </View>
      </View>
      {documents.length > 1 || sources.length > 1 ? <View style={styles.recent}>
        <Text variant="section" accessibilityRole="header">Recent sources</Text>
        {documents.length > 1 ? <View style={styles.group}>
          <Text variant="groupTitle">Documents</Text>{documents.slice(1).map(documentRow)}
        </View> : null}
        {sources.length > 1 ? <View style={styles.group}>
          <Text variant="groupTitle">Videos</Text>{sources.slice(1).map(videoRow)}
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
