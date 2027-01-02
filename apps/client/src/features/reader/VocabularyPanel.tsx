import { isFinal } from '../failure';
import { isKnown } from '@mlearn/ui/word-color';
import { useMemo, useRef, useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { useRouter } from 'expo-router';
import type { Candidate, DocumentAnalysisBatch, DocumentRecord, OcrPage, SourceAnchor } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import type { TextAnchor } from '@mlearn/ui/inline-word';
import type { InspectedWord } from '../inspector';
import { CaptureList, tileHelp, emptyMaterial, useCandidateMeanings, useSourcePractice, type TextCandidate } from '../material';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { documentAnchor } from './documentFlow';
import { imageAnalysisWindow, imageAnchor, imageContext } from './imageFlow';
import type { ImageReaderPage } from './useImageReader';
import { candidatesOf } from '@mlearn/runtime-client';

export type VocabularyWord = {
    readonly candidate: TextCandidate;
    readonly found: readonly Candidate[];
    readonly packageRevision: string;
    readonly lexical: boolean;
};
type Filter = 'all' | 'dictionary' | 'hovered';
const pageSize = 128;

export function documentWords(source: DocumentRecord, batch: DocumentAnalysisBatch | null): VocabularyWord[] {
    if (!batch || batch.packageId !== source.packageId || batch.packageVersion !== source.packageVersion) return [];
    const seen = new Set<string>();
    const words: VocabularyWord[] = [];
    for (const block of batch.blocks) for (const token of block.tokens) {
        const word = candidatesOf(token)[0];
        const itemId = word?.item;
        if (!itemId || token.notStudied || seen.has(itemId)) continue;
        seen.add(itemId);
        const status = batch.annotations.find(item => item.resource === block.resource && item.blockId === block.blockId
            && item.tokenStart === token.start)?.status ?? 'untracked';
        words.push({ found: candidatesOf(token), packageRevision: batch.packageRevision, lexical: token.nearbyMeaning !== false,
            candidate: { key: itemId, word, knowledgeStatus: status, presentation: token.presentation, surface: token.text,
                content: { ...emptyMaterial(source.packageId), itemId, phrase: token.displayText ?? token.text, packageRevision: batch.packageRevision,
                    context: block.text, source: documentAnchor(source, block, token) } } });
    }
    return words;
}

export function imageWords(source: DocumentRecord, pages: readonly ImageReaderPage[]): VocabularyWord[] {
    const seen = new Set<string>();
    const words: VocabularyWord[] = [];
    for (const item of pages) {
        if (!item.page || !item.batch || item.batch.packageId !== source.packageId
            || item.batch.packageVersion !== source.packageVersion) continue;
        for (const analyzed of item.batch.regions) {
            const region = item.page.regions.find(value => value.id === analyzed.regionId);
            if (!region || region.readingOf) continue;
            for (const token of analyzed.tokens) {
                const word = candidatesOf(token)[0];
                const itemId = word?.item;
                if (!itemId || token.notStudied || seen.has(itemId)) continue;
                seen.add(itemId);
                const status = item.batch.annotations.find(annotation => annotation.regionId === region.id
                    && annotation.tokenStart === token.start)?.status ?? 'pending';
                words.push({ found: candidatesOf(token), packageRevision: item.batch.packageRevision, lexical: token.nearbyMeaning !== false,
                    candidate: { key: itemId, word, knowledgeStatus: status, presentation: token.presentation, surface: token.text,
                        content: { ...emptyMaterial(source.packageId), itemId, phrase: token.displayText ?? token.text,
                            packageRevision: item.batch.packageRevision, context: imageContext(item.page, region),
                            source: imageAnchor(source, item.page, item.descriptor.pageIndex, region, token) } } });
            }
        }
    }
    return words;
}

/** The Reader's right-hand Vocabulary region. Filtering and ordering are view
 * state; capture, exclusion and Practice use the shared Material owners.
 */
export function VocabularyPanel({ client, source, words, ready, hovered, status, languageRecovery, pages, onAnalyze, onInspect, onLocate, onClose }: {
    readonly client: RuntimeClient;
    readonly source: DocumentRecord;
    readonly words: readonly VocabularyWord[];
    /** False while the Reader is opening or analysing: dictionary reads share that native guest and would be refused. */
    readonly ready: boolean;
    readonly hovered: ReadonlySet<string>;
    readonly status: Said | null;
    readonly languageRecovery?: ReactNode;
    readonly pages?: readonly ImageReaderPage[];
    readonly onAnalyze?: (page: OcrPage, offset: number) => Promise<void>;
    readonly onInspect: (inspection: InspectedWord) => void;
    readonly onLocate: (anchor: SourceAnchor) => void;
    readonly onClose: () => void;
}) {
    const router = useRouter();
    const [filter, setFilter] = useState<Filter>('all');
    const [order, setOrder] = useState<'reading' | 'unknown'>('reading');
    const [offset, setOffset] = useState(0);
    const close = useRef<View>(null);
    const filtered = useMemo(() => {
        const selected = words.filter(word => filter === 'all' ? true : filter === 'dictionary' ? word.lexical
            : word.found.some(found => hovered.has(found.item)));
        return order === 'unknown'
            ? [...selected].sort((a, b) => Number(isKnown(a.candidate.knowledgeStatus)) - Number(isKnown(b.candidate.knowledgeStatus)))
            : selected;
    }, [words, filter, order, hovered]);
    const first = offset < filtered.length ? offset : 0;
    const visible = filtered.slice(first, first + pageSize);
    const visibleKeys = useRef(new Set<string>());
    visibleKeys.current = new Set(visible.map(word => word.candidate.key));
    const scope = JSON.stringify([source.id, source.contentRevision, source.packageId, source.packageVersion]);
    // One package revision analyzed this view; its entries supply each word's nearby meaning.
    const packageRevision = visible[0]?.packageRevision ?? null;
    const meanings = useCandidateMeanings(packageRevision && ready ? words => client.itemSummaries(source.packageId, packageRevision, words) : null,
        JSON.stringify([source.packageId, packageRevision]), visible.map(word => word.candidate));
    const candidates = visible.map(word => meanings.resolve(word.candidate) ?? word.candidate);
    const practice = useSourcePractice(client, candidates, scope, sessionId => {
        router.push({ pathname: '../review', params: { sessionId } });
    });
    const more = (pages ?? []).filter(item => item.page && imageAnalysisWindow(item.page, item.analysisOffset).next !== null);
    // The title and its count belong to the same top band as the list controls (golden Reader).
    const header = <View style={styles.controls}>
        <View style={styles.heading}>
            <View style={styles.title}>
                <Text variant="groupTitle" accessibilityRole="header">{text('reader.vocabulary')}</Text>
                {words.length ? <Text variant="caption" muted>{text('reader.words', { count: filtered.length })}</Text> : null}
            </View>
            <Button ref={close} label={text('reader.closeVocabulary')} icon="close" iconOnly variant="quiet" size="compact" onPress={onClose} />
        </View>
        <Row wrap={false}>
            <Button label={practice.retry ? text('practice.retry') : text('practice.start')} variant="primary" size="compact"
                busy={practice.pending} disabled={!visible.length && !practice.retry} onPress={() => void practice.start()} />
        </Row>
        {practice.error ? <Text variant="caption" accessibilityRole="alert">{text('practice.didNotStart')}</Text> : null}
        {meanings.error ? <FailureNotice message={meanings.error.message} detail={meanings.error.detail}>
            {isFinal(meanings.error) ? null : <Button label={text('action.retry')} accessibilityLabel={text('reader.retryEntries')} variant="secondary" size="compact" onPress={meanings.retry} />}
        </FailureNotice> : null}
        <View style={styles.order}><Select label={text('reader.wordOrder')} size="compact" value={order}
            options={[{ value: 'reading', label: text('reader.inReadingOrder') }, { value: 'unknown', label: text('reader.unknownFirst') }]}
            onValueChange={value => { setOrder(value === 'unknown' ? 'unknown' : 'reading'); setOffset(0); }} /></View>
        <View accessibilityRole="radiogroup" accessibilityLabel={useTexts()(text('reader.wordsShown'))}><Row>
            {([['all', text('reader.allWords')], ['dictionary', text('reader.dictionaryOnly')], ['hovered', text('reader.hoveredWords')]] as const).map(([value, label]) =>
                <Button key={value} label={label} variant="pill" tone={filter === value ? 'info' : 'neutral'} size="compact"
                    accessibilityRole="radio" accessibilityState={{ checked: filter === value }}
                    onPress={() => { setFilter(value); setOffset(0); }} />)}
        </Row></View>
        {more.map(item => <Button key={item.descriptor.resourceId} label={text('reader.moreOnPage', { page: item.descriptor.pageIndex + 1 })}
            variant="quiet" size="compact" disabled={item.analyzing} onPress={() => {
                const next = item.page ? imageAnalysisWindow(item.page, item.analysisOffset).next : null;
                if (item.page && next !== null) void onAnalyze?.(item.page, next);
            }} />)}
    </View>;
    return <View style={styles.panel} testID="reader-side-panel">
        <CaptureList client={client} candidates={candidates} presentation="tiles" header={header}
            onInspect={(candidate, anchor: TextAnchor) => {
                const word = visible.find(value => value.candidate.key === candidate.key);
                const sourceAnchor = candidate.content.source;
                if (!word || !sourceAnchor) return;
                onInspect({ ...tileHelp(candidate), sourceForm: candidate.content.phrase, context: candidate.content.context,
                    words: word.found, packageRevision: word.packageRevision, sourceAnchor, showContext: true,
                    anchor: { ...anchor, restoreFocus: () => {
                        if (visibleKeys.current.has(candidate.key)) anchor.restoreFocus();
                        else close.current?.focus();
                    } } });
            }}
            onLocate={candidate => { if (candidate.content.source) onLocate(candidate.content.source); }}
            onOpenMaterial={id => router.push({ pathname: '../materials', params: { id, sourceId: source.id } })} />
        {!visible.length ? <Text muted accessibilityLiveRegion="polite">
            {status ?? (filter === 'hovered' ? text('reader.hoveredHelp') : text('knowledge.empty'))}
        </Text> : null}
        {languageRecovery}
        {filtered.length > pageSize ? <Row>
            <Button label={text('reader.previousWords')} variant="secondary" size="compact" disabled={first === 0}
                onPress={() => setOffset(Math.max(0, first - pageSize))} />
            <Button label={text('reader.moreWords')} variant="secondary" size="compact" disabled={first + visible.length >= filtered.length}
                onPress={() => setOffset(first + pageSize)} />
        </Row> : null}
    </View>;
}

const styles = StyleSheet.create(theme => ({
    panel: { gap: theme.spacing.compact },
    heading: { flexDirection: 'row', alignItems: 'flex-start', alignSelf: 'stretch', gap: theme.spacing.small },
    title: { flex: 1, minWidth: 0, gap: theme.spacing.tiny },
    controls: { gap: theme.spacing.compact, alignItems: 'flex-start' },
    order: { minWidth: 160 },
}));
