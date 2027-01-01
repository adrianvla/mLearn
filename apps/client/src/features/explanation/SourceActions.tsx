import { StyleSheet } from 'react-native-unistyles';
import { useEffect, useRef, useState, type ComponentProps, type ReactNode, type RefObject } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { useRouter } from 'expo-router';
import type { SourceAnchor } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Menu } from '@mlearn/ui/menu';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { MaterialProposalReview } from '../material';
import { ProviderDialog } from '../provider';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text as say, type Phrase, type Said } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import { contextParts } from './answer';
import type { Explanation } from './useExplanation';

/** What can be done with a source's own text. The caller shows the panel of the explanation it hands in. */
export function SourceActions({ client, source, explanation, tone = 'content', explanationDisabledReason, disabled = false, onReturnToSource, onOpenMaterial, compact = false, menuActions = [], menuTrigger, copied, children, last, onProviderChanged }: {
  readonly client: RuntimeClient;
  readonly source: SourceAnchor;
  /** Null where this source cannot be explained, with the reason. */
  readonly explanation: Explanation | null;
  readonly tone?: 'content' | 'media';
  readonly explanationDisabledReason?: Said;
  readonly disabled?: boolean;
  /** Explain and Copy are icon buttons; Copy context and Propose Material join `menuActions` in one More menu. */
  readonly compact?: boolean;
  readonly menuActions?: ComponentProps<typeof Menu>['actions'];
  /** The caller's handle on the More menu, so a dialog it opens can return focus there. */
  readonly menuTrigger?: RefObject<View | null>;
  /** Text the caller's own copy action takes, so no second action copies the same. */
  readonly copied?: string;
  /** The caller's own main actions, in one row with Explain; not in a compact row. */
  readonly children?: ReactNode;
  /** The caller's rarest action, after the quiet ones. */
  readonly last?: ReactNode;
  /** The text provider was set up from here. */
  readonly onProviderChanged?: () => void;
  readonly onReturnToSource?: () => void;
  readonly onOpenMaterial?: (id: string) => void;
}) {
  const host = useRuntime();
  const narrow = useWindowDimensions().width < 720;
  const router = useRouter();
  const [proposalsOpen, setProposalsOpen] = useState(false);
  const [providerOpen, setProviderOpen] = useState(false);
  const explainTrigger = useRef<View>(null);
  const ownTrigger = useRef<View>(null);
  const proposalTrigger = menuTrigger ?? ownTrigger;
  const [feedback, setFeedback] = useState<Phrase | null>(null);
  // The text that failed to copy, offered again beside the failure.
  const [copyFailure, setCopyFailure] = useState<{ readonly text: string; readonly error: Failure } | null>(null);
  const mounted = useRef(true);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
  const sourceIdentity = JSON.stringify(source);
  useEffect(() => { setFeedback(null); setCopyFailure(null); }, [sourceIdentity]);
  const { selected } = contextParts(source.text, source.locator.selectionStart, source.locator.selectionEnd);
  // Side by side, each copy takes a text no other takes; the More menu always holds the same actions.
  const copies = [{ id: 'copy-selected', label: say('source.copySelected'), text: selected }, { id: 'copy-context', label: say('source.copyContext'), text: source.text }]
    .filter((item, index, all) => compact || item.text && item.text !== copied && all.findIndex(other => other.text === item.text) === index);
  const error = copyFailure?.error ?? explanation?.missed;

  async function copy(text: string) {
    try {
      if (!host.available) throw new Error('The host is not available.');
      await host.copyText(text);
      if (mounted.current) { setFeedback(say('state.copied')); setCopyFailure(null); }
    } catch (cause) {
      if (mounted.current) { setFeedback(null); setCopyFailure({ text, error: failure(cause, say('source.notCopied')) }); }
    }
  }
  const main = <Row tight={compact}>
      {compact ? null : children}
      <Button ref={explainTrigger} label={say('explanation.explain')} variant={tone === 'media' ? 'pill' : 'secondary'} size={tone === 'media' && narrow ? 'compact' : 'default'}
        tone={tone === 'media' ? 'info' : undefined} surface={tone} icon="lightbulb"
        disabled={disabled || !selected || !explanation || !!explanationDisabledReason} onPress={() => void explanation?.show()} />
      {/* The footer keeps its row for the labelled actions; Copy joins the rarer ones in a quiet More menu. */}
      {compact ? <Menu ref={proposalTrigger} label={say('action.moreActions')} icon="more" variant="mediaSelect" disabled={disabled} actions={[...menuActions,
        ...copies.map(({ id, label, text }) => ({ id, label, disabled: !text, onPress: () => void copy(text) })),
        { id: 'propose-material', label: say('proposal.proposeNew'), disabled: !selected, onPress: () => setProposalsOpen(true) }]} /> : null}
    </Row>;
  const actions = <>
    {compact ? main : <View style={styles.rows}>{main}<Row>
      {copies.map(({ id, label, text }) => <Button key={id} label={label} variant="quiet" size="compact" disabled={disabled} onPress={() => void copy(text)} />)}
      <Button ref={proposalTrigger} label={say('proposal.proposeNew')} variant="quiet" size="compact" disabled={disabled || !selected}
        onPress={() => setProposalsOpen(true)} />
      {last}
    </Row></View>}
    <ProviderDialog client={client} open={providerOpen} onOpenChange={setProviderOpen} focusTarget={() => explainTrigger.current}
      onChanged={() => { explanation?.dismissProvider(); onProviderChanged?.(); }} />
    <MaterialProposalReview client={client} open={proposalsOpen} onOpenChange={setProposalsOpen}
      focusTarget={() => proposalTrigger.current} seed={null} source={source}
      onOpenMaterial={onOpenMaterial ?? (id => router.navigate({ pathname: '/materials', params: { id } }))}
      onReturnToSource={onReturnToSource} />
    {feedback || explanationDisabledReason || explanation?.providerMissing || error ? <View style={compact ? styles.notices : undefined}>
      {feedback ? <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">{feedback}</Text> : null}
      {explanationDisabledReason ? <Text tone={tone} variant="caption" muted>{explanationDisabledReason}</Text> : null}
      {explanation?.providerMissing ? <Row>
        <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">{say('explanation.needsProvider')}</Text>
        <Button label={say('provider.setUpOne')} variant={tone === 'media' ? 'media' : 'secondary'} size="compact"
          onPress={() => setProviderOpen(true)} />
      </Row> : null}
      {error ? <FailureNotice tone={tone} message={error.message} detail={error.detail}>
        {copyFailure ? <Button label={say('source.copyAgain')} variant={tone === 'media' ? 'media' : 'secondary'} size="compact"
          disabled={disabled} onPress={() => void copy(copyFailure.text)} /> : null}
      </FailureNotice> : null}
    </View> : null}
  </>;
  // In a wrapping action row the result takes its own line below the actions, so they never move.
  return compact ? actions : <View style={styles.root}>{actions}</View>;
}

const styles = StyleSheet.create(theme => ({
  root: { flexShrink: 1, maxWidth: '100%' },
  rows: { gap: theme.spacing.small },
  notices: { flexBasis: '100%', minWidth: 0 },
}));
