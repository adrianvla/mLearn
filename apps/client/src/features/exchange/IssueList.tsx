import { useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangeIssue } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { text, type Phrase } from '@mlearn/texts';
import { issueGroups } from './copy';

export function IssueList({ issues, title = text('source.details') }: { readonly issues: readonly ExchangeIssue[]; readonly title?: Phrase }) {
  const [open, setOpen] = useState(false);
  if (!issues.length) return null;
  return <View style={styles.root} testID="exchange-issues">
    <Button label={text('text.counted', { title, count: issues.length })} variant="disclosure" size="compact"
      icon={open ? 'chevronDown' : 'chevronRight'} iconPosition="leading" accessibilityState={{ expanded: open }}
      onPress={() => setOpen(value => !value)} />
    {open ? issueGroups(issues).map(group => <Text key={group.reason} variant="detail" muted selectable>
      {text('exchange.issueLine', { reason: group.label, subjects: group.subjects })}</Text>) : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.tiny, minWidth: 0, alignItems: 'flex-start' },
}));
