import { useState } from 'react';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { text } from '@mlearn/texts';

export function OutcomeAttribution({ attribution }: { readonly attribution: string }) {
  const [expanded, setExpanded] = useState(false);
  // The package supplies both parts of the sentence. Separate only a revision
  // in the existing “source, revision; qualifier” citation format.
  const match = /^(.*), ([a-f\d]{7,40}); (.+)$/.exec(attribution);
  if (!match) return <Text variant="caption" muted selectable>{attribution}</Text>;
  const [, source, revision, qualifier] = match;
  return <>
    <Row>
      <Text variant="caption" muted selectable>{source}; {qualifier}</Text>
      <Button label={text('source.details')} variant="disclosure" size="compact"
        accessibilityState={{ expanded }} onPress={() => setExpanded(value => !value)} />
    </Row>
    {expanded ? <Text variant="caption" muted selectable>{text('source.revision', { revision })}</Text> : null}
  </>;
}
