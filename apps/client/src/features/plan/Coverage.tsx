import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Capability, ScopeCoverage } from '@mlearn/contracts';
import { Facts, Section } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { Badge } from '@mlearn/ui/badge';
import { text, type Phrase } from '@mlearn/texts';
import { limitRow } from './limits';
import { divider } from '@mlearn/ui/surface';

export function Coverage({ coverage, capabilities }: { readonly coverage: ScopeCoverage; readonly capabilities: readonly Capability[] }) {
  return <>
    <Section title={text('coverage.title')}>
      <View style={styles.rows} testID="plan-coverage">
        <Text>{coverage.overlappingTargets ? text('coverage.wordsShared', { count: coverage.distinctTargets, shared: coverage.overlappingTargets })
          : text('coverage.words', { count: coverage.distinctTargets })}</Text>
        {coverage.groups.map(group => <View key={group.group} style={styles.row}>
          <Text variant="listTitle">{group.label}</Text>
          {group.availability.state === 'available'
            ? <Text variant="caption" muted>{group.shared ? text('coverage.groupShared', { count: group.targets, shared: group.shared })
              : text('coverage.group', { count: group.targets })}</Text>
            : <View style={styles.unavailable}><Badge variant="label" state="warning" label={text('state.unavailable')} />
              <Text variant="caption" muted>{group.availability.reason.kind === 'unsupplied'
                ? group.availability.reason.reason : text('coverage.groupNotListed')}</Text></View>}
        </View>)}
        {coverage.requirements.map(requirement => {
          const { known, inferredKnown, inferredUnknown, unknown, untracked } = requirement.counts;
          const capability = capabilities.find(value => value.id === requirement.capability)?.label;
          return <View key={requirement.requirement} style={styles.requirement} testID={`plan-requirement-${requirement.requirement}`}>
            <Text variant="listTitle">{requirement.label}</Text>
            {capability ? <Text variant="caption" muted>{capability}</Text> : null}
            <View style={styles.counts}>
              <Badge variant="label" state="positive" label={text('coverage.known', { words: known })} />
              {inferredKnown ? <Badge variant="label" state="positive" label={text('coverage.knownGuess', { words: inferredKnown })} /> : null}
              {inferredUnknown ? <Badge variant="label" state="negative" label={text('coverage.unknownGuess', { words: inferredUnknown })} /> : null}
              <Badge variant="label" state="negative" label={text('coverage.unknown', { words: unknown })} />
              <Badge variant="label" state="neutral" label={text('coverage.untracked', { words: untracked })} />
            </View>
          </View>;
        })}
      </View>
    </Section>
    <Limits limits={coverage.limits} title={text('coverage.limits')} testID="plan-limits" />
  </>;
}

export function Limits({ limits, title, testID }: {
  readonly limits: ScopeCoverage['limits'];
  readonly title: Phrase;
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
