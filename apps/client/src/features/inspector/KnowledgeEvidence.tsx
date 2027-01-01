import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Evidence, EvidencePage, Judge, TapKind } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { environmentLabel, verdict } from '../results';
import { divider } from '@mlearn/ui/surface';
import { text, type Phrase } from '@mlearn/texts';
import { knowledgeState } from './knowledgeState';

/** What happened with one link, the newest first, and which event its state rests on. */
export function KnowledgeEvidence({ client, link, label, onBack }: {
    readonly client: RuntimeClient;
    readonly link: string;
    readonly label: string;
    readonly onBack: () => void;
}) {
    const [page, setPage] = useState<EvidencePage | null>(null);
    const [pending, setPending] = useState(false);
    const [error, setError] = useState<Failure | null>(null);
    const [stopped, setStopped] = useState(false);
    const operation = useRef<AbortController | null>(null);
    const retry = useRef<string | null>(null);
    const back = useRef<View>(null);
    async function load(after: string | null) {
        if (operation.current) return;
        const owner = new AbortController();
        operation.current = owner;
        retry.current = after;
        setPending(true); setError(null); setStopped(false);
        try {
            const value = await client.evidence({ link, after }, owner.signal);
            if (operation.current === owner) setPage(value);
        } catch (cause) {
            if (operation.current === owner)
                setError(failure(cause, text('evidence.lost')));
        } finally {
            if (operation.current === owner) { operation.current = null; setPending(false); }
        }
    }
    useEffect(() => {
        back.current?.focus();
        void load(null);
        return () => { operation.current?.abort(); operation.current = null; };
    }, [client, link]);
    const state = knowledgeState(page?.state);
    return <View style={styles.stack} testID="knowledge-evidence">
        <Row>
            <Button ref={back} label={text('inspector.backToEntry')} icon="arrowLeft" variant="media" size="compact" onPress={onBack} />
            <Text variant="inspectionBody" tone="media" accessibilityRole="header">{text('evidence.title', { skill: label })}</Text>
        </Row>
        {page ? <>
            {state ? <View testID="knowledge-now"><Row><Text tone="media">{text('time.now')}</Text>
                <Badge label={state.label} state={state.tone} variant="label" tone="media" size="compact" /></Row></View> : null}
            {!page.items.length ? <Text tone="media">{text('evidence.none')}</Text> : null}
            {page.items.map(item => <Entry key={item.id} item={item} />)}
        </> : null}
        {pending ? <Text tone="media" accessibilityLiveRegion="polite">{text('evidence.loading')}</Text> : null}
        {stopped ? <Text tone="media" accessibilityLiveRegion="polite">{text('evidence.stopped')}</Text> : null}
        {error ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
            <Button label={text('action.retry')} accessibilityLabel={text('evidence.retry')} variant="media" size="compact" disabled={pending}
                onPress={() => void load(retry.current)} />
        </FailureNotice> : null}
        <Row>
            {pending ? <Button label={text('evidence.stop')} variant="media" size="compact" onPress={() => {
                operation.current?.abort();
                operation.current = null; setPending(false); setStopped(true);
            }} /> : null}
            <Button label={text('evidence.refresh')} variant="media" size="compact" disabled={pending}
                onPress={() => void load(null)} />
            {page?.next ? <Button label={text('evidence.older')} variant="media" size="compact" disabled={pending}
                onPress={() => void load(page.next)} /> : null}
        </Row>
    </View>;
}

function Entry({ item: { id, t, environment, imported, what, undone, corrected, now } }: { readonly item: Evidence }) {
    const notes = [
        what.kind === 'answered' ? judges[what.judge] : null,
        what.kind === 'answered' && what.worked ? text('evidence.workedOut') : null,
        what.kind === 'answered' && what.helped ? text('evidence.withHelp') : null,
        corrected ? text('evidence.corrected') : null,
        undone ? text('evidence.undone') : now ? text('evidence.decides') : null,
    ].filter(note => note !== null);
    return <View style={styles.entry} testID={`evidence-${id}`}>
        <Text tone="media" muted variant="caption">{text('evidence.when', { at: t, place: imported ? text('evidence.imported') : environmentLabel(environment) })}</Text>
        {what.kind === 'said' ? <Text tone="media">{said[what.said]}</Text> : null}
        {what.kind === 'given' ? <Text tone="media">{text('evidence.shownBefore')}</Text> : null}
        {what.kind === 'answered' ? <Row>
            {what.response ? <Text tone="media" selectable>{text('evidence.response', { answer: what.response })}</Text> : null}
            <Badge variant="label" tone="media" size="compact" {...verdict[what.got]} />
        </Row> : null}
        {notes.length ? <Text tone="media" muted variant="caption">{notes.flatMap((note, at) => at ? [' · ', note] : [note])}</Text> : null}
    </View>;
}

const said: Record<TapKind, Phrase> = {
    known: text('evidence.saidKnown'),
    unknown: text('evidence.saidUnknown'),
    withdraw: text('evidence.withdrew'),
    wrong: text('evidence.saidWrong'),
};
const judges: Record<Judge, Phrase> = { check: text('evidence.checked'), self: text('evidence.ratedByYou'), outside: text('evidence.outside') };

const styles = StyleSheet.create(theme => ({
    stack: { gap: theme.spacing.small, minWidth: 0 },
    entry: { gap: theme.spacing.small, ...divider(theme, 'top', 'media'),
        paddingTop: theme.spacing.small, minWidth: 0 },
}));
