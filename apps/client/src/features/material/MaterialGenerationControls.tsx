import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { GenerationStatus,
  MaterialGenerationBasis, MaterialGenerationPage, MaterialGenerationReport,
} from '@mlearn/contracts';
import { useRouter } from 'expo-router';
import { follow, RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase } from '@mlearn/texts';
import { failure, type Failure } from '../failure';

const statuses: Record<GenerationStatus, Phrase> = {
  pending: text('generation.pending'), streaming: text('generation.streaming'), complete: text('generation.complete'), failed: text('generation.failed'),
  cancelled: text('generation.cancelled'), interrupted: text('generation.interrupted'), invalidated: text('generation.invalidated'),
};

const active = (report: MaterialGenerationReport) =>
  report.generation.status === 'pending' || report.generation.status === 'streaming';

/** A bounded view of the shared conversation worker, not another generation owner. */
export function MaterialGenerationControls({ client, open, basis, onProposal, onCollected }: {
  readonly client: RuntimeClient;
  readonly open: boolean;
  readonly basis: MaterialGenerationBasis | null;
  readonly onProposal: (id: string) => void;
  readonly onCollected: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [instruction, setInstruction] = useState('');
  const [maximum, setMaximum] = useState(4);
  const [page, setPage] = useState<MaterialGenerationPage | null>(null);
  const [after, setAfter] = useState<string | null>(null);
  const [reload, setReload] = useState(0);
  const [loading, setLoading] = useState(false);
  const [report, setReport] = useState<MaterialGenerationReport | null>(null);
  const [pending, setPending] = useState(false);
  const [controlling, setControlling] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [listError, setListError] = useState<Failure | null>(null);
  const [needsProvider, setNeedsProvider] = useState(false);
  const router = useRouter();
  const [retry, setRetry] = useState<(() => Promise<MaterialGenerationReport>) | null>(null);
  const mounted = useRef(true);
  const actionOwner = useRef<object | null>(null);
  const controllingRef = useRef(false);
  const uncertain = useRef<(() => Promise<MaterialGenerationReport>) | null>(null);
  const stopped = useRef<string | null>(null);
  const reportRef = useRef<MaterialGenerationReport | null>(null);
  reportRef.current = report;
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  useEffect(() => {
    if (!open || !expanded) return;
    let current = true;
    setLoading(true); setListError(null);
    void client.materialGenerations(after).then(value => {
      if (current) setPage(value);
    }).catch((cause: unknown) => {
      if (current) setListError(failure(cause, text('generation.listLost')));
    }).finally(() => { if (current) setLoading(false); });
    return () => { current = false; };
  }, [client, open, expanded, after, reload]);
  const runningId = report && active(report) ? report.generation.id : null;
  useEffect(() => {
    if (!open || !expanded || !runningId) return;
    const id = runningId;
    const left = new AbortController();
    void follow(client, 'answers', () => client.materialGeneration(id), {
      signal: left.signal,
      told: value => {
        if (!(stopped.current === value.generation.id && active(value))) setReport(value);
        if (active(value)) return;
        setReload(value => value + 1);
        return 'done';
      },
      failed: cause => setError(failure(cause, text('generation.progressLost'))),
      recovered: () => setError(null),
    });
    return () => left.abort();
  }, [client, open, expanded, runningId]);
  async function execute(action: () => Promise<MaterialGenerationReport>) {
    if (actionOwner.current) return;
    const actionScope = {}; actionOwner.current = actionScope;
    setPending(true); setError(null); setNeedsProvider(false);
    try {
      const value = await action();
      // A concurrent Cancel may already have a newer terminal readback.
      if (mounted.current && actionOwner.current === actionScope
        && !(stopped.current === value.generation.id && active(value))) {
        setReport(value); setRetry(null); setReload(value => value + 1);
      }
    } catch (cause) {
      if (mounted.current && actionOwner.current === actionScope) {
        if (cause instanceof RuntimeError && cause.code === 'provider_unavailable') {
          // Nothing was admitted: there is no job to cancel or recover, and Generate works again once a provider exists.
          uncertain.current = null;
          setNeedsProvider(true); setRetry(null);
          setError(failure(cause, text('provider.missing')));
        } else {
          setError(failure(cause, text('generation.notFinished')));
          setRetry(() => action);
        }
      }
    } finally {
      if (actionOwner.current === actionScope) {
        actionOwner.current = null;
        if (mounted.current) setPending(false);
      }
    }
  }
  function start() {
    if (!basis || actionOwner.current || uncertain.current) return;
    try {
      const command = client.prepareMaterialGeneration(basis, instruction, maximum);
      const admit = () => client.generateMaterial(command);
      uncertain.current = admit;
      setReport(null);
      void execute(async () => {
        const value = await admit();
        if (uncertain.current === admit) uncertain.current = null;
        return value;
      });
    } catch (cause) { setError(failure(cause, text('generation.notStarted'))); }
  }
  async function cancel() {
    if (controllingRef.current) return;
    const admit = uncertain.current;
    const current = reportRef.current;
    if (!admit && !current) return;
    controllingRef.current = true; setControlling(true); setError(null);
    try {
      // Resolve the same native admission if its first wire receipt is held/lost.
      const value = admit ? await admit() : current;
      if (!value) return;
      if (uncertain.current === admit) uncertain.current = null;
      stopped.current = value.generation.id;
      if (active(value)) await client.stopConversationGeneration(client.prepareConversationStop(value.generation.id));
      const latest = await client.materialGeneration(value.generation.id);
      if (mounted.current) {
        // A successful control receipt supersedes the held original admission,
        // including its eventual failure. It must not lock out later user work.
        actionOwner.current = null;
        setPending(false); setReport(latest); setRetry(null); setReload(value => value + 1);
      }
    } catch (cause) {
      if (mounted.current) setError(failure(cause, text('generation.notCancelled')));
    } finally { controllingRef.current = false; if (mounted.current) setControlling(false); }
  }
  function retryGeneration(previous: MaterialGenerationReport) {
    if (actionOwner.current || uncertain.current) return;
    let prepared: ReturnType<RuntimeClient['prepareConversationRetry']> | null = null;
    let preparing: Promise<ReturnType<RuntimeClient['prepareConversationRetry']>> | null = null;
    const admit = async () => {
      if (!prepared) {
        // Admission and Cancel share preparation, but never share a potentially
        // held transport receipt. A failed pre-admission read remains retryable.
        preparing ??= client.conversation(previous.generation.conversationId)
          .then(conversation => client.prepareConversationRetry(previous.generation, conversation));
        try { prepared = await preparing; }
        finally { preparing = null; }
      }
      const generation = await client.retryConversationGeneration(prepared, previous.generation);
      return client.materialGeneration(generation.id);
    };
    uncertain.current = admit;
    void execute(async () => {
      const value = await admit();
      if (uncertain.current === admit) uncertain.current = null;
      return value;
    });
  }
  const status = report?.generation.status;
  const canCollect = status === 'complete' || status === 'failed' || status === 'interrupted';
  return <View style={styles.stack}>
    <Button label={expanded ? text('generation.hide') : text('generation.show')} variant="quiet"
      accessibilityState={{ expanded }} onPress={() => setExpanded(value => !value)} />
    {expanded ? <>
      {basis ? <>
        <Text variant="caption" muted>{basis.kind === 'material'
          ? text('proposal.fromMaterial', { revision: basis.material.revision })
          : text('generation.fromSource')}</Text>
        <TextField label={text('generation.instruction')} value={instruction} maxLength={2048}
          editable={!pending && !uncertain.current} onChangeText={setInstruction} />
        <Select label={text('generation.maximum')} value={String(maximum)}
          options={Array.from({ length: 8 }, (_, index) => ({ value: String(index + 1), label: String(index + 1) }))}
          onValueChange={value => setMaximum(Number(value))} />
        <Button label={text('generation.start')} variant="secondary" disabled={pending || controlling || !!uncertain.current}
          onPress={start} />
      </> : null}
      {pending ? <Text accessibilityLiveRegion="polite">{text('generation.checking')}</Text> : null}
      {report ? <View style={styles.stack} testID="material-generation-report">
        <Text variant="section">{report.label}</Text>
        <Text accessibilityLiveRegion="polite">{report.collected
          ? text('proposal.collected', { status: statuses[report.generation.status], kept: report.proposalIds.length, count: report.maximum })
          : statuses[report.generation.status]}</Text>
        {report.generation.error ? <FailureNotice message={text('generation.hasFailed')} detail={report.generation.error} /> : null}
        {report.errors.length ? <FailureNotice message={text('generation.someFailed')} detail={report.errors.join('\n')} /> : null}
        <Row>
          <Button label={text('generation.refresh')} variant="secondary" disabled={pending || controlling}
            onPress={() => void execute(() => client.materialGeneration(report.generation.id))} />
          {!report.collected && canCollect ? <Button label={text('generation.collect')} variant="secondary" disabled={pending || controlling}
            onPress={() => void execute(async () => {
              const value = await client.collectMaterialGeneration(report.generation.id);
              if (mounted.current) onCollected();
              return value;
            })} /> : null}
          {!active(report) && status !== 'complete' && status !== 'invalidated' ? <Button label={text('generation.retry')}
            variant="secondary" disabled={pending || controlling || !!retry} onPress={() => retryGeneration(report)} /> : null}
        </Row>
        {report.proposalIds.map((id, index) => <Button key={id} label={text('proposal.reviewNumber', { number: index + 1 })} variant="secondary"
          disabled={pending || controlling} onPress={() => { setExpanded(false); onProposal(id); }} />)}
      </View> : null}
      {uncertain.current || report && active(report) ? <Button label={text('generation.cancel')} variant="secondary"
        busy={controlling} onPress={() => void cancel()} /> : null}
      {error ? <FailureNotice message={error.message} detail={error.detail}>
        {needsProvider ? <Button label={text('provider.setUp')} variant="secondary"
          onPress={() => router.push({ pathname: '/settings', params: { section: 'ai' } })} /> : null}
        {retry ? <Button label={text('generation.recover')} variant="secondary" disabled={pending || controlling}
        onPress={() => void execute(retry)} /> : null}
      </FailureNotice> : retry ? <Button label={text('generation.recover')} variant="secondary" disabled={pending || controlling}
        onPress={() => void execute(retry)} /> : null}
      <Text variant="caption" muted>{text('generation.continues')}</Text>
      <Row><Button label={text('generation.refreshList')} variant="quiet" disabled={loading || pending || controlling}
        onPress={() => setReload(value => value + 1)} /></Row>
      {loading ? <Text accessibilityLiveRegion="polite">{text('generation.loading')}</Text> : null}
      {listError ? <FailureNotice message={listError.message} detail={listError.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('generation.retryList')} variant="secondary" disabled={loading}
          onPress={() => setReload(value => value + 1)} />
      </FailureNotice> : null}
      {!loading && page?.items.length === 0 ? <Text>{text('generation.none')}</Text> : null}
      {page?.items.map(item => <Button key={item.generation.id} label={item.label}
        detail={statuses[item.generation.status]} variant="secondary" disabled={pending || controlling}
        onPress={() => void execute(() => client.materialGeneration(item.generation.id))} />)}
      <Row>
        <Button label={text('generation.firstPage')} variant="secondary" disabled={loading || after === null} onPress={() => setAfter(null)} />
        <Button label={text('generation.nextPage')} variant="secondary" disabled={loading || !page?.next} onPress={() => setAfter(page?.next ?? null)} />
      </Row>
    </> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  stack: { gap: theme.spacing.compact, minWidth: 0 },
}));
