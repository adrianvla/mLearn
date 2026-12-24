import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { useEffect, useRef, useState, type ComponentProps, type RefObject } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { useRouter } from 'expo-router';
import type { ConversationGeneration, ConversationRetry, SourceAnchor } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Icon } from '@mlearn/ui/icon';
import { surface } from '@mlearn/ui/surface';
import { Menu } from '@mlearn/ui/menu';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { MaterialProposalReview } from '../material';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { answerRegions, contextParts, explanationRequest, provenance } from './answer';

type Flight = {
  readonly admit: () => Promise<ConversationGeneration>;
  readonly sourceIdentity: string;
  admission: Promise<ConversationGeneration> | null;
  cancellation: Promise<void> | null;
  cancelled: boolean;
  generation: ConversationGeneration | null;
  stop: ReturnType<RuntimeClient['prepareConversationStop']> | null;
  wake: (() => void) | null;
};
const running = (generation: ConversationGeneration | null) =>
  generation?.status === 'pending' || generation?.status === 'streaming';

/** Presentation lifetime only; the shared native generation owner owns the job. */
export function SourceActions({ client, source, tone = 'content', explanationDisabledReason, disabled = false, onReturnToSource, onOpenMaterial, compact = false, menuActions = [], menuTrigger }: {
  readonly client: RuntimeClient;
  readonly source: SourceAnchor;
  readonly tone?: 'content' | 'media';
  readonly explanationDisabledReason?: string;
  readonly disabled?: boolean;
  /** Explain and Copy are icon buttons; Copy context and Propose Material join `menuActions` in one More menu. */
  readonly compact?: boolean;
  readonly menuActions?: ComponentProps<typeof Menu>['actions'];
  /** The caller's handle on the More menu, so a dialog it opens can return focus there. */
  readonly menuTrigger?: RefObject<View | null>;
  readonly onReturnToSource?: () => void;
  readonly onOpenMaterial?: (id: string) => void;
}) {
  const host = useRuntime();
  const { theme } = useUnistyles();
  const narrow = useWindowDimensions().width < 720;
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [proposalsOpen, setProposalsOpen] = useState(false);
  const ownTrigger = useRef<View>(null);
  const proposalTrigger = menuTrigger ?? ownTrigger;
  const [instruction, setInstruction] = useState('');
  const submittedInstruction = useRef('');
  const instructionChanged = instruction.trim() !== submittedInstruction.current;
  const [generation, setGeneration] = useState<ConversationGeneration | null>(null);
  const [answer, setAnswer] = useState('');
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [feedback, setFeedback] = useState('');
  // The text that failed to copy, offered again beside the failure.
  const [copyRetry, setCopyRetry] = useState<string | null>(null);
  // Explain needs a text provider; without one it says so beside the action instead of opening a doomed dialog.
  const [providerMissing, setProviderMissing] = useState(false);
  const [providerEndpoint, setProviderEndpoint] = useState<string | null>(null);
  const mounted = useRef(true);
  const active = useRef<Flight | null>(null);
  const displayed = useRef<Flight | null>(null);
  const uncertain = useRef<Flight | null>(null);
  const intentEpoch = useRef(0);
  const sourceIdentity = JSON.stringify(source);
  const currentSource = useRef(sourceIdentity);
  currentSource.current = sourceIdentity;
  const context = contextParts(source.text, source.locator.selectionStart, source.locator.selectionEnd);
  const selected = context.selected;
  const regions = answerRegions(answer);
  const variant = tone === 'media' ? 'pill' : 'quiet';

  function report(cause: unknown, message = 'This explanation didn’t finish.') {
    if (mounted.current) setError(failure(cause, message));
    else console.error(`Explanation cleanup failed; its saved Thread remains available in Chats: ${cause instanceof Error ? cause.message : String(cause)}`);
  }
  const stopFailed = (cause: unknown) => report(cause, 'The explanation couldn’t be stopped.');
  function resolveAdmission(flight: Flight): Promise<ConversationGeneration> {
    if (flight.generation) return Promise.resolve(flight.generation);
    flight.admission ??= flight.admit().then(value => {
      flight.generation = value;
      return value;
    }).finally(() => { flight.admission = null; });
    return flight.admission;
  }
  function cancel(flight: Flight): Promise<void> {
    flight.cancelled = true;
    flight.wake?.();
    if (flight.cancellation) return flight.cancellation;
    uncertain.current ??= flight;
    const inFlight = flight.admission !== null;
    const stop = async () => {
      let admitted: ConversationGeneration;
      try { admitted = await resolveAdmission(flight); }
      catch (cause) {
        if (!inFlight) throw cause;
        // Closing may precede a lost admission/validation receipt. Recover
        // exactly that command through Rust's receipt, never a fresh request.
        admitted = await resolveAdmission(flight);
      }
      if (running(admitted)) {
        flight.stop ??= client.prepareConversationStop(admitted.id);
        admitted = await client.stopConversationGeneration(flight.stop);
      }
      flight.generation = admitted;
      if (uncertain.current === flight) uncertain.current = null;
      if (mounted.current && displayed.current === flight) {
        setGeneration(admitted);
        // A stop that lands on a cancelled generation supersedes an earlier lost-receipt failure.
        if (admitted.status === 'cancelled') setError(null);
      }
    };
    flight.cancellation = stop().catch(cause => {
      flight.cancellation = null;
      throw cause;
    });
    return flight.cancellation;
  }
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      intentEpoch.current++;
      const flight = active.current ?? displayed.current ?? uncertain.current;
      if (flight) void cancel(flight).catch(stopFailed);
    };
  }, [client]);
  useEffect(() => {
    intentEpoch.current++;
    const flight = active.current ?? displayed.current ?? uncertain.current;
    active.current = null;
    displayed.current = null;
    if (flight) void cancel(flight).catch(stopFailed);
    setPending(false);
    setOpen(false);
    setGeneration(null);
    setAnswer('');
    setError(null);
    setFeedback('');
    setCopyRetry(null);
    setProviderMissing(false);
  }, [sourceIdentity]);

  async function observe(flight: Flight, admitted: ConversationGeneration) {
    flight.generation = admitted;
    if (flight.cancelled) {
      await cancel(flight);
      return;
    }
    while (!flight.cancelled) {
      const [current, page] = await Promise.all([
        client.conversationGeneration(admitted.id),
        client.conversationMessages(admitted.conversationId),
      ]);
      if (flight.cancelled || !mounted.current || active.current !== flight) return;
      const message = page.items.find(item => item.id === admitted.assistantMessageId);
      if (!message) throw new Error('The saved explanation response is unavailable. Open its Thread in Chats.');
      flight.generation = current;
      setGeneration(current);
      setAnswer(message.text);
      if (!running(current)) {
        // Partial text is mentioned only when there is some to keep.
        const kept = message.text.trim() ? ' Its partial text is kept.' : '';
        if (current.status !== 'complete')
          setError({ message: current.status === 'cancelled' ? `This explanation was stopped.${kept}` : `This explanation didn’t finish.${kept}`, detail: current.error ?? null });
        return;
      }
      // This is bounded progress sampling across the common native command
      // transport, not a retry of generation or a token-by-token IPC stream.
      await new Promise<void>(resolve => {
        const timer = setTimeout(() => { flight.wake = null; resolve(); }, 350);
        flight.wake = () => { clearTimeout(timer); flight.wake = null; resolve(); };
      });
    }
  }
  async function begin(admit: () => Promise<ConversationGeneration>) {
    if (active.current) return;
    const flight: Flight = { admit, sourceIdentity, admission: null, cancellation: null,
      cancelled: false, generation: null, stop: null, wake: null };
    active.current = flight;
    displayed.current = flight;
    setPending(true);
    setError(null);
    setCopyRetry(null);
    uncertain.current = flight;
    try {
      const admitted = await resolveAdmission(flight);
      if (!flight.cancelled && uncertain.current === flight) uncertain.current = null;
      await observe(flight, admitted);
    } catch (cause) {
      if (mounted.current && !flight.cancelled && active.current === flight) report(cause);
    } finally {
      if (active.current === flight) {
        active.current = null;
        if (mounted.current) setPending(false);
      }
    }
  }
  async function requestExplanation() {
    if (active.current) return;
    const owned = ++intentEpoch.current;
    if (uncertain.current) {
      setPending(true);
      try { await cancel(uncertain.current); }
      catch (cause) {
        if (mounted.current && currentSource.current === sourceIdentity && intentEpoch.current === owned) {
          setPending(false);
          stopFailed(cause);
        }
        return;
      }
    }
    if (!mounted.current || currentSource.current !== sourceIdentity || intentEpoch.current !== owned) return;
    const question = instruction.trim();
    const command = client.prepareConversationExplanation(source, question || explanationRequest);
    submittedInstruction.current = question;
    setGeneration(null);
    setAnswer('');
    void begin(() => client.explainConversationSource(command));
  }
  function retry() {
    if (instructionChanged || (!error && !uncertain.current)) {
      void requestExplanation();
      return;
    }
    if (uncertain.current) {
      const flight = uncertain.current;
      if (flight.cancelled) void cancel(flight).catch(stopFailed);
      else void begin(flight.admit);
    } else if (generation && running(generation)) {
      void begin(() => Promise.resolve(generation));
    } else if (generation && generation.status !== 'complete') {
      const previous = generation;
      let prepared: ConversationRetry | null = null;
      void begin(async () => {
        if (!prepared) {
          const conversation = await client.conversation(previous.conversationId);
          prepared = client.prepareConversationRetry(previous, conversation);
        }
        return client.retryConversationGeneration(prepared, previous);
      });
    } else {
      void requestExplanation();
    }
  }
  async function openExplanation() {
    // The runtime refuses a provider without an endpoint and model, so that case never opens the dialog.
    let missing = false;
    try {
      const provider = await client.conversationProvider();
      missing = !provider.endpoint.trim() || !provider.model.trim();
      setProviderEndpoint(provider.endpoint);
    } catch { /* Unreadable settings: the dialog reports the real failure. */ }
    if (!mounted.current || currentSource.current !== sourceIdentity) return;
    setProviderMissing(missing);
    if (!missing) changeOpen(true);
  }
  function changeOpen(value: boolean) {
    setOpen(value);
    if (value) {
      // The settings were read before this, and the explanation may have stopped meanwhile.
      if (!generation && !displayed.current?.generation && !active.current) {
        const flight = uncertain.current;
        if (flight?.sourceIdentity === sourceIdentity) {
          if (flight.cancelled) {
            displayed.current = flight;
            void cancel(flight).catch(stopFailed);
          } else void begin(flight.admit);
        } else void requestExplanation();
      }
    } else {
      intentEpoch.current++;
      setPending(false);
      const flight = active.current ?? displayed.current ?? uncertain.current;
      if (flight) void cancel(flight).catch(stopFailed);
      else if (running(generation) && generation) {
        const stop = client.prepareConversationStop(generation.id);
        void client.stopConversationGeneration(stop).then(setGeneration).catch(stopFailed);
      }
    }
  }
  async function copy(text: string) {
    try {
      if (!host.available) throw new Error(host.reason);
      await host.copyText(text);
      if (mounted.current) { setFeedback('Copied.'); setError(null); setCopyRetry(null); }
    } catch (cause) {
      if (mounted.current) { setFeedback(''); setCopyRetry(text); }
      report(cause, 'The text wasn’t copied.');
    }
  }
  const actions = <>
    <Row tight={compact}>
      {/* The answer sits in a panel beside the source with no scrim over it (golden reader-ocr-ai-explanation-and-magnifier).
          It stays modal: it opens from the modal Inspector, which blocks pointer input outside its own layers. */}
      <Dialog open={open} onOpenChange={value => value ? void openExplanation() : changeOpen(false)} title="Explain selected text"
        presentation="sidebar"
        trigger={<Button label="Explain" variant={variant} size={tone === 'media' && !narrow ? 'default' : 'compact'}
          tone={tone === 'media' ? 'info' : undefined} surface={tone} icon={tone === 'media' ? 'lightbulb' : undefined}
          disabled={disabled || !selected || !!explanationDisabledReason} />}>
        <View style={styles.region} testID="explanation-translation">
          <Text variant="sidebarTitle" muted accessibilityRole="header">Translation</Text>
          <Text selectable>{context.before}<Text selectable variant="listTitle">{context.selected}</Text>{context.after}</Text>
          {regions.translation ? <Text selectable muted>{regions.translation}</Text> : null}
        </View>
        {pending ? <Text accessibilityLiveRegion="polite">{
          generation ? 'Receiving explanation…' : 'Opening explanation…'
        }</Text> : null}
        {regions.explanation ? <View style={styles.region} testID="explanation-explanation">
          <Text variant="sidebarTitle" muted accessibilityRole="header">Explanation</Text>
          <Text selectable>{regions.explanation}</Text>
        </View> : null}
        {regions.grammar.length ? <View style={styles.region} testID="explanation-grammar">
          <Text variant="sidebarTitle" muted accessibilityRole="header">Grammar</Text>
          {regions.grammar.map((item, index) => <View key={`${index}:${item.point}`} style={styles.point}>
            <Text selectable variant="listTitle">{item.point}</Text>
            {item.note ? <Text selectable variant="caption" muted>{item.note}</Text> : null}
          </View>)}
        </View> : null}
        {generation?.status === 'cancelled' && !error ? <Text muted variant="caption" accessibilityLiveRegion="polite">
          {`This explanation was stopped.${answer.trim() ? ' Its partial text is kept.' : ''}`}</Text> : null}
        {answer ? <View style={styles.provenance}>
          <Icon name="conversation" size={14} color={theme.colors.muted} />
          <Text variant="detail" muted>{provenance(providerEndpoint)}</Text>
        </View> : null}
        {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
        <TextField testID="source-explanation-question" label="Question or correction request" value={instruction} onChangeText={setInstruction}
          maxLength={2048} editable={!pending && !running(generation)} />
        <Row>
          {running(generation) || pending || uncertain.current ? <Button label="Stop explanation" variant="secondary"
            onPress={() => {
              intentEpoch.current++;
              setPending(false);
              const flight = active.current ?? displayed.current ?? uncertain.current;
              if (flight) void cancel(flight).catch(stopFailed);
              else if (generation) void client.stopConversationGeneration(
                client.prepareConversationStop(generation.id),
              ).then(setGeneration).catch(stopFailed);
            }} /> : null}
          {!pending ? <Button label={error && !instructionChanged ? 'Retry explanation' : 'Ask another question'} onPress={retry} /> : null}
          <Button label="Provider settings" variant="secondary" onPress={() => {
            changeOpen(false);
            router.push('../messenger');
          }} />
        </Row>
      </Dialog>
      {compact ? <>
      {/* The footer keeps its row for the labelled actions; Copy joins the rarer ones in a quiet More menu. */}
      <Menu ref={proposalTrigger} label="More actions" icon="more" variant="mediaSelect" disabled={disabled} actions={[...menuActions,
        { id: 'copy-selected', label: 'Copy selected text', disabled: !selected, onPress: () => void copy(selected) },
        { id: 'copy-context', label: 'Copy context', disabled: !source.text, onPress: () => void copy(source.text) },
        { id: 'propose-material', label: 'Propose Material', disabled: !selected, onPress: () => setProposalsOpen(true) }]} />
      </> : <>
      <Button label="Copy selected text" variant={variant} size="compact" disabled={disabled || !selected}
        onPress={() => void copy(selected)} />
      <Button label="Copy context" variant={variant} size="compact" disabled={disabled || !source.text}
        onPress={() => void copy(source.text)} />
      <Button ref={proposalTrigger} label="Propose Material" variant={variant} size="compact" disabled={disabled || !selected}
        onPress={() => setProposalsOpen(true)} />
      </>}
    </Row>
    <MaterialProposalReview client={client} open={proposalsOpen} onOpenChange={setProposalsOpen}
      focusTarget={() => proposalTrigger.current} seed={null} source={source}
      onOpenMaterial={onOpenMaterial ?? (id => router.navigate({ pathname: '/materials', params: { id } }))}
      onReturnToSource={onReturnToSource} />
    {feedback || explanationDisabledReason || providerMissing || !open && error ? <View style={compact ? styles.notices : undefined}>
      {feedback ? <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">{feedback}</Text> : null}
      {explanationDisabledReason ? <Text tone={tone} variant="caption" muted>{explanationDisabledReason}</Text> : null}
      {providerMissing ? <Row>
        <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">Explanations need a text provider, and none is set up.</Text>
        <Button label="Set up provider" variant={tone === 'media' ? 'media' : 'secondary'} size="compact"
          onPress={() => { setProviderMissing(false); router.push('../messenger'); }} />
      </Row> : null}
      {!open && error ? <FailureNotice tone={tone} message={error.message} detail={error.detail}>
        {copyRetry !== null ? <Button label="Copy again" variant={tone === 'media' ? 'media' : 'secondary'} size="compact"
          disabled={disabled} onPress={() => void copy(copyRetry)} /> : null}
      </FailureNotice> : null}
    </View> : null}
  </>;
  // In a wrapping action row the result takes its own line below the actions, so they never move.
  return compact ? actions : <View style={styles.root}>{actions}</View>;
}

const styles = StyleSheet.create(theme => ({
  root: { flexShrink: 1, maxWidth: '100%' },
  notices: { flexBasis: '100%', minWidth: 0 },
  region: { ...surface(theme, 'inset'), padding: theme.spacing.medium, gap: theme.spacing.small },
  point: { gap: theme.spacing.tiny },
  provenance: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
}));
