import { useCallback, useState } from 'react';
import { View } from 'react-native';
import type { KnowledgeState, KnownItem } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Badge } from '@mlearn/ui/badge';
import { Explained } from '@mlearn/ui/explained';
import { text } from '@mlearn/texts';
import { chanceLine, useLearnerRead } from '../learner';
import { knowledgeState } from './knowledgeState';
import { metItem, title } from './word';

/** From here on it is fair to say that a word could be worked out. */
const LIKELY = 0.5;

/** The state of one link of a word. Pointed at, tapped or reached with the keyboard it says in one line why. */
export function StateLabel({ client, word, link, state }: {
    readonly client: RuntimeClient;
    readonly word: KnownItem;
    readonly link: string;
    readonly state: KnowledgeState;
}) {
    // Counted, because the answer changes with what the learner has just said: every time it is asked it is read anew.
    const [asked, setAsked] = useState(0);
    const read = useCallback(async (signal: AbortSignal) => {
        if (!asked) return { value: null, ready: true };
        const { packageId, packageRevision, item } = word;
        const kind = item.links.find(value => link.startsWith(`${value.link}>`))?.kind ?? '';
        const chance = (await client.linkChances({ packageId, links: [{ link, kind }] }, signal))?.[0];
        if (!chance) return { value: null, ready: false };
        if (!chance.through.length || (chance.worksOut ?? 0) < LIKELY) return { value: chanceLine(chance, Date.now()), ready: true };
        const near = await client.related({ met: metItem(packageId, packageRevision, { item: item.item, seen: [] }), after: null }, signal);
        const names = near.related.filter(({ item: other }) =>
            chance.through.some(from => other.links.some(value => from.startsWith(`${value.link}>`))));
        return { value: chanceLine(chance, Date.now(), names.slice(0, 2).map(({ item: other }) => title(other))), ready: true };
    }, [client, word, link, asked]);
    const { value, problem } = useLearnerRead(client, read, text('chance.lost'));
    const label = knowledgeState(state);
    return label ? <Explained name={text('state.why', { state: label.label })} why={problem?.message ?? value ?? text('state.gettingReady')} onAsk={() => setAsked(times => times + 1)}>
        <View testID="knowledge-state"><Badge label={label.label} state={label.tone} variant="label" tone="media" /></View>
    </Explained> : null;
}
