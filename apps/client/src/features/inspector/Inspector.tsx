import { useState, useEffect, useLayoutEffect, useRef, type ComponentProps } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { ContextPanel } from '@mlearn/ui/context-panel';
import type { TextAnchor } from '@mlearn/ui/inline-word';
import { Text } from '@mlearn/ui/text';
import { Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Badge } from '@mlearn/ui/badge';
import { BulletList } from '@mlearn/ui/bullet-list';
import { Dialog } from '@mlearn/ui/dialog';
import { Menu } from '@mlearn/ui/menu';
import { useRouter } from 'expo-router';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import type { Description, Candidate, Meaning, ReviewCommand, SourceAnchor, Tap, TapKind, KnownItem, MetItem } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text, type Said } from '@mlearn/texts';
import { ExampleSentence, LanguageScope, Pronunciation, WritingNotice, meaningLine, useLanguageLook } from '../linguistic';
import { useDrawnWriting } from '@mlearn/ui/writing';
import type { Help, OpenedAt } from '../meeting';
import { CaptureList, SavedPanel, MaterialEditor, UnavailableSave, emptyMaterial, samePlace, type SavedPlace } from '../material';
import { ExplanationPanel, SourceActions, useExplanation } from '../explanation';
import { meaning, metItem, title } from './word';
import { Alternatives } from './Alternatives';
import { KnowledgeEvidence } from './KnowledgeEvidence';
import { StateLabel } from './StateLabel';
import { RelatedDetails } from './RelatedDetails';
import { PronunciationPlayback } from './PronunciationPlayback';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, isFinal, type Failure } from '../failure';
import { divider } from '@mlearn/ui/surface';
export type Inspection = {
    sourceForm: string;
    context: string;
    /** What the word can be, each with the form and sound that were met. */
    words: readonly Candidate[];
    anchor: TextAnchor;
    sourceAnchor: SourceAnchor | null;
    packageRevision?: string;
    initialItemId?: string;
    showContext?: boolean;
    onChanged?: () => Promise<void>;
    /** Where it was opened and what stood around it there, read when the learner says something about it. */
    openedAt: () => OpenedAt;
};
/** A word a screen wants to open, with the help it is drawn with there. */
export type InspectedWord = Omit<Inspection, 'openedAt'> & Help;
type InspectorProps = {
    inspection: Inspection;
    packageId: string;
    client: RuntimeClient;
    onChanged: () => Promise<void>;
    onClose: () => void;
    onBeforeNavigate?: () => Promise<void>;
    /** The explanation took this panel's place, beside a source that stays in use, or gave it back. */
    onExplaining?: (explaining: boolean) => void;
    readOnlySourceReason?: Said;
    /** The text provider was set up from here. */
    onProviderChanged?: () => void;
};
const knowledgeUnread = text('knowledge.lost');

