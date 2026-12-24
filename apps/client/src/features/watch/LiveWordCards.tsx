import { isKnown } from '@mlearn/ui/word-color';
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { ScrollView, View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Candidate, AnalysisBatch, DictionaryResult, SourceAnchor, SourceRecord } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { DictionaryCard } from '@mlearn/ui/dictionary-card';
import { MediaOverlay } from '@mlearn/ui/media-overlay';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import type { Inspection } from '../inspector';
import { cueAnchor, displayedText } from '../material';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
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
export function LiveWordCards({ client, batch, source, cueKey, onInspect, onShown, focusFallback, onClose }: {
    readonly client: RuntimeClient;
    readonly batch: AnalysisBatch;
    readonly source: SourceRecord;
    readonly cueKey: string;
    readonly onInspect: (inspection: Inspection) => void;
    /** The items whose meaning is in view. */
    readonly onShown: (items: ReadonlySet<string>) => void;
    readonly focusFallback: RefObject<View | null>;
    readonly onClose: () => void;
}) {
    const viewport = useWindowDimensions();
    const [cards, setCards] = useState<readonly Card[]>([]);
    const [scrollWidth, setScrollWidth] = useState(320);
    const cardWidth = Math.max(0, Math.min(300, scrollWidth - 20));
    const scroll = useRef<ScrollView>(null);
    const focusedColumn = useRef<number | null>(null);
    useLayoutEffect(() => {
        // Focus reveals the close control after the initial focus scroll.
        // Reapply it against the resulting viewport and resized columns.
        if (focusedColumn.current !== null)
            scroll.current?.scrollTo({ x: focusedColumn.current * (cardWidth + 10), animated: false });
    }, [scrollWidth, cardWidth]);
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
            if (token.nearbyMeaning === false || batch.annotations.some(annotation =>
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
    useEffect(() => {
        let active = true;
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
            if (!active) return;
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
                .then(value => { if (active) present(value.items); })
                .catch((cause: unknown) => {
                    if (active) setError(failure(cause, 'Meanings for these words couldn’t be looked up.'));
                }).finally(() => { if (active) setPending(false); });
        }
        return () => { active = false; };
    }, [client, batch.sourceId, batch.subtitleRevision, batch.packageRevision, cueKey, targetKey, reload]);
    useEffect(() => {
        if (!cards.length) return;
        const timer = setTimeout(() => publish(history.current.filter(card => card.expiresAt > Date.now())),
            Math.max(0, Math.min(...cards.map(card => card.expiresAt)) - Date.now()));
        return () => clearTimeout(timer);
    }, [cards]);
    useEffect(() => {
        onShown(new Set(cards.flatMap(card => card.result.state === 'available' ? [card.id] : [])));
    }, [cards, onShown]);
    useEffect(() => () => onShown(new Set()), [onShown]);
    const sourceIdentity = JSON.stringify([batch.sourceId, batch.subtitleRevision, batch.packageRevision]);
    const current = useRef<string | null>(sourceIdentity); current.current = sourceIdentity;
    useEffect(() => () => { current.current = null; }, []);
    async function inspect(card: Card, anchor: Inspection['anchor']) {
        const captured = card.sourceAnchor;
        const locator = captured.locator;
        if (locator.kind !== 'video') return;
        const cueIndex = locator.cueIndex;
        if (cueIndex === null || locator.subtitleRevision === null) return;
        try {
            const position = await client.cuePosition(captured.sourceId, locator.subtitleRevision, cueIndex);
            if (current.current !== sourceIdentity) return;
            onInspect({ sourceForm: card.sourceForm, context: card.context, words: card.alternatives,
                initialTargetId: card.id, packageRevision: batch.packageRevision, anchor,
                sourceAnchor: { ...captured, locator: { ...locator, positionMs: position } } });
        } catch (cause) { if (current.current === sourceIdentity) setError(failure(cause, 'This word couldn’t be opened.')); }
    }
    // An open translator always says what it is doing, so an empty line never looks like a broken one.
    const empty = !cards.length && !pending && !error;
    const rows = viewport.width < 720 && viewport.height < 650 ? 1 : 2;
    return <MediaOverlay testID="live-word-cards" variant="cards"
        closeLabel="Hide live word translator" onClose={onClose}>
        <View style={[styles.content, pending || error || empty ? styles.feedback : null]}>
            {empty ? <Text variant="caption" tone="media" accessibilityLiveRegion="polite">
                {visible.size ? 'No words to look up in this line.' : 'No subtitle line on screen.'}</Text> : null}
            {empty ? null : <ScrollView ref={scroll} horizontal style={styles.scroll} contentContainerStyle={styles.cards}
                onLayout={event => setScrollWidth(event.nativeEvent.layout.width)}
                keyboardShouldPersistTaps="handled">
                {Array.from({ length: Math.ceil(cards.length / rows) }, (_, column) =>
                    <View key={column} style={[styles.column, { width: cardWidth }]}
                        onFocus={() => {
                            focusedColumn.current = column;
                            scroll.current?.scrollTo({ x: column * (cardWidth + 10), animated: false });
                        }}
                        onBlur={() => { focusedColumn.current = null; }}>
                    {cards.slice(column * rows, (column + 1) * rows).map(card => card.result.state === 'available' ?
                    <DictionaryCard key={card.id} meaning={card.result.summary.summary}
                        focusFallback={focusFallback}
                        reading={card.result.summary.sound ?? card.result.summary.title}
                        onActivate={anchor => void inspect(card, anchor)} /> :
                    <View key={card.id} style={styles.unavailable}>
                        <FailureNotice tone="media" message={`No dictionary entry for ${card.sourceForm} right now.`} detail={card.result.message}>
                          <Button label="Retry" accessibilityLabel="Retry dictionary entry" size="compact" variant="media" onPress={() => setReload(value => value + 1)} />
                        </FailureNotice>
                    </View>)}
                    </View>)}
            </ScrollView>}
            {pending ? <Text variant="caption" tone="media" accessibilityLiveRegion="polite">Looking up dictionary meanings…</Text> : null}
            {error ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
                <Button label="Retry" accessibilityLabel="Retry live word lookup" size="compact" variant="media" onPress={() => setReload(value => value + 1)} /></FailureNotice> : null}
        </View>
    </MediaOverlay>;
}

const styles = StyleSheet.create(theme => ({
    content: { minWidth: 0, gap: theme.spacing.tiny },
    scroll: { flexGrow: 0, flexShrink: 1 },
    cards: { flexDirection: 'row', gap: 10, paddingVertical: 10, paddingHorizontal: 10 },
    column: { gap: 10 },
    feedback: { padding: theme.spacing.small, ...surface(theme, 'popover') },
    unavailable: { maxWidth: 300, gap: theme.spacing.tiny, padding: theme.spacing.small,
        ...surface(theme, 'popover') },
}));
