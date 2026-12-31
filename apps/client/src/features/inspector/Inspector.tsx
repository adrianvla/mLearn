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
import { LanguageScope, Pronunciation, WritingNotice, meaningLine, readable, useLanguageLook } from '../linguistic';
import { useDrawnWriting } from '@mlearn/ui/writing';
import type { Help, OpenedAt } from '../meeting';
import { CaptureList, CardPanel, MaterialEditor, UnavailableSave, emptyMaterial, sameCard, type SavedCard } from '../material';
import { ExplanationPanel, SourceActions, useExplanation } from '../explanation';
import { knowledgeState, type KnowledgeLabel } from './knowledgeState';
import { meaning, metItem, title } from './word';
import { Alternatives } from './Alternatives';
import { KnowledgeEvidence } from './KnowledgeEvidence';
import { LinkReason } from './LinkReason';
import { RelatedDetails } from './RelatedDetails';
import { PronunciationPlayback } from './PronunciationPlayback';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { divider } from '@mlearn/ui/surface';
export type Inspection = {
    sourceForm: string;
    context: string;
    /** What the word can be, each with the form and sound that were met. */
    words: readonly Candidate[];
    anchor: TextAnchor;
    sourceAnchor: SourceAnchor | null;
    packageRevision?: string;
    initialTargetId?: string;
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
    readOnlySourceReason?: string;
    /** The text provider was set up from here. */
    onProviderChanged?: () => void;
};
const knowledgeUnread = 'Knowledge couldn’t be loaded.';
const StateLabel = ({ state }: { readonly state: KnowledgeLabel | null }) => state
    ? <View testID="knowledge-state"><Badge label={state.label} state={state.tone} variant="label" tone="media" /></View> : null;

