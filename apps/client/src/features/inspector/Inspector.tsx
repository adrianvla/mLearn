import { useState, useEffect, useLayoutEffect, useRef, type ComponentProps } from 'react';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { ContextPanel } from '@mlearn/ui/context-panel';
import type { TextAnchor } from '@mlearn/ui/inline-word';
import { Text } from '@mlearn/ui/text';
import { Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Badge } from '@mlearn/ui/badge';
import { Dialog } from '@mlearn/ui/dialog';
import { Menu } from '@mlearn/ui/menu';
import { useRouter } from 'expo-router';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import type { ClaimChange, LexicalSense, ReviewCommand, SourceAnchor } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Pronunciation } from '../linguistic';
import { CaptureList, MaterialEditor, emptyMaterial } from '../material';
import { SourceActions } from '../explanation';
import { importedBasis } from './importedBasis';
import { knowledgeState, type KnowledgeState } from './knowledgeState';
import { shortPartOfSpeech } from './partOfSpeech';
import { firstSense, glossParts, readable } from './gloss';
import { KnowledgeEvidence } from './KnowledgeEvidence';
import { GraphDetails } from './GraphDetails';
import { PronunciationPlayback } from './PronunciationPlayback';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { divider } from '@mlearn/ui/surface';
export type Inspection = {
    sourceForm: string;
    context: string;
    targets: string[];
    anchor: TextAnchor;
    sourceAnchor: SourceAnchor | null;
    packageRevision?: string;
    initialTargetId?: string;
    showContext?: boolean;
    onChanged?: () => Promise<void>;
};
type InspectorProps = {
    inspection: Inspection;
    packageId: string;
    client: RuntimeClient;
    onChanged: () => Promise<void>;
    onClose: () => void;
    onBeforeNavigate?: () => Promise<void>;
    readOnlySourceReason?: string;
};
const StateLabel = ({ state }: { readonly state: KnowledgeState | null }) => state
    ? <View testID="knowledge-state"><Badge label={state.label} state={state.tone} variant="label" tone="media" /></View> : null;

