import { useLayoutEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { RelatedBridge, RelatedPage, KnownItem } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { divider } from '@mlearn/ui/surface';
import { knowledgeState } from './knowledgeState';
import { meaningLine } from '../linguistic';
import { meaning, title } from './word';

type Props = {
    readonly client: RuntimeClient;
    readonly packageId: string;
    readonly targetId: string;
    readonly packageRevision: string;
    readonly onInspectTarget: (targetId: string) => void;
};

/** Scope changes remount the bounded presentation before old content can be used. */
export function RelatedDetails(props: Props) {
    return <RelatedDetailsBody key={JSON.stringify([props.packageId, props.targetId, props.packageRevision])} {...props} />;
}

/** The items of a page under the reasons they are there, in the order the package gives them. */
function reasons(page: RelatedPage) {
    const groups = new Map<string, { readonly word: KnownItem; readonly bridge: RelatedBridge }[]>();
    for (const bridge of page.bridges) {
        const word = page.related.find(({ item }) => item.links.some(({ link }) => bridge.to.startsWith(`${link}>`)));
        if (word) groups.set(bridge.label, [...groups.get(bridge.label) ?? [], { word, bridge }]);
    }
    return [...groups];
}

function RelatedDetailsBody({ client, packageId, targetId, packageRevision, onInspectTarget }: Props) {
    const [page, setPage] = useState<RelatedPage | null>(null);
    const [pending, setPending] = useState(true);
    const [error, setError] = useState<Failure | null>(null);
    const [stopped, setStopped] = useState(false);
    const [showSources, setShowSources] = useState(false);
    const operation = useRef<AbortController | null>(null);
    const retry = useRef<string | null>(null);
    async function load(after: string | null) {
        if (operation.current) return;
        const owner = new AbortController();
        operation.current = owner;
        retry.current = after;
        setPending(true); setError(null); setStopped(false);
        try {
            const value = await client.related({
                met: { packageId, item: targetId, expectedRevision: packageRevision, seen: [] }, after,
            }, owner.signal);
            if (operation.current === owner) setPage(value);
        } catch (cause) {
            if (operation.current !== owner) return;
            setError(failure(cause, text('related.lost')));
        } finally {
            if (operation.current === owner) { operation.current = null; setPending(false); }
        }
    }
    useLayoutEffect(() => {
        setPage(null);
        void load(null);
        return () => { operation.current?.abort(); operation.current = null; };
    }, [client, packageId, targetId, packageRevision]);
    return <View style={styles.stack} testID="related-details">
        <Row>
            <Button label={text('related.sources')} variant="disclosure" surface="media" size="compact"
                icon={showSources ? 'chevronDown' : 'chevronRight'}
                accessibilityState={{ expanded: showSources }}
                onPress={() => setShowSources(value => !value)} />
        </Row>
        {page ? <>
            <Facts word={page.center} showSources={showSources} />
            {!page.related.length ? <Text tone="media">{text('related.none')}</Text> : null}
            {reasons(page).map(([label, members]) => <View key={label} style={styles.stack} testID="related-reason">
                <Text tone="media" variant="inspectionBody" accessibilityRole="header">{label}</Text>
                {members.map(({ word, bridge }) => {
                    const state = knowledgeState(word.states.find(({ link }) => link === bridge.to)?.state);
                    return <View key={`${bridge.from} ${bridge.to}`} style={styles.relation} testID="related-item">
                        <Text tone="media" selectable>{title(word.item)}</Text>
                        <Text tone="media" muted variant="caption" selectable>{meaningLine(meaning(word.item)) || word.item.label}</Text>
                        {state ? <Row><Badge label={state.label} state={state.tone} variant="label" tone="media" size="compact" /></Row> : null}
                        <Facts word={word} showSources={showSources} />
                        <Button label={text('related.inspect', { word: title(word.item) })} variant="media" size="compact"
                            onPress={() => onInspectTarget(word.item.item)} />
                    </View>;
                })}
            </View>)}
        </> : null}
        {pending ? <Text tone="media" accessibilityLiveRegion="polite">{text('state.loading')}</Text> : null}
        {stopped ? <Text tone="media" accessibilityLiveRegion="polite">{text('state.stopped')}</Text> : null}
        {error ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
            <Button label={text('action.retry')} accessibilityLabel={text('related.retry')} variant="media" size="compact" disabled={pending}
                onPress={() => void load(retry.current)} />
        </FailureNotice> : null}
        <Row>
            {pending ? <Button label={text('action.stop')} variant="media" size="compact" onPress={() => {
                // Cancel only this read, not unrelated Inspector/source work.
                operation.current?.abort();
                operation.current = null; setPending(false); setStopped(true);
            }} /> : null}
            <Button label={text('action.refresh')} variant="media" size="compact" disabled={pending}
                onPress={() => void load(null)} />
            {page?.next ? <Button label={text('action.more')} variant="media" size="compact" disabled={pending || !!error}
                onPress={() => void load(page.next)} /> : null}
        </Row>
    </View>;
}

/** What the package tells about an item, in its own words. */
function Facts({ word, showSources }: { readonly word: KnownItem; readonly showSources: boolean }) {
    return <>
        {word.item.facts?.map(fact => <View key={fact.label} style={styles.stack}>
            <Text tone="media" selectable>{fact.label}: {fact.values.join(', ')}</Text>
            {showSources ? <Text tone="media" muted variant="caption" selectable>{fact.attribution}</Text> : null}
        </View>)}
        {showSources ? <Text tone="media" muted variant="caption" selectable>{word.item.attribution}</Text> : null}
    </>;
}

// Inspector's body owns scrolling; wrapping children never create a second viewport.
const styles = StyleSheet.create(theme => ({
    stack: { gap: theme.spacing.small, minWidth: 0, maxWidth: '100%',
        _web: { overflowWrap: 'anywhere' } },
    relation: { gap: theme.spacing.small, minWidth: 0, maxWidth: '100%',
        ...divider(theme, 'top', 'media'), paddingTop: theme.spacing.small },
}));
