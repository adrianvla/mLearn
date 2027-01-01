import { useCallback, useEffect, useState } from 'react';
import { ScrollView, View } from 'react-native';
import { useFocusEffect, useRouter } from 'expo-router';
import { useIsFocused } from 'expo-router/react-navigation';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import type { Snapshot } from '@mlearn/contracts';
import { text } from '@mlearn/texts';
import { Button } from '@mlearn/ui/button';
import { ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { Panel, Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { useRuntime, useWindowControlsWidth } from '../../bootstrap/RuntimeProvider';
import { useSourceImport } from './useSourceImport';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { languageOption } from '../linguistic';
import { JoinWatchTogether, useWatchTogether } from '../watch-together';
import { surface } from '@mlearn/ui/surface';

/** Empty Reader/Watch entry; imports retain the same shared native source owner. */
export function SourceEntryScreen({ kind, preferredPackage }: {
  readonly kind: 'document' | 'video';
  readonly preferredPackage?: string;
}) {
  const host = useRuntime();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const windowControls = useWindowControlsWidth();
  const touch = useFormFactor() !== 'desktop';
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [selected, setSelected] = useState(preferredPackage ?? '');
  const [pending, setPending] = useState(true);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  const sourceImport = useSourceImport(selected);
  const together = useWatchTogether(kind === 'video' && host.available ? host.client : null, useIsFocused());
  useEffect(() => { setSelected(preferredPackage ?? ''); }, [preferredPackage]);
  useFocusEffect(useCallback(() => {
    if (!host.available) return;
    let active = true;
    setPending(true);
    setError(null);
    host.client.snapshot().then(value => {
      if (!active) return;
      const available = value.installedPlugins.filter(plugin => plugin.capabilities.includes('read'));
      setSnapshot(value);
      setSelected(current => available.find(plugin => plugin.id === current)?.id
        ?? (preferredPackage ? '' : available[0]?.id ?? ''));
    }).catch((cause: unknown) => {
      if (active) setError(failure(cause, text('source.languagesLost')));
    }).finally(() => { if (active) setPending(false); });
    return () => { active = false; };
  }, [host, preferredPackage, reload]));
  const languages = snapshot?.installedPlugins.filter(plugin => plugin.capabilities.includes('read')) ?? [];
  const chooseLanguage = !preferredPackage || !languages.some(plugin => plugin.id === preferredPackage);
  const disabled = !host.available || !snapshot || pending || !selected || sourceImport.busy;
  const cancelLabel = sourceImport.opening === 'images' || sourceImport.opening === 'folder'
    ? text('source.cancelImages') : sourceImport.opening === 'document' ? text('source.cancelDocument') : text('source.cancelOpening');
  const external = kind === 'document' && host.available ? host.externalCapture : undefined;
  return <View style={styles.root(insets.bottom)}>
    {touch ? <View style={{ height: insets.top }} /> : <View style={styles.header(insets.top, windowControls)}>
      <Button label={text('place.home')} icon="arrowLeft" size="compact" variant="secondary" onPress={() => router.dismissTo('/')} />
    </View>}
    <ScrollView style={styles.scroll} contentContainerStyle={styles.content}
      keyboardShouldPersistTaps="handled">
      <View style={styles.tile}><Panel inset="spacious" look="solid">
        <Text variant="entryTitle" accessibilityRole="header" align="center">
          {kind === 'document' ? text('source.openADocument') : text('source.openAVideo')}
        </Text>
        <Text muted align="center">{kind === 'document'
          ? sourceImport.droppable ? text('source.dropToRead') : text('source.importToRead')
          : sourceImport.droppable ? text('source.dropToWatch') : text('source.openToWatch')}</Text>
        {!host.available ? <Text accessibilityRole="alert">{host.reason}</Text> : null}
        {pending && host.available ? <Text accessibilityLiveRegion="polite" muted>{text('source.loadingLanguages')}</Text> : null}
        {chooseLanguage && languages.length ? <Select label={text('language.ofSource')} value={selected}
          options={languages.map(plugin => languageOption(plugin))}
          onValueChange={setSelected} disabled={pending || sourceImport.busy} /> : null}
        {!pending && snapshot && preferredPackage && !selected && languages.length
          ? <Text accessibilityRole="alert">{text('source.languageGone')}</Text> : null}
        <View style={styles.actions}><Row>
          {kind === 'document' ? <>
            <Button testID="reader-open-document" label={text('source.openDocument')} variant="secondary" disabled={disabled}
              busy={sourceImport.opening === 'document'} onPress={() => void sourceImport.openDocument()} />
            <Button testID="reader-open-images" label={text('source.openImages')} variant="secondary" disabled={disabled}
              busy={sourceImport.opening === 'images'} onPress={() => void sourceImport.openImages(false)} />
            {host.available && host.documents.supportsFolders ? <Button label={text('source.openFolder')} variant="secondary"
              disabled={disabled} busy={sourceImport.opening === 'folder'}
              onPress={() => void sourceImport.openImages(true)} /> : null}
          </> : <Button label={text('source.openLocalVideo')} icon="video" variant="secondary" disabled={disabled}
            busy={sourceImport.opening === 'video'} onPress={() => void sourceImport.openVideo()} />}
        </Row></View>
        {external ? <View style={styles.actions}><Row>
          <Button label={text('source.lookUpCopied')} variant="secondary" disabled={disabled}
            busy={sourceImport.opening === 'clipboard'} onPress={() => void sourceImport.openExternal('clipboard')} />
          {external.screen ? <Button label={text('source.captureScreen')} variant="secondary" disabled={disabled}
            busy={sourceImport.opening === 'screen'} onPress={() => void sourceImport.openExternal('screen')} /> : null}
        </Row></View> : null}
        {sourceImport.opening && sourceImport.opening !== 'clipboard' && sourceImport.opening !== 'screen'
          ? <Button label={cancelLabel} variant="secondary" onPress={sourceImport.cancel} /> : null}
        {sourceImport.error ? <FailureNotice message={sourceImport.error.message} detail={sourceImport.error.detail} /> : null}
        {error ? <FailureNotice message={error.message} detail={error.detail}>
          <Button label={text('source.retryLanguages')} variant="secondary" onPress={() => setReload(value => value + 1)} /></FailureNotice> : null}
        {host.available && !pending && snapshot && !languages.length ? <>
          <Text muted>{text('source.needsPackage')}</Text>
          <Button label={text('language.getPackages')} variant="secondary"
            onPress={() => router.push({ pathname: '/settings', params: { section: 'languages' } })} />
        </> : null}
        {kind === 'video' && host.available ? <JoinWatchTogether together={together}
          onGoTo={id => router.push({ pathname: '/watch', params: { id } })} /> : null}
      </Panel></View>
    </ScrollView>
    {touch ? <ControlCapsule label={text('place.all')}>
      <Button label={text('place.home')} icon="home" iconOnly variant="capsule" size="compact" onPress={() => router.dismissTo('/')} />
    </ControlCapsule> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: (bottom: number) => ({ flex: 1, minHeight: 0, paddingBottom: bottom, ...surface(theme, 'stage') }),
  header: (top: number, controls: number) => ({
    flexDirection: 'row', alignItems: 'center',
    paddingTop: top + theme.spacing.small, paddingBottom: theme.spacing.small,
    // Beside the traffic lights exactly as the Reader and Watch toolbars sit, and flush without them.
    paddingLeft: Math.max(controls, theme.spacing.compact),
    paddingRight: theme.spacing.compact, ...surface(theme, 'bar', { edges: ['bottom'] }),
  }),
  scroll: { flex: 1, minHeight: 0 },
  content: { flexGrow: 1, justifyContent: 'center', alignItems: 'center', padding: theme.spacing.large },
  tile: { width: '100%', maxWidth: 600 },
  actions: { alignItems: 'center' },
}));
