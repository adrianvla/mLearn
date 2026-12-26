import { useCallback, useEffect, useRef } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { KnownItem } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { chanceLine, useLearnerRead } from '../learner';
import { metItem, title } from './word';

/** From here on it is fair to say that a word could be worked out. */
const LIKELY = 0.5;

/** How likely the learner manages the link behind the word's state, and why, in one line. It takes the place of the entry
 * and of its footer, so that it never stands beside the state. */
export function LinkReason({ client, word, link, onBack }: {
    readonly client: RuntimeClient;
    readonly word: KnownItem;
    readonly link: string;
    readonly onBack: () => void;
}) {
    const { packageId, packageRevision, item } = word;
    const kind = item.links.find(value => link.startsWith(`${value.link}>`))?.kind ?? '';
    const back = useRef<View>(null);
    useEffect(() => { back.current?.focus(); }, []);
    const read = useCallback(async (signal: AbortSignal) => {
        const chance = (await client.linkChances({ packageId, links: [{ link, kind }] }, signal))?.[0];
        if (!chance) return { value: null, ready: false };
        if (!chance.through.length || (chance.worksOut ?? 0) < LIKELY) return { value: chanceLine(chance, Date.now()), ready: true };
        const near = await client.related({ met: metItem(packageId, packageRevision, { item: item.item, seen: [] }), after: null }, signal);
        const names = near.related.filter(({ item: other }) =>
            chance.through.some(from => other.links.some(value => from.startsWith(`${value.link}>`))));
        return { value: chanceLine(chance, Date.now(), names.slice(0, 2).map(({ item: other }) => title(other))), ready: true };
    }, [client, packageId, packageRevision, item.item, link, kind]);
    const { value, gettingReady, problem, retry } = useLearnerRead(client, read, 'Your chance couldn’t be loaded.');
    return <View style={styles.stack}>
        <Row>
            <Button ref={back} label="Back to entry" icon="arrowLeft" variant="media" size="compact" onPress={onBack} />
            <Text variant="inspectionBody" tone="media" accessibilityRole="header">Your chance</Text>
        </Row>
        {problem ? <FailureNotice tone="media" message={problem.message} detail={problem.detail}>
            <Button label="Retry" accessibilityLabel="Retry your chance" variant="media" size="compact" onPress={retry} />
        </FailureNotice> : <Text testID="link-reason" tone="media" muted={gettingReady} accessibilityLiveRegion="polite">
            {gettingReady ? 'Getting ready…' : value}</Text>}
    </View>;
}

const styles = StyleSheet.create(theme => ({ stack: { gap: theme.spacing.small, minWidth: 0 } }));