export function Inspector(props: InspectorProps) {
    const { inspection, packageId } = props;
    // Source/package replacement ends the navigation and pending request lifetime,
    // including callers that do not key Inspector themselves.
    return <LanguageScope packageId={packageId}><InspectorSession key={JSON.stringify([packageId, inspection.packageRevision,
        inspection.sourceAnchor, inspection.sourceForm, inspection.context, inspection.words,
        inspection.initialTargetId])} {...props} /></LanguageScope>;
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
    const [index, setIndex] = useState(() => Math.max(0, inspection.words.findIndex(word => word.item === inspection.initialTargetId)));
    const [history, setHistory] = useState<string[]>([]);
    const linked = history.at(-1);
    const met: Pick<MetItem, 'item' | 'seen' | 'hints'> = linked ? { item: linked, seen: [] } : inspection.words[index];
    const targetId = met.item;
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
        readonly capability: string; readonly command: ReviewCommand;
    } | null>(null);
    const [practiceError, setPracticeError] = useState<Failure | null>(null);
    const [materialError, setMaterialError] = useState<Failure | null>(null);
    const [error, setError] = useState<Failure | null>(null);
    const [busy, setBusy] = useState(false);
    const [retry, setRetry] = useState<Tap | null>(null);
    const [lookupVersion, setLookupVersion] = useState(0);
    const [expandedCapability, setExpandedCapability] = useState<string | null>(null);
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
    const [evidenceCapability, setEvidenceCapability] = useState<string | null>(null);
    const evidenceTrigger = useRef<View>(null);
    const knowledgeTrigger = useRef<View>(null);
    const [showChance, setShowChance] = useState(false);
    const chanceTrigger = useRef<View>(null);
    const [showSource, setShowSource] = useState(false);
    const [showAlternatives, setShowAlternatives] = useState(false);
    const [showPronunciation, setShowPronunciation] = useState(false);
    const [card, setCard] = useState<SavedCard | null>(null);
    const cardOpener = useRef<View | null>(null);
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
        setExpandedCapability(null);
        setEvidenceCapability(null);
        setShowChance(false);
        setShowSource(false);
        setShowPronunciation(false);
        setSelectedSense(null);
        setCaptureOpen(false);
        setCard(null);
        client.lookUp(query).then(value => {
            if (active && scope.current === owner)
                setResult(value);
        }).catch(e => {
            if (active && scope.current === owner)
                setError(failure(e, 'This entry couldn’t be looked up.'));
        });
        return () => { active = false; if (scope.current === owner) scope.current = null; };
    }, [client, packageId, inspection.packageRevision, targetId, lookupVersion]);
    function navigate(targets: string[]) {
        // Invalidate the previous lookup/claim before React runs effect cleanup.
        scope.current = null;
        setMaterialError(null);
        setPracticeError(null);
        setPracticeRetry(null);
        setResult(null);
        setError(null);
        setRetry(null);
        setExpandedCapability(null);
        setEvidenceCapability(null);
        setShowChance(false);
        setSelectedSense(null);
        setCaptureOpen(false);
        setCard(null);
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
            if (scope.current === owner) setMaterialError(failure(cause, 'This Material couldn’t be opened.'));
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
            if (scope.current === owner) setMaterialError(failure(cause, 'Settings couldn’t be opened.'));
        }
    }
    async function practice(capability: string, prepared?: ReviewCommand) {
        const owner = scope.current;
        if (!owner || !result || !entry || busy || startingPractice.current === owner) return;
        const command = prepared ?? client.prepareReviewStart({
            kind: 'target_practice', assistance: ['inspector'], items: [{
                packageId, packageRevision: result.packageRevision, targetId: entry.item,
                capabilities: [capability],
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
                setPracticeRetry({ capability, command });
                setPracticeError(failure(cause, 'Practice couldn’t start.'));
                setEvidenceCapability(null);
                setExpandedCapability(capability);
            }
        } finally {
            if (startingPractice.current === owner) startingPractice.current = null;
            if (scope.current === owner) setBusy(false);
        }
    }
    function inspectRelated(nextTargetId: string) {
        if (busy || nextTargetId === targetId) return;
        // Root is retained separately, so Return survives history eviction.
        navigate(nextTargetId === inspection.words[index].item
            ? [] : [...history, nextTargetId].slice(-16));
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
                setError(failure(e, 'Your knowledge change wasn’t saved.'));
                setRetry(change);
            }
        }
        finally {
            if (owner && scope.current === owner) setBusy(false);
        }
    }
    const abilities = entry ? (language?.abilities ?? []).filter(ability => entry.main[ability.id]) : [];
    const activeCapability = abilities.find(ability => ability.id === expandedCapability);
    const linkOf = (ability: string | undefined) => ability ? entry?.main[ability] : undefined;
    const stateOf = (link: string | undefined) => result?.states.find(value => value.link === link)?.state ?? 'untracked';
    const activeLink = linkOf(activeCapability?.id);
    const activeState = stateOf(activeLink);
    // With a single meaning there is nothing to choose, so a capture keeps that whole sense.
    const capturedSense = selectedSense ?? (entry?.senses?.length === 1 ? entry.senses[0] ?? null : null);
    const materialContent = entry && result ? {
        ...emptyMaterial(packageId), targetId: entry.item, packageRevision: result.packageRevision,
        sense: capturedSense, phrase: history.length ? title(entry) : inspection.sourceForm, sound: result.sounds.reading ?? '',
        meaning: capturedSense?.definitions.join('; ') ?? meaning(entry),
        context: inspection.context, source: inspection.sourceAnchor,
    } : null;
    // The state label reports the link behind the word's colour in text.
    const wordLink = linkOf(abilities[0]?.id);
    const languageFailed = !!entry && language === null;
    const unavailable = !!result && !!language && !wordLink;
    const wordState = knowledgeState(stateOf(wordLink));
    // Claims return focus to whichever control opened them: the Known action or the More menu.
    const claimsOpener = useRef<View | null>(null);
    const openClaims = (opener: View | null) => {
        claimsOpener.current = opener;
        setCard(null);
        setEvidenceCapability(null);
        setExpandedCapability(value => value ?? practiceRetry?.capability
            ?? abilities[0]?.id ?? null);
    };
    const closeClaims = () => {
        setExpandedCapability(null);
        (claimsOpener.current ?? knowledgeTrigger.current)?.focus();
    };
    // One panel rises from the footer at a time: the claims, or a card of the word.
    const closeCard = () => { setCard(null); cardOpener.current?.focus(); };
    const toggleCard = (next: SavedCard, opener: View | null) => {
        cardOpener.current = opener ?? moreTrigger.current;
        setExpandedCapability(null);
        setCard(shown => sameCard(shown, next) ? null : next);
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
            ...(entry ? [{ id: 'adjust-knowledge', label: 'Adjust knowledge',
                disabled: busy || !wordLink,
                onPress: () => openClaims(moreTrigger.current) }] : []),
            ...(materialContent && !readOnlySourceReason ? [{
                id: 'edit-before-capture', label: 'Edit before capture', disabled: busy, onPress: () => setCaptureOpen(true),
            }] : []),
            ...(entry ? [{ id: 'dictionary-source', label: 'Dictionary source', current: showSource,
                onPress: () => setShowSource(value => !value) }] : [])];
        return inspection.sourceAnchor ? <SourceActions client={client} source={inspection.sourceAnchor} explanation={explanation} tone="media" compact
            disabled={busy} explanationDisabledReason={readOnlySourceReason} onReturnToSource={close}
            onOpenMaterial={id => void openMaterial(id)} menuTrigger={moreTrigger} menuActions={actions} onProviderChanged={onProviderChanged} />
            : <Menu ref={moreTrigger} label="More actions" icon="more" variant="mediaSelect" disabled={busy} actions={actions} />;
    };
    // Known is an action, never the word's state: it asserts the word known, and once the learner has claimed that
    // it opens the claims to change or withdraw it. The state label above is the only place the state shows.
    const claimedKnown = stateOf(wordLink) === 'known';
    const lookupReason = entry ? undefined : error?.message ?? 'Loading entry…';
    const knowledgeControl = <Button ref={knowledgeTrigger} variant="pill" tone="positive" surface="media" size={narrow ? 'compact' : 'default'}
        label="Known" icon="arrowRight"
        accessibilityHint={lookupReason ?? (languageFailed ? knowledgeUnread : unavailable ? 'Knowledge is unavailable for this word' : claimedKnown ? 'Opens the claims for this word' : 'Marks this word known')}
        disabled={busy || !wordLink}
        onPress={() => {
            if (!claimedKnown && wordLink) say(wordLink, 'known');
            else openClaims(knowledgeTrigger.current);
        }} />;
    if (explanation.open && inspection.sourceAnchor) return <ExplanationPanel client={client} explanation={explanation}
        source={inspection.sourceAnchor} anchor={inspection.anchor} handsOver={() => true} />;
    return (
        <ContextPanel handsOver={explanation.isOpen} title={entry ? title(entry) : inspection.sourceForm} anchor={inspection.anchor} onClose={close} sourceContext={inspection.context} alwaysShowContext={inspection.showContext} expanded={showDetails} fromTop={showDetails}
            headerAction={<Button label="Inspect" variant="mediaSelect" size="compact" disabled={!entry} accessibilityHint={lookupReason}
                accessibilityState={{ expanded: showDetails }} onPress={() => setShowDetails(value => !value)} />}
            opaque={!inspection.sourceAnchor || inspection.sourceAnchor.locator.kind === 'image'}
            onPopoverClose={card ? closeCard : closeClaims} popoverAnchor={card ? cardOpener.current : null}
            popover={card ? <CardPanel client={client} card={card} disabled={busy} onOpen={id => void openMaterial(id)} /> : entry && activeCapability && activeLink ? <View style={styles.adjustment}>
                    {busy && startingPractice.current === scope.current ? <>
                        <Text tone="media">{`Practice ${activeCapability.label}`}</Text>
                        <Text tone="media" variant="caption" accessibilityLiveRegion="polite">Starting Word Practice…</Text>
                    </> : practiceRetry?.capability === activeCapability.id ? <>
                        <Text tone="media">{`Practice ${activeCapability.label}`}</Text>
                        {practiceError ? <FailureNotice tone="media" message={practiceError.message} detail={practiceError.detail} /> : null}
                        <Row>
                            <Button label="Retry practice" variant="media" size="compact" disabled={busy}
                                onPress={() => void practice(practiceRetry.capability, practiceRetry.command)} />
                            <Button label="Dismiss practice retry" variant="media" size="compact" disabled={busy}
                                onPress={() => { setPracticeRetry(null); setPracticeError(null); }} />
                        </Row>
                    </> : <>
                    <View style={styles.pills}>
                        {abilities.map(cap => <Button key={cap.id} size="compact" variant="media"
                            label={cap.label} disabled={busy || practiceRetry !== null}
                            accessibilityState={{ selected: expandedCapability === cap.id }}
                            onPress={() => setExpandedCapability(cap.id)} />)}
                        <Button label="Close Knowledge" icon="close" iconOnly size="compact" variant="mediaSelect"
                            onPress={closeClaims} />
                    </View>
                    <Row><Text tone="media">{activeCapability.label}</Text><StateLabel state={knowledgeState(activeState)} /></Row>
                    <Row>
                        <Button size="compact" label="Known" icon="arrowRight" accessibilityLabel={`Claim ${activeCapability.label} known`}
                            variant="pill" tone="positive" surface="media" disabled={busy}
                            accessibilityState={{ selected: activeState === 'known' }}
                            onPress={() => say(activeLink, 'known')} />
                        <Button size="compact" label="Unknown" icon="arrowRight" accessibilityLabel={`Claim ${activeCapability.label} unknown`}
                            variant="pill" tone="negative" surface="media" disabled={busy}
                            accessibilityState={{ selected: activeState === 'unknown' }}
                            onPress={() => say(activeLink, 'unknown')} />
                        <Button size="compact" label="Withdraw" accessibilityLabel={`Withdraw ${activeCapability.label} claim`}
                            accessibilityHint={activeState !== 'known' && activeState !== 'unknown' ? 'You haven’t claimed this yet' : undefined}
                            variant="media" disabled={busy || activeState !== 'known' && activeState !== 'unknown'}
                            onPress={() => say(activeLink, 'withdraw')} />
                    </Row>
                    <Row>
                        <Button ref={evidenceTrigger} label="Inspect evidence" variant="media" size="compact" disabled={busy}
                            onPress={() => { setEvidenceCapability(activeCapability.id); setExpandedCapability(null); }} />
                        {!readOnlySourceReason ?
                        <Button label={`Practice ${activeCapability.label}`} variant="media" size="compact"
                            disabled={busy}
                            onPress={() => void practice(activeCapability.id)} /> : null}
                    </Row>
                    {error && retry?.link === activeLink ? <>
                        <FailureNotice tone="media" message={error.message} detail={error.detail}>
                            <Button size="compact" label="Retry claim" disabled={busy} onPress={() => void commit(retry)} />
                        </FailureNotice>
                    </> : null}
                    </>}
                </View> : null}
            footer={showChance ? undefined : <>
                {materialContent && entry && !readOnlySourceReason ? <CaptureList
                    client={client} tone="media" presentation="actions" disabled={busy} renderMenu={moreMenu} leading={knowledgeControl} shownCard={card} onShowCard={toggleCard}
                    candidates={[{ key: entry.item, content: materialContent }]} refreshKey={captureRefresh}
                    onOpenMaterial={id => void openMaterial(id)} />
                    // Offered once the lookup has settled, so the controls before it are in place and it does not move under the pointer.
                    : result || error ? <Row tight>{knowledgeControl}
                        <UnavailableSave tone="media" reason={lookupReason ?? readOnlySourceReason ?? ''} />{moreMenu()}</Row> : null}
                {busy && openingMaterial.current === scope.current ? <Text tone="media" variant="caption"
                    accessibilityLiveRegion="polite">Saving source progress…</Text> : null}
                {languageFailed ? <FailureNotice tone="media" message={knowledgeUnread}>
                    <Button label="Retry" accessibilityLabel="Retry loading Knowledge" variant="media" size="compact" onPress={() => setLanguageVersion(value => value + 1)} />
                </FailureNotice> : null}
                {materialError ? <FailureNotice tone="media" message={materialError.message} detail={materialError.detail} /> : null}
                {/* A claim made from the footer fails beside it; the open claim controls show their own failure. */}
                {error && retry && retry.link !== activeLink ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
                    <Button size="compact" variant="media" label="Retry claim" disabled={busy} onPress={() => void commit(retry)} />
                </FailureNotice> : null}
            </>}>
            <WritingNotice tone="media" />
            {history.length ? <Row>
                <Button ref={returnTrigger} label={`Back to ${inspection.sourceForm}`} size="compact" variant="media"
                    disabled={busy} onPress={() => navigate([])} />
                {history.length > 1 ? <Button label="Back" size="compact" variant="media"
                    disabled={busy} onPress={() => navigate(history.slice(0, -1))} /> : null}
            </Row> : null}
            {entry && evidenceCapability && entry.main[evidenceCapability] ? <KnowledgeEvidence
                key={entry.main[evidenceCapability]} client={client} link={entry.main[evidenceCapability]}
                label={abilities.find(cap => cap.id === evidenceCapability)?.label ?? evidenceCapability}
                onBack={() => {
                    setExpandedCapability(evidenceCapability); setEvidenceCapability(null);
                    requestAnimationFrame(() => evidenceTrigger.current?.focus());
                }} /> : result && showChance && wordLink ? <LinkReason client={client} word={result} link={wordLink} onBack={() => {
                    setShowChance(false);
                    requestAnimationFrame(() => chanceTrigger.current?.focus());
                }} /> : entry ? <>
                {inspection.sourceForm !== title(entry)
                    ? <Text tone="media" muted variant="caption" selectable>In text: {inspection.sourceForm}</Text> : null}
                {meaning(entry) ? <Text selectable variant="inspectionBody" tone="media">{meaningLine(meaning(entry))}</Text> : null}
                <Row>
                <Pronunciation presentation={entry.presentation} reading={result?.sounds.shown} title={title(entry)} expanded={showPronunciation} />
                <StateLabel state={wordState} />
                {showDetails && entry.presentation ? <Button label="Pronunciation details" icon="info" iconOnly size="compact" variant="mediaSelect"
                    accessibilityState={{ expanded: showPronunciation }}
                    onPress={() => setShowPronunciation(value => !value)} /> : null}
                {result?.sounds.spoken ? <PronunciationPlayback key={entry.item} client={client} speech={host.available ? host.speech : undefined}
                    text={result.sounds.spoken} disabled={busy} onOpenVoiceSettings={() => void openVoiceSettings()} /> : null}
                </Row>
                {!history.length && inspection.words.length > 1 ? <>
                <Button ref={alternativesTrigger} size="compact" label={`Dictionary alternatives (${inspection.words.length - 1})`} variant="disclosure" surface="media" iconPosition="leading"
                    icon={showAlternatives ? 'chevronDown' : 'chevronRight'}
                    accessibilityState={{ expanded: showAlternatives }} onPress={() => setShowAlternatives(v => !v)} />
                {showAlternatives ? <Alternatives client={client} packageId={packageId} packageRevision={inspection.packageRevision}
                    words={inspection.words} current={index} disabled={busy} onChoose={chooseAlternative} /> : null}
                </> : null}
                {/* At rest the senses come first. What Inspect opens stands above them, in view however many there are. */}
                {showDetails ? <>
                <Button ref={relatedTrigger} size="compact" label="Related" variant="disclosure" surface="media"
                    icon={showRelated ? 'chevronDown' : 'chevronRight'}
                    accessibilityState={{ expanded: showRelated }} onPress={() => setShowRelated(value => !value)} />
                {showRelated && result ? <RelatedDetails
                    key={JSON.stringify([packageId, entry.item, result.packageRevision,
                        result.states])}
                    client={client} packageId={packageId} targetId={entry.item}
                    packageRevision={result.packageRevision} onInspectTarget={inspectRelated} /> : null}
                {wordLink ? <Button ref={chanceTrigger} size="compact" label="Your chance" variant="disclosure" surface="media" icon="chevronRight" iconPosition="trailing"
                    disabled={busy} onPress={() => { setCard(null); setExpandedCapability(null); setShowChance(true); }} /> : null}
                </> : null}
                {entry.senses?.length ? <View style={styles.dictionary}>
                    {entry.senses.map((sense, senseIndex) => {
                        const tags = sense.labels.length ? sense.labels : sense.heading ? [sense.heading] : [];
                        const meanings = sense.definitions.map(readable);
                        const line = meanings.join(', ');
                        return <View key={senseIndex} style={styles.sense}>
                            {tags.length ? <Row tight>{tags.map(tag => <Badge key={tag} label={tag} tone="media" selectable
                                color={entry.presentation?.properties?.find(property => property.label === tag)?.color} />)}</Row> : null}
                            {/* A word with one single meaning has said it on top already. */}
                            {(entry.senses?.length ?? 0) > 1 ? <Button variant="option" size="compact" surface="media" label={line} items={meanings}
                                accessibilityLabel={`Sense ${senseIndex + 1}: ${line}`}
                                accessibilityState={{ selected: selectedSense === sense }}
                                onPress={() => setSelectedSense(sense)} />
                                : meanings.length > 1 ? <BulletList items={meanings} variant="inspectionBody" tone="media" /> : null}
                            {sense.notes.map((note, noteIndex) => <Text key={noteIndex} tone="media" muted variant="caption" selectable>{readable(note)}</Text>)}
                        </View>;
                    })}
                </View> : entry.label ? <Row><Badge label={entry.label} tone="media" selectable /></Row> : null}
                    {showSource ? <Text tone="media" muted variant="caption" selectable>{entry.attribution}</Text> : null}
                {materialContent && !readOnlySourceReason ? <Dialog open={captureOpen} onOpenChange={setCaptureOpen} title="Save"
                    focusTarget={() => moreTrigger.current}>
                    <MaterialEditor key={JSON.stringify([inspection.sourceAnchor, entry.item, selectedSense])} client={client} authoredMedia={host.available ? host.authoredMedia : null} initial={materialContent}
                        onSaved={() => setCaptureRefresh(value => value + 1)} />
                </Dialog> : null}
            </> : !error ? <Text tone="media">Loading entry…</Text> : null}
            {error && !retry ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
                <Button size="compact" variant="media" label="Retry lookup" disabled={busy}
                    onPress={() => setLookupVersion(v => v + 1)} />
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