export function Inspector(props: InspectorProps) {
    const { inspection, packageId } = props;
    // Source/package replacement ends the navigation and pending request lifetime,
    // including callers that do not key Inspector themselves.
    return <InspectorSession key={JSON.stringify([packageId, inspection.packageRevision,
        inspection.sourceAnchor, inspection.sourceForm, inspection.context, inspection.targets,
        inspection.initialTargetId])} {...props} />;
}
function InspectorSession({ inspection, packageId, client, onChanged, onClose, onBeforeNavigate, readOnlySourceReason }: InspectorProps) {
    const router = useRouter();
    const host = useRuntime();
    const [selectedSense, setSelectedSense] = useState<LexicalSense | null>(null);
    const [captureOpen, setCaptureOpen] = useState(false);
    const [captureRefresh, setCaptureRefresh] = useState(0);
    const [index, setIndex] = useState(() => Math.max(0, inspection.targets.indexOf(inspection.initialTargetId ?? '')));
    const [history, setHistory] = useState<string[]>([]);
    const targetId = history.at(-1) ?? inspection.targets[index];
    const [showGraph, setShowGraph] = useState(false);
    const [showDetails, setShowDetails] = useState(false);
    const graphTrigger = useRef<View>(null);
    const returnTrigger = useRef<View>(null);
    const navigationFocus = useRef(false);
    const [result, setResult] = useState<Awaited<ReturnType<RuntimeClient['inspectTarget']>> | null>(null);
    const entry = result?.entry ?? null;
    const knowledge = result?.knowledge.projections ?? [];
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
    const [retry, setRetry] = useState<ClaimChange | null>(null);
    const [lookupVersion, setLookupVersion] = useState(0);
    const [expandedCapability, setExpandedCapability] = useState<string | null>(null);
    // The claim popover opens on the capability that colours words in text. Knowledge stays
    // unavailable until the description arrives; if it cannot be read the first capability opens.
    const [annotationCapability, setAnnotationCapability] = useState<string | null | undefined>(undefined);
    useEffect(() => {
        let live = true;
        client.describeLanguage(packageId).then(value => { if (live) setAnnotationCapability(value.annotationCapability); },
            () => { if (live) setAnnotationCapability(null); });
        return () => { live = false; };
    }, [client, packageId]);
    const [evidenceCapability, setEvidenceCapability] = useState<string | null>(null);
    const evidenceTrigger = useRef<View>(null);
    const knowledgeTrigger = useRef<View>(null);
    const [showSource, setShowSource] = useState(false);
    const [showAlternatives, setShowAlternatives] = useState(false);
    const [showPronunciation, setShowPronunciation] = useState(false);
    useLayoutEffect(() => {
        if (!entry || !navigationFocus.current) return;
        navigationFocus.current = false;
        if (history.length) returnTrigger.current?.focus();
        else graphTrigger.current?.focus();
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
        setShowSource(false);
        setShowPronunciation(false);
        setSelectedSense(null);
        setCaptureOpen(false);
        client.inspectTarget(packageId, targetId, inspection.packageRevision ?? null).then(value => {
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
        setSelectedSense(null);
        setCaptureOpen(false);
        navigationFocus.current = true;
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
                packageId, packageRevision: result.packageRevision, targetId: entry.targetId,
                capabilities: [capability],
                source: inspection.targets.includes(entry.targetId) ? inspection.sourceAnchor : null,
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
    function inspectGraphTarget(nextTargetId: string) {
        if (busy || nextTargetId === targetId) return;
        // Root is retained separately, so Return survives history eviction.
        navigate(nextTargetId === inspection.targets[index]
            ? [] : [...history, nextTargetId].slice(-16));
    }
    async function commit(change: ClaimChange) {
        const owner = scope.current;
        setBusy(true);
        setError(null);
        try {
            await client.changeClaim(change);
            // The claim is saved even when the panel was closed or navigated meanwhile, so the source always learns it;
            // only this panel's own state belongs to the scope that started the claim.
            if (owner && scope.current === owner) setRetry(null);
            await onChanged();
            if (!owner || scope.current !== owner) return;
            const refreshed = await client.inspectTarget(packageId, change.key.targetId, inspection.packageRevision ?? null);
            if (scope.current === owner) setResult(refreshed);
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
    const activeCapability = entry?.capabilities.find(cap => cap.id === expandedCapability);
    // With a single meaning there is nothing to choose, so a capture keeps that whole sense.
    const capturedSense = selectedSense ?? (entry?.senses?.length === 1 ? entry.senses[0] ?? null : null);
    const materialContent = entry && result ? {
        ...emptyMaterial(packageId), targetId: entry.targetId, packageRevision: result.packageRevision,
        sense: capturedSense, phrase: history.length ? entry.headword : inspection.sourceForm, reading: entry.reading ?? '',
        meaning: capturedSense?.definitions.join('; ') ?? entry.summary ?? entry.definition,
        context: inspection.context, source: inspection.sourceAnchor,
    } : null;
    const fullGloss = entry ? glossParts(entry.summary ?? entry.definition) : null;
    const activeProjection = knowledge.find(projection =>
        projection.key.packageId === packageId && projection.key.targetId === entry?.targetId
        && projection.key.capability === expandedCapability);
    // The state label reports the projection behind the word's colour in text.
    const annotation = knowledge.find(projection => projection.key.packageId === packageId
        && projection.key.targetId === entry?.targetId && projection.key.capability === annotationCapability);
    const unavailable = result?.knowledge.claim === 'unavailable';
    const wordState = !result || unavailable ? null : knowledgeState(annotation);
    // Claims return focus to whichever control opened them: the Known action or the More menu.
    const claimsOpener = useRef<View | null>(null);
    const openClaims = (opener: View | null) => {
        claimsOpener.current = opener;
        setEvidenceCapability(null);
        setExpandedCapability(value => value ?? practiceRetry?.capability
            ?? entry?.capabilities.find(cap => cap.id === annotationCapability)?.id ?? entry?.capabilities[0]?.id ?? null);
    };
    const closeClaims = () => {
        setExpandedCapability(null);
        (claimsOpener.current ?? knowledgeTrigger.current)?.focus();
    };
    const narrow = useWindowDimensions().width < 720;
    // Flashcard is the one primary action; every rarer action shares this menu, and dialogs it opens return focus to it.
    const moreTrigger = useRef<View>(null);
    const moreMenu = (captureActions: ComponentProps<typeof Menu>['actions'] = []) => {
        const actions = [...captureActions,
            ...(entry ? [{ id: 'adjust-knowledge', label: 'Adjust knowledge',
                disabled: busy || unavailable || annotationCapability === undefined,
                onPress: () => openClaims(moreTrigger.current) }] : []),
            ...(materialContent && !readOnlySourceReason ? [{
                id: 'edit-before-capture', label: 'Edit before capture', disabled: busy, onPress: () => setCaptureOpen(true),
            }] : []),
            ...(entry ? [{ id: 'dictionary-source', label: 'Dictionary source', current: showSource,
                onPress: () => setShowSource(value => !value) }] : [])];
        return inspection.sourceAnchor ? <SourceActions client={client} source={inspection.sourceAnchor} tone="media" compact
            disabled={busy} explanationDisabledReason={readOnlySourceReason} onReturnToSource={close}
            onOpenMaterial={id => void openMaterial(id)} menuTrigger={moreTrigger} menuActions={actions} />
            : <Menu ref={moreTrigger} label="More actions" icon="more" variant="mediaSelect" disabled={busy} actions={actions} />;
    };
    // Known is an action, never the word's state: it asserts the word known, and once the learner has claimed that
    // it opens the claims to change or withdraw it. The state label above is the only place the state shows.
    const claimedKnown = annotation?.claim === true;
    const knowledgeControl = <Button ref={knowledgeTrigger} variant="pill" tone="positive" surface="media" size={narrow ? 'compact' : 'default'}
        label="Known" icon="checkCircle"
        accessibilityHint={unavailable ? 'Knowledge is unavailable for this word' : claimedKnown ? 'Opens the claims for this word' : 'Marks this word known'}
        disabled={busy || unavailable || annotationCapability === undefined}
        onPress={() => {
            if (!claimedKnown && annotationCapability && entry) void commit(client.prepareClaim(
                { packageId, targetId: entry.targetId, capability: annotationCapability }, true));
            else openClaims(knowledgeTrigger.current);
        }} />;
    return (
        <ContextPanel title={entry?.headword ?? inspection.sourceForm} anchor={inspection.anchor} onClose={close} sourceContext={inspection.context} alwaysShowContext={inspection.showContext} expanded={showDetails}
            headerAction={<Button label="Inspect" variant="mediaSelect" size="compact" disabled={!entry}
                accessibilityState={{ expanded: showDetails }} onPress={() => setShowDetails(value => !value)} />}
            opaque={!inspection.sourceAnchor || inspection.sourceAnchor.locator.kind === 'image'}
            onPopoverClose={closeClaims}
            popover={entry && activeCapability ? <View style={styles.adjustment}>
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
                        {entry.capabilities.map(cap => <Button key={cap.id} size="compact" variant="media"
                            label={cap.label} disabled={busy || practiceRetry !== null}
                            accessibilityState={{ selected: expandedCapability === cap.id }}
                            onPress={() => setExpandedCapability(cap.id)} />)}
                        <Button label="Close Knowledge" icon="close" iconOnly size="compact" variant="mediaSelect"
                            onPress={closeClaims} />
                    </View>
                    <Row><Text tone="media">{activeCapability.label}</Text><StateLabel state={knowledgeState(activeProjection)} /></Row>
                    <Row>
                        <Button size="compact" label="Known" accessibilityLabel={`Claim ${activeCapability.label} known`}
                            variant="pill" tone="positive" surface="media" disabled={busy}
                            accessibilityState={{ selected: activeProjection?.claim === true }}
                            onPress={() => void commit(client.prepareClaim({ packageId, targetId: entry.targetId, capability: activeCapability.id }, true))} />
                        <Button size="compact" label="Unknown" accessibilityLabel={`Claim ${activeCapability.label} unknown`}
                            variant="pill" tone="negative" surface="media" disabled={busy}
                            accessibilityState={{ selected: activeProjection?.claim === false }}
                            onPress={() => void commit(client.prepareClaim({ packageId, targetId: entry.targetId, capability: activeCapability.id }, false))} />
                        <Button size="compact" label="Withdraw" accessibilityLabel={`Withdraw ${activeCapability.label} claim`}
                            accessibilityHint={activeProjection?.claim == null ? 'You haven’t claimed this yet' : undefined}
                            variant="media" disabled={busy || activeProjection?.claim == null}
                            onPress={() => void commit(client.prepareClaim({ packageId, targetId: entry.targetId, capability: activeCapability.id }, null))} />
                    </Row>
                    {activeProjection?.imported ? <Text tone="media" muted variant="caption">
                        {importedBasis(activeProjection.imported)}</Text> : null}
                    <Row>
                        <Button ref={evidenceTrigger} label="Inspect evidence" variant="media" size="compact" disabled={busy}
                            onPress={() => { setEvidenceCapability(activeCapability.id); setExpandedCapability(null); }} />
                        {!readOnlySourceReason && entry.canonicalPracticeCapabilities?.includes(activeCapability.id) ?
                        <Button label={`Practice ${activeCapability.label}`} variant="media" size="compact"
                            disabled={busy}
                            onPress={() => void practice(activeCapability.id)} /> : null}
                    </Row>
                    {error && retry?.key.capability === activeCapability.id ? <>
                        <FailureNotice tone="media" message={error.message} detail={error.detail}>
                            <Button size="compact" label="Retry claim" disabled={busy} onPress={() => void commit(retry)} />
                        </FailureNotice>
                    </> : null}
                    </>}
                </View> : null}
            footer={<>
                {materialContent && entry && !readOnlySourceReason ? <CaptureList
                    client={client} tone="media" presentation="actions" disabled={busy} renderMenu={moreMenu} leading={knowledgeControl}
                    candidates={[{ key: entry.targetId, content: materialContent }]} refreshKey={captureRefresh}
                    onOpenMaterial={id => void openMaterial(id)} />
                    // Offered once the lookup has settled, so the controls before it are in place and it does not move under the pointer.
                    : result || error ? <Row>{knowledgeControl}{moreMenu()}</Row> : null}
                {busy && openingMaterial.current === scope.current ? <Text tone="media" variant="caption"
                    accessibilityLiveRegion="polite">Saving source progress…</Text> : null}
                {materialError ? <FailureNotice tone="media" message={materialError.message} detail={materialError.detail} /> : null}
                {/* A claim made from the footer fails beside it; the open claim controls show their own failure. */}
                {error && retry && retry.key.capability !== activeCapability?.id ? <FailureNotice tone="media" message={error.message} detail={error.detail}>
                    <Button size="compact" variant="media" label="Retry claim" disabled={busy} onPress={() => void commit(retry)} />
                </FailureNotice> : null}
            </>}>
            {history.length ? <Row>
                <Button ref={returnTrigger} label="Return to source entry" size="compact" variant="media"
                    disabled={busy} onPress={() => navigate([])} />
                {history.length > 1 ? <Button label="Previous graph target" size="compact" variant="media"
                    disabled={busy} onPress={() => navigate(history.slice(0, -1))} /> : null}
            </Row> : null}
            {entry && evidenceCapability ? <KnowledgeEvidence
                key={JSON.stringify([packageId, entry.targetId, evidenceCapability])} client={client}
                knowledgeKey={{ packageId, targetId: entry.targetId, capability: evidenceCapability }}
                label={entry.capabilities.find(cap => cap.id === evidenceCapability)?.label ?? evidenceCapability}
                onBack={() => {
                    setExpandedCapability(evidenceCapability); setEvidenceCapability(null);
                    requestAnimationFrame(() => evidenceTrigger.current?.focus());
                }} /> : entry ? <>
                {/* The gloss sits directly under the headword as one line; an entry without senses states it in full under Inspect. */}
                {showDetails && !entry.senses ? <>
                    {/* Inline usage examples read as examples under the meaning, not as part of it. */}
                    <Text selectable variant="inspectionBody" tone="media">{fullGloss?.meaning}</Text>
                    {fullGloss?.examples.map(example =>
                        <Text key={example} tone="media" muted variant="caption" selectable>{example}</Text>)}
                </> : <Text selectable variant="inspectionBody" tone="media" numberOfLines={1}>
                    {firstSense(entry.summary ?? entry.definition)}</Text>}
                {history.length || inspection.sourceForm !== entry.headword ? (
                    <Text tone="media" muted variant="caption" selectable>{history.length ? 'Source selection' : 'In text'}: {inspection.sourceForm}</Text>
                ) : null}
                <Row>
                <Pronunciation presentation={entry.presentation} reading={entry.reading} headword={entry.headword} expanded={showPronunciation} />
                <StateLabel state={wordState} />
                {showDetails && entry.presentation ? <Button label="Pronunciation details" icon="info" iconOnly size="compact" variant="mediaSelect"
                    accessibilityState={{ expanded: showPronunciation }}
                    onPress={() => setShowPronunciation(value => !value)} /> : null}
                <PronunciationPlayback key={entry.targetId} client={client} speech={host.available ? host.speech : undefined}
                    text={entry.reading ?? entry.headword} disabled={busy} onOpenVoiceSettings={() => void openVoiceSettings()} />
                </Row>
                {showDetails && !history.length && inspection.targets.length > 1 ? <>
                <Button size="compact" label={`Dictionary entries (${inspection.targets.length})`} variant="disclosure" surface="media" iconPosition="leading"
                    icon={showAlternatives ? 'chevronDown' : 'chevronRight'}
                    accessibilityState={{ expanded: showAlternatives }} onPress={() => setShowAlternatives(v => !v)} />
                {showAlternatives ? <View style={styles.alternatives}>
                    <Button size="compact" label="‹" accessibilityLabel="Previous sense" variant="media"
                        disabled={index === 0 || busy} onPress={() => setIndex(i => i - 1)} />
                    <Text tone="media" variant="caption">Entry {index + 1} of {inspection.targets.length}</Text>
                    <Button size="compact" label="›" accessibilityLabel="Next sense" variant="media"
                        disabled={index + 1 >= inspection.targets.length || busy} onPress={() => setIndex(i => i + 1)} />
                </View> : null}
                {showAlternatives ? <Text tone="media" muted variant="caption">Dictionary order · not context-ranked</Text> : null}
                </> : null}
                {/* Senses and their parts of speech come first, at rest; Inspect adds relationships and provenance. */}
                {entry.senses ? <View style={styles.dictionary}>
                    {entry.senses.map((sense, senseIndex) => {
                        const categories = (sense.labels.length ? sense.labels : sense.heading ? [sense.heading] : [])
                            .map(shortPartOfSpeech);
                        const choosable = (entry.senses?.length ?? 0) > 1;
                        const meaning = readable(sense.definitions.join('; '));
                        return <View key={senseIndex} style={styles.sense}>
                            {categories.length ? <Row>{categories.map(category => <Badge key={category} label={category} tone="media" selectable />)}</Row> : null}
                            {choosable ? <Button variant="option" surface="media" label={meaning}
                                accessibilityLabel={`Sense ${senseIndex + 1}: ${meaning}`}
                                accessibilityState={{ selected: selectedSense === sense }}
                                onPress={() => setSelectedSense(sense)} />
                                : sense.definitions.map((definition, definitionIndex) => (
                                    <Text key={definitionIndex} selectable variant="inspectionBody" tone="media">{readable(definition)}</Text>))}
                            {sense.notes.map((note, noteIndex) => <Text key={noteIndex} tone="media" muted variant="caption" selectable>{readable(note)}</Text>)}
                        </View>;
                    })}
                </View> : entry.partOfSpeech ? <Row><Badge label={shortPartOfSpeech(entry.partOfSpeech)} tone="media" selectable /></Row> : null}
                    {showDetails ? <>
                    <Button ref={graphTrigger} size="compact" label="Linguistic relationships" variant="disclosure" surface="media"
                        icon={showGraph ? 'chevronDown' : 'chevronRight'}
                        accessibilityState={{ expanded: showGraph }} onPress={() => setShowGraph(value => !value)} />
                    {showGraph && result ? <GraphDetails
                        key={JSON.stringify([packageId, entry.targetId, result.packageRevision,
                            knowledge.map(projection => [projection.key.capability, projection.revision])])}
                        client={client} packageId={packageId} targetId={entry.targetId}
                        packageRevision={result.packageRevision} onInspectTarget={inspectGraphTarget} /> : null}
                    </> : null}
                    {showSource ? <>
                        <Text tone="media" muted variant="caption" selectable>{entry.attribution}</Text>
                        {entry.senses?.map((sense, senseIndex) => <Text key={senseIndex} tone="media" muted variant="caption" selectable>{sense.labels.join(' · ')}</Text>)}
                    </> : null}
                {materialContent && !readOnlySourceReason ? <Dialog open={captureOpen} onOpenChange={setCaptureOpen} title="Capture Material"
                    focusTarget={() => moreTrigger.current}>
                    <MaterialEditor key={JSON.stringify([inspection.sourceAnchor, entry.targetId, selectedSense])} client={client} authoredMedia={host.available ? host.authoredMedia : null} initial={materialContent}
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
        gap: 0
    }, alternatives: {
        flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small
    }, pills: {
        flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small
    }, adjustment: {
        gap: theme.spacing.small
    }
}));