export function Inspector(props: InspectorProps) {
    const { inspection, packageId } = props;
    if (!inspection.words.length) return <LanguageScope packageId={packageId}><UnlistedWord inspection={inspection} onClose={props.onClose} /></LanguageScope>;
    // Source/package replacement ends the navigation and pending request lifetime,
    // including callers that do not key Inspector themselves.
    return <LanguageScope packageId={packageId}><InspectorSession key={JSON.stringify([packageId, inspection.packageRevision,
        inspection.sourceAnchor, inspection.sourceForm, inspection.context, inspection.words,
        inspection.initialItemId])} {...props} /></LanguageScope>;
}
/** A word that the dictionary does not have. There is nothing to say about it, to save or to ask. */
function UnlistedWord({ inspection, onClose }: Pick<InspectorProps, 'inspection' | 'onClose'>) {
    return <ContextPanel headerAction={null} title={inspection.sourceForm} anchor={inspection.anchor} onClose={onClose} sourceContext={inspection.context} alwaysShowContext={inspection.showContext}
        opaque={inspection.sourceAnchor?.locator.kind === 'image'}>
        <Text selectable variant="inspectionBody" testID="inspector-no-entry">{text('failure.noEntry')}</Text>
    </ContextPanel>;
}
function InspectorSession({ inspection, packageId, client, onChanged, onClose, onBeforeNavigate, onExplaining, readOnlySourceReason, onProviderChanged }: InspectorProps) {
    const router = useRouter();
    const host = useRuntime();
    const explanation = useExplanation({ client, source: inspection.sourceAnchor });
    const explaining = useRef(onExplaining);
    explaining.current = onExplaining;
    useEffect(() => {
        if (!explanation.open) return;
        explaining.current?.(true);
        return () => explaining.current?.(false);
    }, [explanation.open]);
    const [selectedSense, setSelectedSense] = useState<Meaning | null>(null);
    const [captureOpen, setCaptureOpen] = useState(false);
    const [captureRefresh, setCaptureRefresh] = useState(0);
    const [index, setIndex] = useState(() => Math.max(0, inspection.words.findIndex(word => word.item === inspection.initialItemId)));
    const [history, setHistory] = useState<string[]>([]);
    const linked = history.at(-1);
    const met: Pick<MetItem, 'item' | 'seen' | 'hints'> = linked ? { item: linked, seen: [] } : inspection.words[index];
    const itemId = met.item;
    const query = metItem(packageId, inspection.packageRevision, met);
    const [showRelated, setShowRelated] = useState(false);
    const [showDetails, setShowDetails] = useState(false);
    const relatedTrigger = useRef<View>(null);
    const returnTrigger = useRef<View>(null);
    const alternativesTrigger = useRef<View>(null);
    // The control that opened another entry keeps the focus once that entry is there.
    const navigationFocus = useRef<'related' | 'alternatives' | null>(null);
    const [result, setResult] = useState<KnownItem | null>(null);
    const entry = result?.item ?? null;
    const scope = useRef<object | null>(null);
    const openingMaterial = useRef<object | null>(null);
    const startingPractice = useRef<object | null>(null);
    const [practiceRetry, setPracticeRetry] = useState<{
        readonly ability: string; readonly command: ReviewCommand;
    } | null>(null);
    const [practiceError, setPracticeError] = useState<Failure | null>(null);
    const [materialError, setMaterialError] = useState<Failure | null>(null);
    const [error, setError] = useState<Failure | null>(null);
    const [busy, setBusy] = useState(false);
    const [retry, setRetry] = useState<Tap | null>(null);
    const [lookupVersion, setLookupVersion] = useState(0);
    const [expandedAbility, setExpandedAbility] = useState<string | null>(null);
    // The abilities a word can have, in the package's order: the first one colours words in text.
    const [language, setLanguage] = useState<Description | null | undefined>(undefined);
    const [languageVersion, setLanguageVersion] = useState(0);
    useEffect(() => {
        let live = true;
        setLanguage(undefined);
        client.describeLanguage(packageId).then(value => { if (live) setLanguage(value); },
            () => { if (live) setLanguage(null); });
        return () => { live = false; };
    }, [client, packageId, languageVersion]);
    const [evidenceAbility, setEvidenceAbility] = useState<string | null>(null);
    const evidenceTrigger = useRef<View>(null);
    const knowledgeTrigger = useRef<View>(null);
    const [showSource, setShowSource] = useState(false);
    const [showAlternatives, setShowAlternatives] = useState(false);
    const [showPronunciation, setShowPronunciation] = useState(false);
    const [savedPlace, setSavedPlace] = useState<SavedPlace | null>(null);
    const savedOpener = useRef<View | null>(null);
    useLayoutEffect(() => {
        if (!entry || !navigationFocus.current) return;
        const from = navigationFocus.current;
        navigationFocus.current = null;
        if (from === 'alternatives') alternativesTrigger.current?.focus();
        else if (history.length) returnTrigger.current?.focus();
        else relatedTrigger.current?.focus();
    }, [entry, history.length]);
    useLayoutEffect(() => {
        if (!entry || process.env.EXPO_PUBLIC_MLEARN_METRICS !== '1') return;
        const frame = requestAnimationFrame(() => {
            console.info(`annotation-ui phase=inspect_commit timestamp_ms=${Date.now()}`);
        });
        return () => cancelAnimationFrame(frame);
    }, [entry]);
    useEffect(() => {
        let active = true;
        const owner = {};
        scope.current = owner;
        setMaterialError(null);
        setPracticeError(null);
        setPracticeRetry(null);
        setError(null);
        setResult(null);
        setBusy(false);
        setRetry(null);
        setExpandedAbility(null);
        setEvidenceAbility(null);
        setShowSource(false);
        setShowPronunciation(false);
        setSelectedSense(null);
        setCaptureOpen(false);
        setSavedPlace(null);
        client.lookUp(query).then(value => {
            if (active && scope.current === owner)
                setResult(value);
        }).catch(e => {
            if (active && scope.current === owner)
                setError(failure(e, text('inspector.notLookedUp')));
        });
        return () => { active = false; if (scope.current === owner) scope.current = null; };
    }, [client, packageId, inspection.packageRevision, itemId, lookupVersion]);
    function navigate(targets: string[]) {
        // Invalidate the previous lookup/claim before React runs effect cleanup.
        scope.current = null;
        setMaterialError(null);
        setPracticeError(null);
        setPracticeRetry(null);
        setResult(null);
        setError(null);
        setRetry(null);
        setExpandedAbility(null);
        setEvidenceAbility(null);
        setSelectedSense(null);
        setCaptureOpen(false);
        setSavedPlace(null);
        navigationFocus.current = 'related';
        setHistory(targets);
    }
    function close() {
        scope.current = null;
        onClose();
    }
    async function openMaterial(id: string) {
        const owner = scope.current;
        if (!owner || busy || openingMaterial.current === owner) return;
        openingMaterial.current = owner;
        setBusy(true);
        setMaterialError(null);
        try {
            await onBeforeNavigate?.();
            if (scope.current !== owner) return;
            close();
            if (inspection.sourceAnchor) {
                router.dismissTo({ pathname: '/materials', params: { id, sourceId: inspection.sourceAnchor.sourceId } });
            } else {
                router.navigate({ pathname: '/materials', params: { id } });
            }
        } catch (cause) {
            if (scope.current === owner) setMaterialError(failure(cause, text('material.notOpened')));
        } finally {
            if (openingMaterial.current === owner) openingMaterial.current = null;
            if (scope.current === owner) setBusy(false);
        }
    }
    async function openVoiceSettings() {
        const owner = scope.current;
        if (!owner || busy) return;
        try {
            await onBeforeNavigate?.();
            if (scope.current !== owner) return;
            close();
            router.navigate({ pathname: '/settings', params: { section: 'voice' } });
        } catch (cause) {
            if (scope.current === owner) setMaterialError(failure(cause, text('settings.notOpened')));
        }
    }
    async function practice(ability: string, prepared?: ReviewCommand) {
        const owner = scope.current;
        if (!owner || !result || !entry || busy || startingPractice.current === owner) return;
        const command = prepared ?? client.prepareReviewStart({
            kind: 'item_practice', scaffolds: ['inspector'], items: [{
                packageId, packageRevision: result.packageRevision, itemId: entry.item,
                abilities: [ability],
                source: inspection.words.some(word => word.item === entry.item) ? inspection.sourceAnchor : null,
            }],
        });
        startingPractice.current = owner;
        setBusy(true);
        setPracticeError(null);
        try {
            const committed = await client.review(command);
            if (scope.current !== owner) return;
            await onBeforeNavigate?.();
            if (scope.current !== owner) return;
            setPracticeRetry(null);
            close();
            router.navigate({ pathname: '/review', params: { sessionId: committed.session.id } });
        } catch (cause) {
            if (scope.current === owner) {
                setPracticeRetry({ ability, command });
                setPracticeError(failure(cause, text('practice.didNotStart')));
                setEvidenceAbility(null);
                setExpandedAbility(ability);
            }
        } finally {
            if (startingPractice.current === owner) startingPractice.current = null;
            if (scope.current === owner) setBusy(false);
        }
    }
    function inspectRelated(nextItemId: string) {
        if (busy || nextItemId === itemId) return;
        // Root is retained separately, so Return survives history eviction.
        navigate(nextItemId === inspection.words[index].item
            ? [] : [...history, nextItemId].slice(-16));
    }
    const { writing: drawn } = useDrawnWriting(useLanguageLook(packageId).writing);
    const say = (link: string, said: TapKind) => void commit(client.prepareTap(query, link, said, {
        ...inspection.openedAt(), cue: [{ ch: 'text', v: inspection.sourceForm, ...(drawn ? { writing: drawn } : {}) }] }));
    async function commit(change: Tap) {
        const owner = scope.current;
        setBusy(true);
        setError(null);
        try {
            const saved = await client.tap(change);
            // The claim is saved even when the panel was closed or navigated meanwhile, so the source always learns it;
            // only this panel's own state belongs to the scope that started the claim.
            if (owner && scope.current === owner) setRetry(null);
            await onChanged();
            if (!owner || scope.current !== owner) return;
            setResult(saved);
        }
        catch (e) {
            if (owner && scope.current === owner) {
                setError(failure(e, text('claim.notSaved')));
                setRetry(change);
            }
        }
        finally {
            if (owner && scope.current === owner) setBusy(false);
        }
    }
    // What is known, said and explained here is about the chosen meaning. Until one is chosen, it is about the word as it was met.
    const chosen = entry?.senses?.findIndex(sense => sense.dot === selectedSense?.dot) ?? -1;
    const meant = (chosen < 0 ? entry?.main : result?.meant[chosen]) ?? {};
    const first = (language?.abilities ?? []).find(ability => entry?.main[ability.id]);
    const abilities = (language?.abilities ?? []).filter(ability => meant[ability.id]);
    const activeAbility = abilities.find(ability => ability.id === expandedAbility);
    const linkOf = (ability: string | undefined) => ability ? meant[ability] : undefined;
    const stateOf = (link: string | undefined) => result?.states.find(value => value.link === link)?.state ?? 'untracked';
    const activeLink = linkOf(activeAbility?.id);
    const activeState = stateOf(activeLink);
    // What the learner said about a link. An answer can lead to the same state, but there is nothing in it to take back.
    const saidOf = (link: string | undefined) => link && result?.said.includes(link) ? stateOf(link) : undefined;
    const activeSaid = saidOf(activeLink);
    // The state below it is about this one.
    const shownMeaning = selectedSense?.texts ?? (entry ? meaning(entry) : []);
    // With a single meaning there is nothing to choose, so a capture keeps that whole sense.
    const capturedSense = selectedSense ?? (entry?.senses?.length === 1 ? entry.senses[0] ?? null : null);
    const materialContent = entry && result ? {
        ...emptyMaterial(packageId), itemId: entry.item, packageRevision: result.packageRevision,
        sense: capturedSense, phrase: history.length ? title(entry) : inspection.sourceForm, sound: result.sounds.reading ?? '',
        meaning: meaningLine(capturedSense?.texts ?? meaning(entry)),
        context: inspection.context, source: inspection.sourceAnchor,
    } : null;
    // The state label reports the link behind the word's colour in text.
    const wordLink = linkOf(first?.id);
    const languageFailed = !!entry && language === null;
    const unavailable = !!result && !!language && !wordLink;
    // Claims return focus to whichever control opened them: the Known action or the More menu.
    const claimsOpener = useRef<View | null>(null);
    const openClaims = (opener: View | null) => {
        claimsOpener.current = opener;
        setSavedPlace(null);
        setEvidenceAbility(null);
        setExpandedAbility(value => value ?? practiceRetry?.ability
            ?? abilities[0]?.id ?? null);
    };
    const closeClaims = () => {
        setExpandedAbility(null);
        (claimsOpener.current ?? knowledgeTrigger.current)?.focus();
    };
    // One panel rises from the footer at a time: the claims, or what is saved of the word.
    const closeSaved = () => { setSavedPlace(null); savedOpener.current?.focus(); };
    const toggleSaved = (next: SavedPlace, opener: View | null) => {
        savedOpener.current = opener ?? moreTrigger.current;
        setExpandedAbility(null);
        setSavedPlace(shown => samePlace(shown, next) ? null : next);
    };
    const chooseAlternative = (next: number) => {
        navigationFocus.current = 'alternatives';
        setShowAlternatives(false);
        setIndex(next);
    };
    const narrow = useWindowDimensions().width < 720;
    // Save is the one primary action; every rarer action shares this menu, and dialogs it opens return focus to it.
    const moreTrigger = useRef<View>(null);
    const moreMenu = (captureActions: ComponentProps<typeof Menu>['actions'] = []) => {
        const actions = [...captureActions,
            ...(entry ? [{ id: 'adjust-knowledge', label: text('claim.adjust'),
                disabled: busy || !wordLink,
                onPress: () => openClaims(moreTrigger.current) }] : []),
            ...(materialContent && !readOnlySourceReason ? [{
                id: 'edit-before-capture', label: text('material.editBefore'), disabled: busy, onPress: () => setCaptureOpen(true),
            }] : []),
            ...(entry ? [{ id: 'dictionary-source', label: text('inspector.source'), current: showSource,
                onPress: () => setShowSource(value => !value) }] : [])];
        return inspection.sourceAnchor ? <SourceActions client={client} source={inspection.sourceAnchor} explanation={explanation} compact
            disabled={busy} explanationDisabledReason={readOnlySourceReason} onReturnToSource={close}
            onOpenMaterial={id => void openMaterial(id)} menuTrigger={moreTrigger} menuActions={actions} onProviderChanged={onProviderChanged} />
            : <Menu ref={moreTrigger} label={text('action.moreActions')} icon="more" variant="quiet" disabled={busy} actions={actions} />;
    };
    // Known is an action, never the word's state, so it looks the same whether the word is known or not. Once that is
    // said, a press takes it back; only the hint and assistive technology tell. The label above alone shows the state.
    const claimedKnown = saidOf(wordLink) === 'known';
    const lookupReason = entry ? undefined : error?.message ?? text('inspector.loading');
    const knowledgeControl = <Button ref={knowledgeTrigger} variant="pill" tone="positive" size={narrow ? 'compact' : 'default'}
        label={text('claim.known')} icon="arrowRight" accessibilityState={{ selected: claimedKnown }}
        tooltip={claimedKnown && !busy ? text('claim.takesBack', { ability: first?.label ?? '' }) : undefined}
        accessibilityHint={lookupReason ?? (languageFailed ? knowledgeUnread : unavailable ? text('claim.unavailable') : claimedKnown ? text('claim.takesBack', { ability: first?.label ?? '' }) : text('claim.marksKnown', { ability: first?.label ?? '' }))}
        disabled={busy || !wordLink}
        onPress={() => { if (wordLink) say(wordLink, claimedKnown ? 'withdraw' : 'known'); }} />;
    if (explanation.open && inspection.sourceAnchor) return <ExplanationPanel client={client} explanation={explanation}
        source={inspection.sourceAnchor} anchor={inspection.anchor} handsOver={() => true} />;
    return (
        <ContextPanel handsOver={explanation.isOpen} title={entry ? title(entry) : inspection.sourceForm} anchor={inspection.anchor} onClose={close} sourceContext={inspection.context} alwaysShowContext={inspection.showContext} expanded={showDetails} fromTop={showDetails}
            headerAction={<Button label={text('inspector.open')} variant="quiet" size="compact" disabled={!entry} accessibilityHint={lookupReason}
                accessibilityState={{ expanded: showDetails }} onPress={() => setShowDetails(value => !value)} />}
            opaque={!inspection.sourceAnchor || inspection.sourceAnchor.locator.kind === 'image'}
            onPopoverClose={savedPlace ? closeSaved : closeClaims} popoverAnchor={savedPlace ? savedOpener.current : null}
            popover={savedPlace ? <SavedPanel client={client} place={savedPlace} disabled={busy} onOpen={id => void openMaterial(id)} /> : entry && activeAbility && activeLink ? <View style={styles.adjustment}>
                    {busy && startingPractice.current === scope.current ? <>
                        <Text>{text('practice.ability', { ability: activeAbility.label })}</Text>
                        <Text variant="caption" accessibilityLiveRegion="polite">{text('practice.starting')}</Text>
                    </> : practiceRetry?.ability === activeAbility.id ? <>
                        <Text>{text('practice.ability', { ability: activeAbility.label })}</Text>
                        {practiceError ? <FailureNotice message={practiceError.message} detail={practiceError.detail} /> : null}
                        <Row>
                            <Button label={text('practice.retry')} variant="secondary" size="compact" disabled={busy}
                                onPress={() => void practice(practiceRetry.ability, practiceRetry.command)} />
                            <Button label={text('practice.dismissRetry')} variant="secondary" size="compact" disabled={busy}
                                onPress={() => { setPracticeRetry(null); setPracticeError(null); }} />
                        </Row>
                    </> : <>
                    <View style={styles.pills}>
                        {abilities.map(cap => <Button key={cap.id} size="compact" variant="secondary"
                            label={cap.label} disabled={busy || practiceRetry !== null}
                            accessibilityState={{ selected: expandedAbility === cap.id }}
                            onPress={() => setExpandedAbility(cap.id)} />)}
                        <Button label={text('claim.close')} icon="close" iconOnly size="compact" variant="quiet"
                            onPress={closeClaims} />
                    </View>
                    <Row><Text>{activeAbility.label}</Text>{result && activeLink ? <StateLabel key={activeLink} client={client} word={result} link={activeLink} state={activeState} /> : null}</Row>
                    <Row>
                        <Button size="compact" label={text('claim.known')} icon="arrowRight" accessibilityLabel={text('claim.knownAbility', { ability: activeAbility.label })}
                            variant="pill" tone="positive" disabled={busy}
                            accessibilityState={{ selected: activeSaid === 'known' }}
                            onPress={() => say(activeLink, 'known')} />
                        <Button size="compact" label={text('claim.unknown')} icon="arrowRight" accessibilityLabel={text('claim.unknownAbility', { ability: activeAbility.label })}
                            variant="pill" tone="negative" disabled={busy}
                            accessibilityState={{ selected: activeSaid === 'unknown' }}
                            onPress={() => say(activeLink, 'unknown')} />
                        <Button size="compact" label={text('claim.withdraw')} accessibilityLabel={text('claim.withdrawAbility', { ability: activeAbility.label })}
                            accessibilityHint={activeSaid ? undefined : text('claim.none')}
                            variant="secondary" disabled={busy || !activeSaid}
                            onPress={() => say(activeLink, 'withdraw')} />
                    </Row>
                    <Row>
                        <Button ref={evidenceTrigger} label={text('evidence.open')} variant="secondary" size="compact" disabled={busy}
                            onPress={() => { setEvidenceAbility(activeAbility.id); setExpandedAbility(null); }} />
                        {!readOnlySourceReason ?
                        <Button label={text('practice.ability', { ability: activeAbility.label })} variant="secondary" size="compact"
                            disabled={busy}
                            onPress={() => void practice(activeAbility.id)} /> : null}
                    </Row>
                    {error && retry?.link === activeLink ? <>
                        <FailureNotice message={error.message} detail={error.detail}>
                            <Button size="compact" variant="secondary" label={text('claim.retry')} disabled={busy} onPress={() => void commit(retry)} />
                        </FailureNotice>
                    </> : null}
                    </>}
                </View> : null}
            footer={<>
                {materialContent && entry && !readOnlySourceReason ? <CaptureList
                    client={client} presentation="actions" disabled={busy} renderMenu={moreMenu} leading={knowledgeControl} shownPlace={savedPlace} onShowPlace={toggleSaved}
                    candidates={[{ key: entry.item, content: materialContent }]} refreshKey={captureRefresh}
                    onOpenMaterial={id => void openMaterial(id)} />
                    // Offered once the lookup has settled, so the controls before it are in place and it does not move under the pointer.
                    : result || error ? <Row tight>{knowledgeControl}
                        <UnavailableSave reason={lookupReason ?? readOnlySourceReason ?? ''} />{moreMenu()}</Row> : null}
                {busy && openingMaterial.current === scope.current ? <Text variant="caption"
                    accessibilityLiveRegion="polite">{text('source.savingProgress')}</Text> : null}
                {languageFailed ? <FailureNotice message={knowledgeUnread}>
                    <Button label={text('action.retry')} accessibilityLabel={text('knowledge.retryLoading')} variant="secondary" size="compact" onPress={() => setLanguageVersion(value => value + 1)} />
                </FailureNotice> : null}
                {materialError ? <FailureNotice message={materialError.message} detail={materialError.detail} /> : null}
                {/* A claim made from the footer fails beside it; the open claim controls show their own failure. */}
                {error && retry && retry.link !== activeLink ? <FailureNotice message={error.message} detail={error.detail}>
                    <Button size="compact" variant="secondary" label={text('claim.retry')} disabled={busy} onPress={() => void commit(retry)} />
                </FailureNotice> : null}
            </>}>
            <WritingNotice />
            {history.length ? <Row>
                <Button ref={returnTrigger} label={text('inspector.backTo', { word: inspection.sourceForm })} size="compact" variant="secondary"
                    disabled={busy} onPress={() => navigate([])} />
                {history.length > 1 ? <Button label={text('action.back')} size="compact" variant="secondary"
                    disabled={busy} onPress={() => navigate(history.slice(0, -1))} /> : null}
            </Row> : null}
            {entry && evidenceAbility && meant[evidenceAbility] ? <KnowledgeEvidence
                key={meant[evidenceAbility]} client={client} link={meant[evidenceAbility]}
                label={abilities.find(cap => cap.id === evidenceAbility)?.label ?? evidenceAbility}
                onBack={() => {
                    setExpandedAbility(evidenceAbility); setEvidenceAbility(null);
                    requestAnimationFrame(() => evidenceTrigger.current?.focus());
                }} /> : entry ? <>
                {inspection.sourceForm !== title(entry)
                    ? <Text muted variant="caption" selectable>{text('inspector.inText', { word: inspection.sourceForm })}</Text> : null}
                {shownMeaning.length ? <Text selectable variant="inspectionBody" testID="inspector-meaning">{meaningLine(shownMeaning)}</Text> : null}
                <Row>
                <Pronunciation presentation={entry.presentation} reading={result?.sounds.shown} title={title(entry)} expanded={showPronunciation} />
                {result && wordLink ? <StateLabel key={wordLink} client={client} word={result} link={wordLink} state={stateOf(wordLink)} /> : null}
                {showDetails && entry.presentation ? <Button label={text('pronunciation.details')} icon="info" iconOnly size="compact" variant="quiet"
                    accessibilityState={{ expanded: showPronunciation }}
                    onPress={() => setShowPronunciation(value => !value)} /> : null}
                {result?.sounds.spoken ? <PronunciationPlayback key={entry.item} client={client} speech={host.available ? host.speech : undefined}
                    text={result.sounds.spoken} disabled={busy} onOpenVoiceSettings={() => void openVoiceSettings()} /> : null}
                </Row>
                {!history.length && inspection.words.length > 1 ? <>
                <Button ref={alternativesTrigger} size="compact" label={text('inspector.alternatives', { others: inspection.words.length - 1 })} variant="disclosure" iconPosition="leading"
                    icon={showAlternatives ? 'chevronDown' : 'chevronRight'}
                    accessibilityState={{ expanded: showAlternatives }} onPress={() => setShowAlternatives(v => !v)} />
                {showAlternatives ? <Alternatives client={client} packageId={packageId} packageRevision={inspection.packageRevision}
                    words={inspection.words} current={index} disabled={busy} onChoose={chooseAlternative} /> : null}
                </> : null}
                {/* At rest the senses come first. What Inspect opens stands above them, in view however many there are. */}
                {showDetails ? <>
                <Button ref={relatedTrigger} size="compact" label={text('related.title')} variant="disclosure"
                    icon={showRelated ? 'chevronDown' : 'chevronRight'}
                    accessibilityState={{ expanded: showRelated }} onPress={() => setShowRelated(value => !value)} />
                {showRelated && result ? <RelatedDetails
                    key={JSON.stringify([packageId, entry.item, result.packageRevision,
                        result.states])}
                    client={client} packageId={packageId} itemId={entry.item}
                    packageRevision={result.packageRevision} onInspectTarget={inspectRelated} /> : null}
                </> : null}
                {entry.senses?.length ? <View style={styles.dictionary}>
                    {entry.senses.map((sense, senseIndex) => {
                        const tags = sense.labels.length ? sense.labels : sense.heading ? [sense.heading] : [];
                        const line = meaningLine(sense.texts);
                        return <View key={senseIndex} style={styles.sense}>
                            {tags.length || sense.from ? <Row tight>{tags.map(tag => <Badge key={tag} label={tag} selectable
                                color={entry.presentation?.properties?.find(property => property.label === tag)?.color} />)}
                                {/* The first dictionary says nothing here. */}
                                {sense.from ? <Badge label={text('inspector.meaningLanguage', { language: sense.language })} selectable /> : null}</Row> : null}
                            {/* A word with one single meaning has said it on top already. */}
                            {(entry.senses?.length ?? 0) > 1 ? <Button variant="option" size="compact" label={line} items={sense.texts}
                                accessibilityLabel={text('inspector.sense', { number: senseIndex + 1, meaning: line })}
                                accessibilityState={{ selected: selectedSense?.dot === sense.dot }}
                                onPress={() => setSelectedSense(sense)} />
                                : sense.texts.length > 1 ? <BulletList items={sense.texts} variant="inspectionBody" /> : null}
                            {sense.examples.map((example, at) => <ExampleSentence key={at} example={example} />)}
                            {sense.notes.map((note, noteIndex) => <Text key={noteIndex} muted variant="caption" selectable>{note}</Text>)}
                        </View>;
                    })}
                </View> : entry.label ? <Row><Badge label={entry.label} selectable /></Row> : null}
                    {showSource ? <Text muted variant="caption" selectable>{entry.attribution}</Text> : null}
                {materialContent && !readOnlySourceReason ? <Dialog open={captureOpen} onOpenChange={setCaptureOpen} title={text('material.save')}
                    focusTarget={() => moreTrigger.current}>
                    <MaterialEditor key={JSON.stringify([inspection.sourceAnchor, entry.item, selectedSense])} client={client} authoredMedia={host.available ? host.authoredMedia : null} initial={materialContent}
                        onSaved={() => setCaptureRefresh(value => value + 1)} />
                </Dialog> : null}
            </> : !error ? <Text>{text('inspector.loading')}</Text> : null}
            {error && !retry ? <FailureNotice message={error.message} detail={error.detail}>
                {isFinal(error) ? null : <Button size="compact" variant="secondary" label={text('inspector.retry')} disabled={busy}
                    onPress={() => setLookupVersion(v => v + 1)} />}
            </FailureNotice> : null}
        </ContextPanel>
    );
}
const styles = StyleSheet.create(theme => ({
    dictionary: {
        ...divider(theme, 'top', 'media'), paddingTop: theme.spacing.compact, gap: theme.spacing.small
    }, sense: {
        gap: theme.spacing.tiny
    }, pills: {
        flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small
    }, adjustment: {
        gap: theme.spacing.small
    }
}));
