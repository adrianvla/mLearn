import { isKnown } from '@mlearn/ui/word-color';
import { useEffect, useRef, useState, type RefObject } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Candidate, AnalysisBatch, DictionaryResult, SourceAnchor, SourceRecord } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { DictionaryCard } from '@mlearn/ui/dictionary-card';
import { MediaOverlay } from '@mlearn/ui/media-overlay';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import type { InspectedWord } from '../inspector';
import { meaningLine } from '../linguistic';
import { cueAnchor, displayedText } from '../material';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { around } from '../meeting';
import { surface } from '@mlearn/ui/surface';

type Card = {
    readonly id: string;
    readonly result: DictionaryResult;
    readonly sourceForm: string;
    readonly context: string;
    readonly alternatives: readonly Candidate[];
    readonly sourceAnchor: SourceAnchor;
    readonly expiresAt: number;
};

const sameForm = (a: Candidate | undefined, b: Candidate) => JSON.stringify([a?.seen, a?.hints]) === JSON.stringify([b.seen, b.hints]);

/** A bounded display history, never a second dictionary or Knowledge authority. */
export function LiveWordCards({ client, batch, ready, room, source, cueKey, onInspect, onShown, focusFallback, onClose }: {
    readonly client: RuntimeClient;
    readonly batch: AnalysisBatch;
    /** False while the line is being analyzed: a look-up shares that language guest and would be refused. */
    readonly ready: boolean;
    /** The height free above the subtitle. Only cards that fit in it whole are shown. */
    readonly room: number;
    readonly source: SourceRecord;
    readonly cueKey: string;
    readonly onInspect: (inspection: InspectedWord) => void;
    /** The items whose meaning is in view. */
    readonly onShown: (items: ReadonlySet<string>) => void;
    readonly focusFallback: RefObject<View | null>;
    readonly onClose: () => void;
}) {
    const [cards, setCards] = useState<readonly Card[]>([]);
    const [cardHeight, setCardHeight] = useState(0);
    const history = useRef<readonly Card[]>([]);
    const [pending, setPending] = useState(false);
    const [error, setError] = useState<Failure | null>(null);
    const [reload, setReload] = useState(0);
    const consumedReload = useRef(0);
    const candidates = new Map<string, Pick<Card, 'sourceForm' | 'context' | 'alternatives' | 'sourceAnchor'>>();
    const visible = new Set(cueKey ? cueKey.split(',').map(Number) : []);
    for (const cue of batch.cues) {
        if (!visible.has(cue.cue.index)) continue;
        for (const token of cue.tokens) {
            if (token.nearbyMeaning === false || token.notStudied || batch.annotations.some(annotation =>
                annotation.cueIndex === cue.cue.index && annotation.tokenStart === token.start
                && (isKnown(annotation.status)))) continue;
            // One card per lexical group, not six homographs crowding out the
            // next word. The initial dictionary alternative is not a sense rank.
            const target = token.candidates[0]?.item;
            if (target && candidates.size < 6 && !candidates.has(target))
                candidates.set(target, { sourceForm: token.displayText ?? token.text, context: displayedText(cue.cue.text, cue.tokens), alternatives: token.candidates,
                    sourceAnchor: cueAnchor(source, cue.cue, token, Math.max(0, cue.cue.startMs - source.subtitleOffsetMs)) });
        }
    }
    const targets = [...candidates.keys()];
    const targetKey = JSON.stringify(targets);
    function publish(next: readonly Card[]) {
        history.current = next;
        setCards(next);
    }
    const wanted = JSON.stringify([batch.sourceId, batch.subtitleRevision, batch.packageRevision, cueKey, targetKey, reload]);
    const latest = useRef(wanted); latest.current = wanted;
    const [asked, setAsked] = useState<string | null>(null);
    useEffect(() => {
        // A look-up stays valid while the same line is analyzed again; only another line or a retry replaces it.
        if (!ready || asked === wanted) return;
        setAsked(wanted);
        setPending(false);
        setError(null);
        if (!targets.length) return;
        const now = Date.now();
        const retained = history.current.filter(card => card.expiresAt > now);
        const retrying = reload !== consumedReload.current;
        consumedReload.current = reload;
        const missing = targets.flatMap(id => {
            const word = candidates.get(id)?.alternatives[0];
            // A card of the same item in another form of the word has another meaning.
            return !word || !retrying && retained.some(card => card.id === id && sameForm(card.alternatives[0], word)) ? [] : word;
        });
        function present(items: readonly DictionaryResult[]) {
            const current = targets.flatMap(id => {
                const source = candidates.get(id);
                const result = items.find(item => (item.state === 'available' ? item.summary.targetId : item.targetId) === id)
                    ?? retained.find(card => card.id === id)?.result;
                return source && result ? [{ id, ...source, result, expiresAt: Date.now() + 30000 }] : [];
            });
            publish([...current, ...retained.filter(card => !targets.includes(card.id))].slice(0, 6));
        }
        if (!missing.length) present([]);
        else {
            setPending(true);
            void client.inspectTargets(batch.sourceId, batch.subtitleRevision, batch.packageRevision, missing)
                .then(value => { if (latest.current === wanted) present(value.items); })
                .catch((cause: unknown) => {
                    if (latest.current === wanted) setError(failure(cause, 'Meanings for these words couldn’t be looked up.'));
                }).finally(() => { if (latest.current === wanted) setPending(false); });
        }
    }, [client, ready, wanted, asked]);
    useEffect(() => {
        if (!cards.length) return;
        const timer = setTimeout(() => publish(history.current.filter(card => card.expiresAt > Date.now())),
            Math.max(0, Math.min(...cards.map(card => card.expiresAt)) - Date.now()));
        return () => clearTimeout(timer);
    }, [cards]);
    const fitting = cardHeight ? Math.max(1, Math.floor((room - gap) / (cardHeight + gap))) : cards.length;
    const shown = cards.slice(0, fitting);
    const shownKey = JSON.stringify(shown.flatMap(card => card.result.state === 'available' ? [card.id] : []));
    useEffect(() => { onShown(new Set(JSON.parse(shownKey) as string[])); }, [shownKey, onShown]);
    useEffect(() => () => onShown(new Set()), [onShown]);
    const sourceIdentity = JSON.stringify([batch.sourceId, batch.subtitleRevision, batch.packageRevision]);
    const current = useRef<string | null>(sourceIdentity); current.current = sourceIdentity;
    useEffect(() => () => { current.current = null; }, []);
    async function inspect(card: Card, anchor: InspectedWord['anchor']) {
        const captured = card.sourceAnchor;
        const locator = captured.locator;
        if (locator.kind !== 'video') return;
        const cueIndex = locator.cueIndex;
        if (cueIndex === null || locator.subtitleRevision === null) return;
        try {
            const position = await client.cuePosition(captured.sourceId, locator.subtitleRevision, cueIndex);
            if (current.current !== sourceIdentity) return;
            onInspect({ sourceForm: card.sourceForm, context: card.context, words: card.alternatives,
                ...around({ sound: card.result.state === 'available' && !!card.result.summary.sound, meaning: true }),
                initialTargetId: card.id, packageRevision: batch.packageRevision, anchor,
                sourceAnchor: { ...captured, locator: { ...locator, positionMs: position } } });
        } catch (cause) { if (current.current === sourceIdentity) setError(failure(cause, 'This word couldn’t be opened.')); }
    }
    // An open translator always says what it is doing, so an empty line never looks like a broken one.
    const waiting = pending || asked !== wanted;
    const empty = !cards.length && !waiting && !error;
    return <MediaOverlay testID="live-word-cards" variant="cards"
        closeLabel="Hide live word translator" onClose={onClose}>
        <View style={styles.column}>
            {empty ? <View style={styles.feedback}><Text variant="caption" tone="media" accessibilityLiveRegion="polite">
                {visible.size ? 'No words to look up in this line.' : 'No subtitle line on screen.'}</Text></View> : null}
            {shown.map(card => card.result.state === 'available' ?
                <View key={card.id} onLayout={event => setCardHeight(event.nativeEvent.layout.height)}>
                    <DictionaryCard meaning={meaningLine(card.result.summary.summary)}
                        focusFallback={focusFallback}
                        reading={card.result.summary.sound ?? card.result.summary.title}
                        onActivate={anchor => void inspect(card, anchor)} />
                </View> :
                <View key={card.id} style={styles.feedback}>
                    <FailureNotice tone="media" message={`No dictionary entry for ${card.sourceForm} right now.`} detail={card.result.message}>
                        <Button label="Retry" accessibilityLabel="Retry dictionary entry" size="compact" variant="media" onPress={() => setReload(value => value + 1)} />
                    </FailureNotice>
                </View>)}
            {waiting && !cards.length && !error ? <View style={styles.feedback}>
                <Text variant="caption" tone="media" accessibilityLiveRegion="polite">Looking up dictionary meanings…</Text></View> : null}
            {error ? <View style={styles.feedback}><FailureNotice tone="media" message={error.message} detail={error.detail}>
                <Button label="Retry" accessibilityLabel="Retry live word lookup" size="compact" variant="media" onPress={() => setReload(value => value + 1)} /></FailureNotice></View> : null}
        </View>
    </MediaOverlay>;
}

const gap = 10;
const styles = StyleSheet.create(theme => ({
    column: { alignSelf: 'flex-start', width: 300 + 2 * gap, maxWidth: '100%', gap, padding: gap },
    feedback: { padding: theme.spacing.small, ...surface(theme, 'popover') },
}));
