import { useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangeIssue } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { issueText } from './copy';

const SHOWN = 5;

export function IssueList({ issues, title }: { readonly issues: readonly ExchangeIssue[]; readonly title?: string }) {
  const [all, setAll] = useState(false);
  if (!issues.length) return null;
  const visible = all ? issues : issues.slice(0, SHOWN);
  return <View style={styles.root} testID="exchange-issues">
    {title ? <Text variant="caption">{title}</Text> : null}
    {visible.map(issue => <Text key={`${issue.reason}:${issue.subject}`} variant="detail" muted>{issueText(issue)}</Text>)}
    {issues.length > SHOWN ? <Button label={all ? 'Show fewer' : `Show all ${issues.length}`} variant="quiet" size="compact"
      onPress={() => setAll(value => !value)} /> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.tiny, minWidth: 0 },
}));
