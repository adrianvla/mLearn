import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Capability, ScopeCoverage } from '@mlearn/contracts';
import { Facts, Section } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { Badge } from '@mlearn/ui/badge';
import { limitRow } from './limits';
import { divider } from '@mlearn/ui/surface';

const count = (value: number) => value.toLocaleString();

export function Coverage({ coverage, capabilities }: { readonly coverage: ScopeCoverage; readonly capabilities: readonly Capability[] }) {
  return <>
    <Section title="Coverage">
      <View style={styles.rows} testID="plan-coverage">
        <Text>{count(coverage.distinctTargets)} words in this scope{coverage.overlappingTargets
          ? ` · ${count(coverage.overlappingTargets)} in more than one group, counted once` : ''}</Text>
        {coverage.groups.map(group => <View key={group.group} style={styles.row}>
          <Text variant="listTitle">{group.label}</Text>
          {group.availability.state === 'available'
            ? <Text variant="caption" muted>{count(group.targets)} words{group.shared ? ` · ${count(group.shared)} shared` : ''}</Text>
            : <View style={styles.unavailable}><Badge variant="label" state="warning" label="Unavailable" />
              <Text variant="caption" muted>{group.availability.reason.kind === 'unsupplied'
                ? group.availability.reason.reason : 'This language package doesn’t list this group.'}</Text></View>}
        </View>)}
        {coverage.requirements.map(requirement => {
          const { supported, weak, unmeasured, claimedKnown, claimedUnknown } = requirement.counts;
          const capability = capabilities.find(value => value.id === requirement.capability)?.label;
          return <View key={requirement.requirement} style={styles.requirement} testID={`plan-requirement-${requirement.requirement}`}>
            <Text variant="listTitle">{requirement.label}</Text>
            {capability ? <Text variant="caption" muted>{capability}</Text> : null}
            <View style={styles.counts}>
              <Badge variant="label" state="positive" label={`Supported ${count(supported)}`} />
              <Badge variant="label" state="warning" label={`Weak ${count(weak)}`} />
              <Badge variant="label" state="neutral" label={`Unmeasured ${count(unmeasured)}`} />
              {claimedKnown || claimedUnknown ? <Badge variant="label" state="info"
                label={`Marked by you ${count(claimedKnown + claimedUnknown)}`} /> : null}
            </View>
          </View>;
        })}
      </View>
    </Section>
    <Limits limits={coverage.limits} title="What this can’t tell you" testID="plan-limits" />
  </>;
}

export function Limits({ limits, title, testID }: {
  readonly limits: ScopeCoverage['limits'];
  readonly title: string;
  readonly testID: string;
}) {
  return <Section title={title}>
    <Facts facts={limits.map(limitRow)} testID={testID} />
  </Section>;
}

const styles = StyleSheet.create(theme => ({
  rows: { gap: theme.spacing.small },
  row: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between',
    gap: theme.spacing.small, paddingVertical: theme.spacing.tiny, ...divider(theme, 'bottom') },
  unavailable: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small, flexShrink: 1 },
  requirement: { gap: theme.spacing.tiny, paddingVertical: theme.spacing.small },
  counts: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.tiny },
}));
