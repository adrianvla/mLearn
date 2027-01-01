import { useEffect, useRef, useState } from 'react';
import { Image, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { AuthoredMediaId, Material, MaterialAttachment, MaterialMediaKind, MediaCaptureRequest, SourceAnchor } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { Text } from '@mlearn/ui/text';
import { Button } from '@mlearn/ui/button';
import { Badge } from '@mlearn/ui/badge';
import { Row } from '@mlearn/ui/layout';
import { AttachmentPlayer } from './AttachmentPlayer';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { MAX_ATTACHMENTS, formatBytes, rangeOf, stageFile, type MaterialMediaHost, type StagedMedia } from './media';
import { divider, surface } from '@mlearn/ui/surface';
import { text, type Phrase } from '@mlearn/texts';

interface Capture { readonly id: string; readonly label: Phrase; readonly request: MediaCaptureRequest }
/** One word for a kind does not fit into every sentence of every language, so each sentence is whole. */
const kinds: Record<MaterialMediaKind, { readonly name: Phrase; readonly add: Phrase; readonly cue: Phrase; readonly pending: Phrase }> = {
  image: { name: text('media.image'), add: text('media.importImage'), cue: text('media.cueImage'), pending: text('media.pendingImage') },
  audio: { name: text('media.audio'), add: text('media.importAudio'), cue: text('media.cueAudio'), pending: text('media.pendingAudio') },
  video: { name: text('media.video'), add: text('media.importVideo'), cue: text('media.cueVideo'), pending: text('media.pendingVideo') },
};
type PreviewState =
  | { readonly state: 'pending' }
  | { readonly state: 'ready'; readonly uri: string }
  | { readonly state: 'error'; readonly failure: Failure };

type ExportState =
  | { readonly state: 'pending' }
  | { readonly state: 'done' }
  | { readonly state: 'unavailable' }
  | { readonly state: 'failed'; readonly failure: Failure };

const IMPORT_KINDS = ['image', 'audio', 'video'] as const;

export function MaterialMedia({ host, source, base, awaited, attachments, staged, disabled, canBindAudio, boundStaged, onBindStaged, onBindAttachment, onStage, onDiscardStaged, onRemoveAttachment, onBusyChange }: {
  readonly host: MaterialMediaHost;
  readonly source: SourceAnchor | null;
  readonly base: Material | undefined;
  /** Files of saved attachments that another device still has to send. */
  readonly awaited: readonly AuthoredMediaId[];
  readonly attachments: readonly MaterialAttachment[];
  readonly staged: readonly StagedMedia[];
  readonly disabled: boolean;
  readonly canBindAudio: boolean;
  readonly boundStaged: readonly string[];
  readonly onBindStaged: (key: string, bound: boolean) => void;
  readonly onBindAttachment: (mediaId: AuthoredMediaId, bound: boolean) => void;
  readonly onBusyChange: (pending: boolean) => void;
  readonly onStage: (item: StagedMedia) => void;
  readonly onDiscardStaged: (key: string) => void;
  readonly onRemoveAttachment: (mediaId: AuthoredMediaId) => void;
}) {
  const [pickPending, setPickPending] = useState<MaterialMediaKind | null>(null);
  const [capturePending, setCapturePending] = useState<Capture | null>(null);
  const [notice, setNotice] = useState<Phrase | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [captureRetry, setCaptureRetry] = useState<Capture | null>(null);
  const [expanded, setExpanded] = useState<AuthoredMediaId | null>(null);
  const [previews, setPreviews] = useState<Readonly<Record<string, PreviewState>>>({});
  const [exportStates, setExportStates] = useState<Readonly<Record<string, ExportState>>>({});
  const abort = useRef<AbortController | null>(null);
  const actionLock = useRef(false);
  const owner = useRef<object | null>(null);
  useEffect(() => {
    if (!staged.length) setNotice(null);
  }, [staged.length]);
  useEffect(() => {
    const scope = {};
    owner.current = scope;
    return () => {
      if (owner.current === scope) owner.current = null;
      abort.current?.abort();
      onBusyChange(false);
    };
  }, [onBusyChange]);
  const mediaById = new Map((base?.media ?? []).map(item => [item.id, item]));
  const full = attachments.length + staged.length >= MAX_ATTACHMENTS;
  const busy = disabled || pickPending !== null || capturePending !== null;
  const captures: Capture[] = [];
  if (source?.locator.kind === 'video') {
    captures.push({
      id: 'frame', label: text('media.captureFrame'),
      request: { sourceId: source.sourceId, contentRevision: source.contentRevision, selection: { kind: 'frame', positionMs: source.locator.positionMs } },
    });
    if (source.locator.subtitleRevision !== null && source.locator.cueIndex !== null) {
      const cue = { subtitleRevision: source.locator.subtitleRevision, cueIndex: source.locator.cueIndex };
      for (const mediaKind of IMPORT_KINDS) {
        captures.push({
          id: mediaKind, label: kinds[mediaKind].cue,
          request: { sourceId: source.sourceId, contentRevision: source.contentRevision, selection: { kind: 'cue', ...cue, mediaKind } },
        });
      }
    }
  }
  async function pick(kind: MaterialMediaKind, replaceMediaId: AuthoredMediaId | null = null) {
    if (actionLock.current || disabled) return;
    actionLock.current = true;
    onBusyChange(true);
    setPickPending(kind); setError(null); setCaptureRetry(null); setNotice(null);
    try {
      const picked = await host.pick(kind);
      if (!picked) return;
      if (!owner.current) { await picked.release(); return; }
      onStage(stageFile(picked.path, picked.name, picked.kind, null, picked.release));
      if (replaceMediaId !== null) onRemoveAttachment(replaceMediaId);
      setNotice(replaceMediaId !== null ? text('media.replaced') : text('media.added', { file: picked.name }));
    } catch (cause) {
      if (owner.current) setError(failure(cause, text('media.notAdded')));
    } finally {
      actionLock.current = false;
      if (owner.current) { setPickPending(null); onBusyChange(false); }
    }
  }
  async function capture(asked: Capture) {
    if (actionLock.current || disabled) return;
    actionLock.current = true;
    onBusyChange(true);
    const controller = new AbortController();
    abort.current = controller;
    setCapturePending(asked); setError(null); setCaptureRetry(null); setNotice(null);
    try {
      const result = await host.capture(asked.request, controller.signal);
      if (!owner.current) { await result.release(); return; }
      onStage(stageFile(result.file.path, result.file.name, result.file.kind, result.file.segment, result.release));
      setNotice(text('media.added', { file: result.file.name }));
    } catch (cause) {
      if (owner.current) {
        if (cause instanceof RuntimeError && cause.code === 'cancelled') setNotice(text('media.captureCancelled'));
        else {
          setError(failure(cause, text('media.notCaptured')));
          setCaptureRetry(asked);
        }
      }
    } finally {
      actionLock.current = false;
      abort.current = null;
      if (owner.current) { setCapturePending(null); onBusyChange(false); }
    }
  }
  async function togglePreview(mediaId: AuthoredMediaId) {
    const preview = previews[mediaId];
    if (expanded === mediaId && preview?.state !== 'error') { setExpanded(null); return; }
    setExpanded(mediaId);
    if (preview && preview.state !== 'error') return;
    setPreviews(previous => ({ ...previous, [mediaId]: { state: 'pending' } }));
    try {
      const uri = await host.uri(mediaId);
      if (owner.current) setPreviews(previous => ({ ...previous, [mediaId]: { state: 'ready', uri } }));
    } catch (cause) {
      if (owner.current) setPreviews(previous => ({ ...previous, [mediaId]: { state: 'error', failure: failure(cause, text('media.notPreviewed')) } }));
    }
  }
  async function exportMedia(mediaId: AuthoredMediaId) {
    if (exportStates[mediaId]?.state === 'pending') return;
    setExportStates(previous => ({ ...previous, [mediaId]: { state: 'pending' } }));
    try {
      const exported = await host.export(mediaId);
      if (owner.current) setExportStates(previous => ({ ...previous, [mediaId]: { state: exported ? 'done' : 'unavailable' } }));
    } catch (cause) {
      if (owner.current) setExportStates(previous => ({ ...previous, [mediaId]: { state: 'failed', failure: failure(cause, text('media.notExported')) } }));
    }
  }
  function removeSaved(mediaId: AuthoredMediaId) {
    if (expanded === mediaId) setExpanded(null);
    onRemoveAttachment(mediaId);
  }
  return <View style={styles.section}>
    <Text accessibilityRole="header">{text('media.title')}</Text>
    <Row>
      {IMPORT_KINDS.map(kind => <Button key={kind} label={kinds[kind].add} size="compact" variant="secondary"
        busy={pickPending === kind} disabled={busy || full} onPress={() => void pick(kind)} />)}
    </Row>
    {captures.length ? <Row>
      {captures.map(item => <Button key={item.id} label={item.label} size="compact" variant="secondary"
        busy={capturePending?.id === item.id} disabled={busy || full} onPress={() => void capture(item)} />)}
    </Row> : null}
    {capturePending ? <Row>
      <Text accessibilityLiveRegion="polite">{text('media.working', { action: capturePending.label })}</Text>
      <Button label={text('media.cancelCapture')} size="compact" variant="quiet" onPress={() => abort.current?.abort()} />
    </Row> : null}
    {full ? <Text variant="caption" muted>{text('media.limit', { count: MAX_ATTACHMENTS })}</Text> : null}
    {staged.some(item => item.kind === 'audio') || attachments.some(item => mediaById.get(item.mediaId)?.kind === 'audio')
      ? <Text variant="caption" muted>{text('media.listeningHelp')}</Text> : null}
    {staged.map(item => <View key={item.key} style={styles.attachment}>
      <Row>
        <Badge label={kinds[item.kind].pending} />
        <Text selectable>{item.name}</Text>
      </Row>
      {item.segment ? <Text variant="caption" muted>{rangeOf(item.segment)}</Text> : null}
      <Row>
        {item.kind === 'audio' ? <Button label={text('media.useForListening', { file: item.name })} size="compact" variant="secondary"
          disabled={disabled || !canBindAudio} accessibilityState={{ selected: boundStaged.includes(item.key) }}
          onPress={() => onBindStaged(item.key, !boundStaged.includes(item.key))} /> : null}
        <Button label={text('media.remove', { file: item.name })} size="compact" variant="quiet" disabled={disabled}
          onPress={() => onDiscardStaged(item.key)} />
      </Row>
    </View>)}
    {attachments.map(attachment => {
      const metadata = mediaById.get(attachment.mediaId);
      const missing = awaited.includes(attachment.mediaId);
      const name = metadata?.name ?? attachment.mediaId;
      const preview = previews[attachment.mediaId];
      const exportState = exportStates[attachment.mediaId];
      return <View key={attachment.mediaId} style={styles.attachment}>
        <Row>
          {metadata?.kind === 'audio' ? <Button label={text('media.useForListening', { file: name })} size="compact" variant="secondary"
            disabled={disabled || !canBindAudio} accessibilityState={{ selected: attachment.audioBinding != null }}
            onPress={() => onBindAttachment(attachment.mediaId, attachment.audioBinding == null)} /> : null}
          {metadata ? <Badge label={kinds[metadata.kind].name} /> : <Badge label={text('media.attachment')} />}
          <Text selectable>{name}</Text>
          {metadata ? <Text variant="caption" muted>{formatBytes(metadata.byteLength)}</Text> : null}
        </Row>
        {attachment.segment ? <Text variant="caption" muted>{rangeOf(attachment.segment)}</Text> : null}
        {missing ? <Text variant="caption" muted>{text('media.notHereYet')}</Text> : null}
        <Row>
          {metadata && !missing ? <Button label={text('media.preview', { file: name })} size="compact" variant="secondary"
            accessibilityState={{ expanded: expanded === attachment.mediaId }}
            onPress={() => void togglePreview(attachment.mediaId)} /> : null}
          {metadata ? <Button label={text('media.replace', { file: name })} size="compact" variant="secondary" disabled={busy}
            onPress={() => void pick(metadata.kind, attachment.mediaId)} /> : null}
          {metadata && !missing ? <Button label={text('media.export', { file: name })} size="compact" variant="secondary" disabled={busy || exportState?.state === 'pending'}
            onPress={() => void exportMedia(attachment.mediaId)} /> : null}
          <Button label={text('media.remove', { file: name })} size="compact" variant="quiet" disabled={disabled}
            onPress={() => removeSaved(attachment.mediaId)} />
        </Row>
        {expanded === attachment.mediaId && preview?.state === 'pending' ? <Text accessibilityLiveRegion="polite">{text('media.loadingPreview')}</Text> : null}
        {expanded === attachment.mediaId && preview?.state === 'error' ? <FailureNotice message={preview.failure.message} detail={preview.failure.detail}>
          <Button label={text('action.retry')} accessibilityLabel={text('media.retryPreview', { file: name })} size="compact" variant="secondary"
            onPress={() => void togglePreview(attachment.mediaId)} />
        </FailureNotice> : null}
        {expanded === attachment.mediaId && preview?.state === 'ready' && metadata ? (
          metadata.kind === 'image'
            ? <Image source={{ uri: preview.uri }} style={styles.image} resizeMode="contain" accessibilityLabel={name} />
            : <AttachmentPlayer uri={preview.uri} label={name} height={metadata.kind === 'audio' ? 64 : 200} />
        ) : null}
        {exportState?.state === 'pending' ? <Text accessibilityLiveRegion="polite" variant="caption">{text('media.exporting', { file: name })}</Text> : null}
        {exportState?.state === 'done' ? <Text accessibilityLiveRegion="polite" variant="caption">{text('media.exported', { file: name })}</Text> : null}
        {exportState?.state === 'unavailable' ? <Text variant="caption" muted>{text('media.exportUnavailable', { file: name })}</Text> : null}
        {exportState?.state === 'failed' ? <FailureNotice message={exportState.failure.message} detail={exportState.failure.detail}>
          <Button label={text('action.retry')} accessibilityLabel={text('media.retryExport', { file: name })} size="compact" variant="secondary" disabled={busy}
            onPress={() => void exportMedia(attachment.mediaId)} />
        </FailureNotice> : null}
      </View>;
    })}
    {notice ? <Text accessibilityLiveRegion="polite">{notice}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      {captureRetry ? <Button label={text('media.retry', { action: captureRetry.label })} size="compact" disabled={busy}
        onPress={() => void capture(captureRetry)} /> : null}
    </FailureNotice> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  section: { gap: theme.spacing.compact, minWidth: 0 },
  attachment: { gap: theme.spacing.small, paddingVertical: theme.spacing.small, ...divider(theme, 'top') },
  image: { width: '100%', height: 200, ...surface(theme, 'inset', { outline: false }) },
}));
