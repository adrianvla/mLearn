import { useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangeIssue } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { issueGroups } from './copy';

export function IssueList({ issues, title = 'Details' }: { readonly issues: readonly ExchangeIssue[]; readonly title?: string }) {
  const [open, setOpen] = useState(false);
  if (!issues.length) return null;
  return <View style={styles.root} testID="exchange-issues">
    <Button label={`${title} (${issues.length})`} variant="disclosure" size="compact"
      icon={open ? 'chevronDown' : 'chevronRight'} iconPosition="leading" accessibilityState={{ expanded: open }}
      onPress={() => setOpen(value => !value)} />
    {open ? issueGroups(issues).map(group => <Text key={group.reason} variant="detail" muted selectable>
      {`${group.label}: ${group.subjects.join(', ')}`}</Text>) : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.tiny, minWidth: 0, alignItems: 'flex-start' },
}));
