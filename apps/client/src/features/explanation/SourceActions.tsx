import { StyleSheet } from 'react-native-unistyles';
import { useEffect, useRef, useState, type ComponentProps, type RefObject } from 'react';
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
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { contextParts } from './answer';
import type { Explanation } from './useExplanation';

/** What can be done with a source's own text. The caller shows the panel of the explanation it hands in. */
export function SourceActions({ client, source, explanation, tone = 'content', explanationDisabledReason, disabled = false, onReturnToSource, onOpenMaterial, compact = false, menuActions = [], menuTrigger }: {
  readonly client: RuntimeClient;
  readonly source: SourceAnchor;
  /** Null where this source cannot be explained, with the reason. */
  readonly explanation: Explanation | null;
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
  const narrow = useWindowDimensions().width < 720;
  const router = useRouter();
  const [proposalsOpen, setProposalsOpen] = useState(false);
  const ownTrigger = useRef<View>(null);
  const proposalTrigger = menuTrigger ?? ownTrigger;
  const [feedback, setFeedback] = useState('');
  // The text that failed to copy, offered again beside the failure.
  const [copyFailure, setCopyFailure] = useState<{ readonly text: string; readonly error: Failure } | null>(null);
  const mounted = useRef(true);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
  const sourceIdentity = JSON.stringify(source);
  useEffect(() => { setFeedback(''); setCopyFailure(null); }, [sourceIdentity]);
  const { selected } = contextParts(source.text, source.locator.selectionStart, source.locator.selectionEnd);
  const variant = tone === 'media' ? 'pill' : 'quiet';
  const error = copyFailure?.error ?? explanation?.error;

  async function copy(text: string) {
    try {
      if (!host.available) throw new Error(host.reason);
      await host.copyText(text);
      if (mounted.current) { setFeedback('Copied.'); setCopyFailure(null); }
    } catch (cause) {
      if (mounted.current) { setFeedback(''); setCopyFailure({ text, error: failure(cause, 'The text wasn’t copied.') }); }
    }
  }
  const actions = <>
    <Row tight={compact}>
      <Button label="Explain" variant={variant} size={tone === 'media' && !narrow ? 'default' : 'compact'}
        tone={tone === 'media' ? 'info' : undefined} surface={tone} icon={tone === 'media' ? 'lightbulb' : undefined}
        disabled={disabled || !selected || !explanation || !!explanationDisabledReason} onPress={() => void explanation?.show()} />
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
    {feedback || explanationDisabledReason || explanation?.providerMissing || error ? <View style={compact ? styles.notices : undefined}>
      {feedback ? <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">{feedback}</Text> : null}
      {explanationDisabledReason ? <Text tone={tone} variant="caption" muted>{explanationDisabledReason}</Text> : null}
      {explanation?.providerMissing ? <Row>
        <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">Explanations need a text provider, and none is set up.</Text>
        <Button label="Set up provider" variant={tone === 'media' ? 'media' : 'secondary'} size="compact"
          onPress={() => { explanation.dismissProvider(); router.push('../messenger'); }} />
      </Row> : null}
      {error ? <FailureNotice tone={tone} message={error.message} detail={error.detail}>
        {copyFailure ? <Button label="Copy again" variant={tone === 'media' ? 'media' : 'secondary'} size="compact"
          disabled={disabled} onPress={() => void copy(copyFailure.text)} /> : null}
      </FailureNotice> : null}
    </View> : null}
  </>;
  // In a wrapping action row the result takes its own line below the actions, so they never move.
  return compact ? actions : <View style={styles.root}>{actions}</View>;
}

const styles = StyleSheet.create({
  root: { flexShrink: 1, maxWidth: '100%' },
  notices: { flexBasis: '100%', minWidth: 0 },
});
