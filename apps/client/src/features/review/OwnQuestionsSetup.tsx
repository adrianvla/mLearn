import { useCallback, useRef, useState } from 'react';
import { View } from 'react-native';
import { useFocusEffect } from 'expo-router';
import type { MaterialPracticePreview, Material, ReviewDirection } from '@mlearn/contracts';
import { failedAs, RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Panel, Row, Stack } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { text, type Phrase } from '@mlearn/texts';

import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { LanguageScope } from '../linguistic';

/** Material owns authored input; the package owns every question shown. */
const recall: Readonly<Record<ReviewDirection, Phrase>> = {
  written: text('ownQuestions.recall.written'), focused: text('ownQuestions.recall.focused'), audio: text('ownQuestions.recall.audio'),
};

export function OwnQuestionsSetup({ client, materialId, disabled, onStart, onEdit }: {
  readonly client: RuntimeClient;
  readonly materialId: string;
  readonly disabled: boolean;
  readonly onStart: (preview: MaterialPracticePreview) => Promise<boolean>;
  readonly onEdit: () => void;
}) {
  const [material, setMaterial] = useState<Material | null>(null);
  const [preview, setPreview] = useState<MaterialPracticePreview | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [loading, setLoading] = useState(true);
  const [pending, setPending] = useState(false);
  const [cancelled, setCancelled] = useState(false);
  const owner = useRef<object | null>(null);
  const operation = useRef<AbortController | null>(null);
  const flight = useRef(false);
  useFocusEffect(useCallback(() => {
    const scope = {}; owner.current = scope;
    setLoading(true); setError(null); setPreview(null);
    setPending(operation.current !== null);
    void client.material(materialId).then(value => {
      if (owner.current !== scope) return;
      setMaterial(value);
      if (!value) setError({ message: text('ownQuestions.gone'), detail: null });
    }).catch((cause: unknown) => {
      if (owner.current === scope) setError(failure(cause, text('ownQuestions.materialLost')));
    }).finally(() => { if (owner.current === scope) setLoading(false); });
    return () => { if (owner.current === scope) owner.current = null; operation.current?.abort(); };
  }, [client, materialId]));
  async function inspect() {
    const scope = owner.current;
    if (!scope || flight.current || disabled) return;
    const controller = new AbortController();
    operation.current = controller; flight.current = true;
    setPending(true); setError(null); setCancelled(false); setPreview(null);
    try {
      const current = await client.material(materialId);
      if (owner.current !== scope) return;
      if (!current) throw new RuntimeError('declined');
      setMaterial(current);
      const value = await client.materialPracticePreview(current.id, current.revision, controller.signal);
      if (owner.current === scope) setPreview(value);
    } catch (cause) {
      if (owner.current !== scope) return;
      if (controller.signal.aborted && failedAs(cause, 'cancelled'))
        setCancelled(true);
      else setError(failure(cause, text('ownQuestions.lost')));
    } finally {
      if (operation.current === controller) operation.current = null;
      flight.current = false;
      if (owner.current) setPending(false);
    }
  }
  async function start() {
    const scope = owner.current;
    if (!scope || !preview || disabled || flight.current) return;
    flight.current = true;
    try {
      if (!await onStart(preview) && owner.current === scope) setPreview(null);
    } finally { flight.current = false; }
  }
  return <LanguageScope packageId={material?.content.packageId}><Stack>
    {loading ? <Text accessibilityLiveRegion="polite">{text('ownQuestions.loading')}</Text> : null}
    {material ? <>
      <Text variant="entryTitle" selectable writing>{material.content.phrase}</Text>
      <Text selectable>{material.content.meaning}</Text>
    </> : null}
    <Row>
    <Button label={text('ownQuestions.edit')} variant="quiet" disabled={disabled || pending} onPress={onEdit} />
    <Button label={text('ownQuestions.show')} variant={preview ? 'secondary' : 'primary'}
      busy={pending} disabled={disabled || loading || !material || pending}
      onPress={() => void inspect()} />
    </Row>
    {pending ? <Button label={text('ownQuestions.stop')} variant="quiet" onPress={() => operation.current?.abort()} /> : null}
    {cancelled ? <Text testID="authored-preview-cancelled" accessibilityLiveRegion="polite">{text('ownQuestions.stopped')}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label={text('action.retry')} accessibilityLabel={text('ownQuestions.retry')} variant="secondary" disabled={disabled || loading || !material || pending}
        onPress={() => void inspect()} />
    </FailureNotice> : null}
    {preview ? <View testID="authored-question-preview"><Stack>
      <Text variant="caption" muted>{text('ownQuestions.counts')}</Text>
      <Button label={text('ownQuestions.practise')} disabled={disabled || pending} onPress={() => void start()} />
      {preview.questions.map(question => <Panel key={question.id} inset="compact">
        <Text variant="section" accessibilityRole="header">{recall[question.direction]}</Text>
        <Text variant="caption" muted>{text('ownQuestions.cue')}</Text><Text selectable writing={question.cueWriting}>{question.cue}</Text>
        <Text variant="caption" muted>{text('ownQuestions.answer')}</Text><Text selectable written={question.answerWriting}>{question.answer}</Text>
        <Text variant="caption" muted>{text('ownQuestions.asked')}</Text>
        {question.parts.map(part => <Text key={part.id} selectable>{part.ability ? part.label : text('ownQuestions.notCounted', { part: part.label })}</Text>)}
      </Panel>)}
    </Stack></View> : null}
  </Stack></LanguageScope>;
}
