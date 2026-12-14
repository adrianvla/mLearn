import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { MaterialId, MaterialOrigin } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { formatLabel } from './copy';

const date = (ms: number) => new Date(ms).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });

export function MaterialOrigins({ client, materialId, revision }: {
  readonly client: RuntimeClient; readonly materialId: MaterialId; readonly revision: number;
}) {
  const [origins, setOrigins] = useState<readonly MaterialOrigin[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [fields, setFields] = useState(false);
  useEffect(() => {
    let current = true;
    setFailed(false);
    client.materialOrigins(materialId).then(value => { if (current) setOrigins(value); }, () => { if (current) setFailed(true); });
    return () => { current = false; };
  }, [client, materialId, revision]);
  if (failed) return <Text variant="detail" muted>Import details couldn’t be loaded.</Text>;
  if (!origins?.length) return null;
  return <View style={styles.root} testID="material-origins">
    {origins.map(origin => {
      const last = origin.reviews[0];
      return <View key={origin.originId} style={styles.origin}>
        <Text variant="caption">{`From ${formatLabel[origin.format]}, imported ${date(origin.importedAtMs)}`}</Text>
        {origin.reviews.length ? <Text variant="detail" muted>
          {`${origin.reviews.length} past reviews there${last ? `, last ${date(last.answeredAtMs)}` : ''}`}</Text> : null}
        {origin.unmapped.length ? <View style={styles.fields}>
          <Text variant="detail" muted>{`${origin.unmapped.length} source ${origin.unmapped.length === 1 ? 'field' : 'fields'} kept with this item`}</Text>
          <Button label={fields ? 'Hide' : 'Show'} accessibilityLabel={fields ? 'Hide source fields' : 'Show source fields'} variant="quiet" size="compact"
            onPress={() => setFields(value => !value)} />
        </View> : null}
        {fields && origin.unmapped.length ? <Text variant="detail" muted selectable>{origin.unmapped.join(', ')}</Text> : null}
      </View>;
    })}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.compact, minWidth: 0 },
  origin: { gap: theme.spacing.tiny, minWidth: 0 },
  fields: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.compact, flexWrap: 'wrap' },
}));
