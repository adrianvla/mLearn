import { useEffect, useState } from 'react';
import { View } from 'react-native';
import type { Candidate, Item } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Text } from '@mlearn/ui/text';
import { failure, type Failure } from '../failure';
import { meaningLine } from '../linguistic';
import { meaning, metItem, title } from './word';

/** The other entries the text can mean, each looked up as it was met, so it has the name it would open with. */
export function Alternatives({ client, packageId, packageRevision, words, current, disabled, onChoose }: {
    readonly client: RuntimeClient;
    readonly packageId: string;
    readonly packageRevision?: string;
    readonly words: readonly Candidate[];
    readonly current: number;
    readonly disabled: boolean;
    readonly onChoose: (index: number) => void;
}) {
    const [found, setFound] = useState<readonly { readonly index: number; readonly item: Item }[]>([]);
    const [error, setError] = useState<Failure | null>(null);
    const [reload, setReload] = useState(0);
    useEffect(() => {
        let active = true;
        setFound([]); setError(null);
        void (async () => {
            for (const [index, word] of words.entries()) {
                if (index === current) continue;
                const { item } = await client.lookUp(metItem(packageId, packageRevision, word));
                if (!active) return;
                setFound(items => [...items, { index, item }]);
            }
        })().catch((cause: unknown) => { if (active) setError(failure(cause, text('inspector.alternativesLost'))); });
        return () => { active = false; };
    }, [client, packageId, packageRevision, words, current, reload]);
    return <View testID="inspector-alternatives">
        {found.map(({ index, item }) => <Button key={index} variant="option" surface="media" disabled={disabled}
            label={[title(item), meaningLine(meaning(item))].filter(Boolean).join(' · ')} onPress={() => onChoose(index)} />)}
        {error ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
            <Button label={text('action.retry')} accessibilityLabel={text('inspector.retryAlternatives')} size="compact" variant="media" onPress={() => setReload(value => value + 1)} />
        </FailureNotice> : found.length < words.length - 1 ? <Text tone="media" muted variant="caption" accessibilityLiveRegion="polite">{text('state.loading')}</Text> : null}
    </View>;
}
