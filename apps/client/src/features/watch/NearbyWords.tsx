import { isKnown } from '@mlearn/ui/word-color';
import { Surface } from '@mlearn/ui/ground';
import { useEffect, useRef, useState, type RefObject } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Candidate, AnalysisBatch, DictionaryResult, Failure as Why, SourceAnchor, SourceRecord } from '@mlearn/contracts';
import { candidatesOf, RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { WordPreview } from '@mlearn/ui/word-preview';
import { MediaOverlay } from '@mlearn/ui/media-overlay';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import type { InspectedWord } from '../inspector';
import { meaningLine } from '../linguistic';
import { cueAnchor, displayedText } from '../material';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { explained, failure, isFinal, type Failure } from '../failure';
import { around } from '../meeting';
import { text } from '@mlearn/texts';

type NearbyWord = {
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
/** A word without an entry. Only what may pass invites to try again. */
function NoEntry({ word, why, onRetry }: { readonly word: string; readonly why: Why; readonly onRetry: () => void }) {
    const failed = explained(why, text('watch.noEntryFor', { word }));
    const never = isFinal(failed);
    return <FailureNotice message={never ? text('watch.noEntryFor', { word }) : failed.message} detail={failed.detail}>
        {never ? null : <Button label={text('action.retry')} accessibilityLabel={text('watch.retryEntry')} size="compact" variant="secondary" onPress={onRetry} />}
    </FailureNotice>;
}

export function NearbyWords({ client, batch, ready, room, source, cueKey, onInspect, onShown, focusFallback, onClose }: {
    readonly client: RuntimeClient;
    readonly batch: AnalysisBatch;
    /** False while the line is being analyzed: a look-up shares that language guest and would be refused. */
    readonly ready: boolean;
    /** The height free above the subtitle. Only words that fit in it whole are shown. */
    readonly room: number;
    readonly source: SourceRecord;
    readonly cueKey: string;
    readonly onInspect: (inspection: InspectedWord) => void;
    /** The items whose meaning is in view. */
    readonly onShown: (items: ReadonlySet<string>) => void;
    readonly focusFallback: RefObject<View | null>;
    readonly onClose: () => void;
}) {
    const [words, setWords] = useState<readonly NearbyWord[]>([]);
    const [previewHeight, setPreviewHeight] = useState(0);
    const history = useRef<readonly NearbyWord[]>([]);
    const [pending, setPending] = useState(false);
    const [error, setError] = useState<Failure | null>(null);
    const [reload, setReload] = useState(0);
    const consumedReload = useRef(0);
    const candidates = new Map<string, Pick<NearbyWord, 'sourceForm' | 'context' | 'alternatives' | 'sourceAnchor'>>();
    const visible = new Set(cueKey ? cueKey.split(',').map(Number) : []);
    for (const cue of batch.cues) {
        if (!visible.has(cue.cue.index)) continue;
        for (const token of cue.tokens) {
            if (token.nearbyMeaning === false || token.notStudied || batch.annotations.some(annotation =>
                annotation.cueIndex === cue.cue.index && annotation.tokenStart === token.start
                && (isKnown(annotation.status)))) continue;
            // One word per lexical group, not six homographs crowding out the
            // next word. The initial dictionary alternative is not a sense rank.
            const target = candidatesOf(token)[0]?.item;
            if (target && candidates.size < 6 && !candidates.has(target))
                candidates.set(target, { sourceForm: token.displayText ?? token.text, context: displayedText(cue.cue.text, cue.tokens), alternatives: candidatesOf(token),
                    sourceAnchor: cueAnchor(source, cue.cue, token, Math.max(0, cue.cue.startMs - source.subtitleOffsetMs)) });
        }
    }
    const targets = [...candidates.keys()];
    const targetKey = JSON.stringify(targets);
    function publish(next: readonly NearbyWord[]) {
        history.current = next;
        setWords(next);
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
        const retained = history.current.filter(nearby => nearby.expiresAt > now);
        const retrying = reload !== consumedReload.current;
        consumedReload.current = reload;
        const missing = targets.flatMap(id => {
            const word = candidates.get(id)?.alternatives[0];
            // The same item in another form of the word has another meaning.
            return !word || !retrying && retained.some(nearby => nearby.id === id && sameForm(nearby.alternatives[0], word)) ? [] : word;
        });
        function present(items: readonly DictionaryResult[]) {
            const current = targets.flatMap(id => {
                const source = candidates.get(id);
                const result = items.find(item => (item.state === 'available' ? item.summary.itemId : item.itemId) === id)
                    ?? retained.find(nearby => nearby.id === id)?.result;
                return source && result ? [{ id, ...source, result, expiresAt: Date.now() + 30000 }] : [];
            });
            publish([...current, ...retained.filter(nearby => !targets.includes(nearby.id))].slice(0, 6));
        }
        if (!missing.length) present([]);
        else {
            setPending(true);
            void client.inspectItems(batch.sourceId, batch.subtitleRevision, batch.packageRevision, missing)
                .then(value => { if (latest.current === wanted) present(value.items); })
                .catch((cause: unknown) => {
                    if (latest.current === wanted) setError(failure(cause, text('watch.meaningsLost')));
                }).finally(() => { if (latest.current === wanted) setPending(false); });
        }
    }, [client, ready, wanted, asked]);
    useEffect(() => {
        if (!words.length) return;
        const timer = setTimeout(() => publish(history.current.filter(nearby => nearby.expiresAt > Date.now())),
            Math.max(0, Math.min(...words.map(nearby => nearby.expiresAt)) - Date.now()));
        return () => clearTimeout(timer);
    }, [words]);
    const fitting = previewHeight ? Math.max(1, Math.floor((room - gap) / (previewHeight + gap))) : words.length;
    const shown = words.slice(0, fitting);
    const shownKey = JSON.stringify(shown.flatMap(nearby => nearby.result.state === 'available' ? [nearby.id] : []));
    useEffect(() => { onShown(new Set(JSON.parse(shownKey) as string[])); }, [shownKey, onShown]);
    useEffect(() => () => onShown(new Set()), [onShown]);
    const sourceIdentity = JSON.stringify([batch.sourceId, batch.subtitleRevision, batch.packageRevision]);
    const current = useRef<string | null>(sourceIdentity); current.current = sourceIdentity;
    useEffect(() => () => { current.current = null; }, []);
    async function inspect(nearby: NearbyWord, anchor: InspectedWord['anchor']) {
        const captured = nearby.sourceAnchor;
        const locator = captured.locator;
        if (locator.kind !== 'video') return;
        const cueIndex = locator.cueIndex;
        if (cueIndex === null || locator.subtitleRevision === null) return;
        try {
            const position = await client.cuePosition(captured.sourceId, locator.subtitleRevision, cueIndex);
            if (current.current !== sourceIdentity) return;
            onInspect({ sourceForm: nearby.sourceForm, context: nearby.context, words: nearby.alternatives,
                ...around({ sound: nearby.result.state === 'available' && !!nearby.result.summary.sound, meaning: true }),
                initialItemId: nearby.id, packageRevision: batch.packageRevision, anchor,
                sourceAnchor: { ...captured, locator: { ...locator, positionMs: position } } });
        } catch (cause) { if (current.current === sourceIdentity) setError(failure(cause, text('watch.wordNotOpened'))); }
    }
    // An open translator always says what it is doing, so an empty line never looks like a broken one.
    const waiting = pending || asked !== wanted;
    const empty = !words.length && !waiting && !error;
    return <MediaOverlay testID="nearby-words" variant="words"
        closeLabel={text('watch.hideTranslator')} onClose={onClose}>
        <View style={styles.column}>
            {empty ? <Surface role="popover" style={styles.feedback}><Text variant="caption" accessibilityLiveRegion="polite">
                {visible.size ? text('watch.noWordsInLine') : text('watch.noLine')}</Text></Surface> : null}
            {shown.map(nearby => nearby.result.state === 'available' ?
                <View key={nearby.id} onLayout={event => setPreviewHeight(event.nativeEvent.layout.height)}>
                    <WordPreview meaning={meaningLine(nearby.result.summary.meaning)}
                        focusFallback={focusFallback}
                        reading={nearby.result.summary.sound ?? nearby.result.summary.title}
                        onActivate={anchor => void inspect(nearby, anchor)} />
                </View> :
                <Surface role="popover" key={nearby.id} style={styles.feedback}>
                    <NoEntry word={nearby.sourceForm} why={nearby.result.failure} onRetry={() => setReload(value => value + 1)} />
                </Surface>)}
            {waiting && !words.length && !error ? <Surface role="popover" style={styles.feedback}>
                <Text variant="caption" accessibilityLiveRegion="polite">{text('watch.lookingUp')}</Text></Surface> : null}
            {error ? <Surface role="popover" style={styles.feedback}><FailureNotice message={error.message} detail={error.detail}>
                {isFinal(error) ? null : <Button label={text('action.retry')} accessibilityLabel={text('watch.retryLookUp')} size="compact" variant="secondary" onPress={() => setReload(value => value + 1)} />}</FailureNotice></Surface> : null}
        </View>
    </MediaOverlay>;
}

const gap = 10;
const styles = StyleSheet.create(theme => ({
    column: { alignSelf: 'flex-start', width: 300 + 2 * gap, maxWidth: '100%', gap, padding: gap },
    feedback: { padding: theme.spacing.small },
}));
