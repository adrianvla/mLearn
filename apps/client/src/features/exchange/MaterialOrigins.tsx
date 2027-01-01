import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { MaterialId, MaterialOrigin } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { text } from '@mlearn/texts';
import { formatLabel } from './copy';

export function MaterialOrigins({ client, materialId, revision }: {
  readonly client: RuntimeClient; readonly materialId: MaterialId; readonly revision: number;
}) {
  const [origins, setOrigins] = useState<readonly MaterialOrigin[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [details, setDetails] = useState(false);
  useEffect(() => {
    let current = true;
    setFailed(false);
    client.materialOrigins(materialId).then(value => { if (current) setOrigins(value); }, () => { if (current) setFailed(true); });
    return () => { current = false; };
  }, [client, materialId, revision]);
  if (failed) return <Text variant="detail" muted>{text('exchange.originsLost')}</Text>;
  if (!origins?.length) return null;
  return <View style={styles.root} testID="material-origins">
    {origins.map(origin => {
      const last = origin.reviews[0];
      return <View key={origin.originId} style={styles.origin}>
        <Text variant="caption">{text('exchange.from', { format: formatLabel[origin.format], at: origin.importedAtMs })}</Text>
        {origin.reviews.length ? <Text variant="detail" muted>
          {last ? text('exchange.reviewsThereLast', { count: origin.reviews.length, at: last.answeredAtMs })
            : text('exchange.reviewsThere', { count: origin.reviews.length })}</Text> : null}
        {origin.kept.length ? <Text variant="detail" muted>{text('exchange.alsoKept', { fields: origin.kept })}</Text> : null}
        {origin.unmapped.length ? <Button label={text('source.details')} variant="disclosure" size="compact"
          accessibilityLabel={text('exchange.fieldDetails')} icon={details ? 'chevronDown' : 'chevronRight'} iconPosition="leading"
          accessibilityState={{ expanded: details }} onPress={() => setDetails(value => !value)} /> : null}
        {details && origin.unmapped.length ? <Text variant="detail" muted selectable>{origin.unmapped.join(', ')}</Text> : null}
      </View>;
    })}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.compact, minWidth: 0 },
  origin: { gap: theme.spacing.tiny, minWidth: 0, alignItems: 'flex-start' },
}));
