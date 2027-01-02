import { useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { MaterialContent, SourceAnchor } from '@mlearn/contracts';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { text, type Phrase } from '@mlearn/texts';
import { LanguageScope, WritingNotice, meaningLine } from '../linguistic';

export type MaterialTextField = 'phrase' | 'sound' | 'meaning' | 'context' | 'notes' | 'examples';

/** Where in its source a text stands, for who has to find it again. */
function placeOf(locator: SourceAnchor['locator']): Phrase {
  const bytes = (at: { readonly contextStart: number; readonly selectionStart: number; readonly selectionEnd: number }) =>
    ({ from: at.contextStart + at.selectionStart, to: at.contextStart + at.selectionEnd });
  switch (locator.kind) {
    case 'document': return text('source.inDocument', { resource: locator.resource, block: locator.blockId, ...bytes(locator) });
    case 'image': return text('source.inImage', { resource: locator.resourceId, region: locator.regionId, recognition: locator.ocrRevision });
    case 'message': return text('source.inMessage', { message: locator.messageId, revision: locator.messageRevision, ...bytes(locator) });
    case 'video': return locator.cueIndex === null ? text('source.atFrame', { seconds: locator.positionMs / 1000 }) : text('source.atCue', { cue: locator.cueIndex + 1 });
  }
}

/** Controlled authored text and read-only provenance, shared by saved and proposed Material. */
export function MaterialFields({ value, disabled, onChange }: {
  readonly value: MaterialContent;
  readonly disabled: boolean;
  readonly onChange: (update: (current: MaterialContent) => MaterialContent, field: MaterialTextField) => void;
}) {
  const [sourceDetails, setSourceDetails] = useState(false);
  function field(key: Exclude<MaterialTextField, 'examples'>, label: Phrase, maxLength: number, multiline = false) {
    return <TextField label={label} testID={`material-${key}`} value={value[key]} maxLength={maxLength}
      multiline={multiline} multilineSize="compact" editable={!disabled} onChangeText={typed => onChange(previous => ({
        ...previous, [key]: typed,
        attachments: key === 'phrase' ? previous.attachments.map(item => ({ ...item, audioBinding: null })) : previous.attachments,
      }), key)} />;
  }
  return <LanguageScope packageId={value.packageId}><View style={styles.fields}>
    <WritingNotice />
    <View style={styles.related}>
      <View style={styles.field}>{field('phrase', text('material.phrase'), 2048)}</View>
      <View style={styles.field}>{field('meaning', text('knowledge.meaning'), 32768, true)}</View>
    </View>
    {field('sound', text('card.reading'), 2048)}
    <View style={styles.related}>
      <View style={styles.field}>{field('context', text('material.context'), 32768, true)}</View>
      <View style={styles.field}>{field('notes', text('material.notes'), 32768, true)}</View>
    </View>
    <Text accessibilityRole="header">{text('material.examples')}</Text>
    {value.examples.map((example, index) => <View key={index} style={styles.example}>
      <TextField label={text('material.exampleNumber', { number: index + 1 })} value={example} maxLength={4096} editable={!disabled}
        onChangeText={typed => onChange(previous => ({
          ...previous, examples: previous.examples.map((item, i) => i === index ? typed : item),
        }), 'examples')} />
      <Button label={text('material.removeExample', { number: index + 1 })} size="compact" variant="quiet" disabled={disabled}
        onPress={() => onChange(previous => ({
          ...previous, examples: previous.examples.filter((_, i) => i !== index),
        }), 'examples')} />
    </View>)}
    <Row><Button label={text('material.addExample')} size="compact" variant="secondary" disabled={disabled || value.examples.length >= 16}
      onPress={() => onChange(previous => ({ ...previous, examples: [...previous.examples, ''] }), 'examples')} /></Row>
    {value.source ? <View style={styles.reference}>
      <Text variant="caption" muted>{text('material.originalContext')}</Text>
      <Text selectable writing>{value.source.text}</Text>
    </View> : null}
    {value.sense ? <View style={styles.reference}>
      <Badge label={text('material.sense')} />
      <Text selectable>{value.sense.heading} · {meaningLine(value.sense.texts)}</Text>
    </View> : null}
    {value.source || value.sense ? <View style={styles.reference}>
      <Button label={text('material.sourceDetails')} variant="quiet" size="compact"
        icon={sourceDetails ? 'chevronDown' : 'chevronRight'} accessibilityState={{ expanded: sourceDetails }}
        onPress={() => setSourceDetails(value => !value)} />
      {sourceDetails && value.source ? <Text variant="caption" muted selectable>{text('source.reference', { source: value.source.sourceId, place: placeOf(value.source.locator) })}</Text> : null}
      {sourceDetails && value.sense ? <Text variant="caption" muted selectable>{text('package.revision', { revision: value.packageRevision ?? '' })}</Text> : null}
    </View> : null}
  </View></LanguageScope>;
}

const styles = StyleSheet.create(theme => ({
  fields: { gap: theme.spacing.compact, minWidth: 0 },
  related: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.compact },
  field: { flexGrow: 1, flexShrink: 1, flexBasis: 260, minWidth: 0 },
  example: { gap: theme.spacing.small },
  reference: { gap: theme.spacing.small, paddingVertical: theme.spacing.small },
}));
