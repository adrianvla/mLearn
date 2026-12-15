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
import { KnowledgeEvidence } from './KnowledgeEvidence';
import { GraphDetails } from './GraphDetails';
import { PronunciationPlayback } from './PronunciationPlayback';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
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
type KnownState = { readonly label: string; readonly tone: 'neutral' | 'positive' | 'negative';
    readonly icon: 'circle' | 'checkCircle' | 'closeCircle'; readonly inferred: boolean | null };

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
            if (!owner || scope.current !== owner) return;
            setRetry(null);
            await onChanged();
            if (scope.current !== owner) return;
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
    const activeProjection = knowledge.find(projection =>
        projection.key.packageId === packageId && projection.key.targetId === entry?.targetId
        && projection.key.capability === expandedCapability);
    // The Known control reports the projection behind the word's colour in text. An asserted claim or Review
    // evidence is stated plainly; the learner model's inference carries "?" and one press asserts it as a claim.
    // A word with neither shows no state.
    const annotation = knowledge.find(projection => projection.key.packageId === packageId
        && projection.key.targetId === entry?.targetId && projection.key.capability === annotationCapability);
    const stated = (known: boolean): KnownState => known
        ? { label: 'Known', tone: 'positive', icon: 'checkCircle', inferred: null }
        : { label: 'Unknown', tone: 'negative', icon: 'closeCircle', inferred: null };
    const claim: KnownState | null = !result ? null : result.knowledge.claim === 'unavailable'
        ? { label: 'Knowledge unavailable', tone: 'neutral', icon: 'circle', inferred: null }
        : annotation?.claim != null ? stated(annotation.claim)
        : annotation?.assessed != null ? stated(annotation.assessed)
        : annotation?.prediction != null ? { label: annotation.prediction >= 0.5 ? 'Known?' : 'Unknown?', tone: 'neutral',
            icon: 'circle', inferred: annotation.prediction >= 0.5 }
        : null;
    const openClaims = () => { setEvidenceCapability(null); setExpandedCapability(value => value ? null
        : practiceRetry?.capability ?? entry?.capabilities.find(cap => cap.id === annotationCapability)?.id
            ?? entry?.capabilities[0]?.id ?? null); };
    const narrow = useWindowDimensions().width < 720;
    const actionTriggers = useRef(new Map<string, View | null>());
    // The claims popover sits between header and footer; secondary actions step aside so it stays readable.
    const showSecondary = showDetails && expandedCapability === null;
    const moreActions = (captureActions: ComponentProps<typeof Menu>['actions'] = []) => {
        const actions = [...captureActions, ...(materialContent && !readOnlySourceReason ? [{
            id: 'edit-before-capture', label: 'Edit before capture', disabled: busy,
            onPress: () => setCaptureOpen(true),
        }] : [])];
        // Each action keeps its own button so a dialog it opens returns focus to it.
        return showSecondary ? <Row>{actions.map(action => <Button key={action.id} label={action.label} variant="media" size="compact"
            ref={node => { actionTriggers.current.set(action.id, node); }}
            disabled={busy || action.disabled} onPress={action.onPress} />)}</Row> : null;
    };
    return (
        <ContextPanel title={entry?.headword ?? inspection.sourceForm} anchor={inspection.anchor} onClose={close} sourceContext={inspection.context} alwaysShowContext={inspection.showContext}
            headerAction={<Button label="Inspect" variant="mediaSelect" size="compact" disabled={!entry}
                accessibilityState={{ expanded: showDetails }} onPress={() => setShowDetails(value => !value)} />}
            opaque={!inspection.sourceAnchor || inspection.sourceAnchor.locator.kind === 'image'}
            onPopoverClose={() => {
                setExpandedCapability(null);
                knowledgeTrigger.current?.focus();
            }}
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
                    </View>
                    <Text tone="media">{activeCapability.label} · {activeProjection?.status.replaceAll('_', ' ') ?? 'untracked'}</Text>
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
                            variant="media" disabled={busy || activeProjection?.claim == null}
                            onPress={() => void commit(client.prepareClaim({ packageId, targetId: entry.targetId, capability: activeCapability.id }, null))} />
                    </Row>
                    <Text tone="media" muted variant="caption">
                        Assessed: {activeProjection?.assessed == null ? 'unmeasured' : String(activeProjection.assessed)} · Prediction: {activeProjection?.prediction == null ? 'unavailable' : String(activeProjection.prediction)}
                    </Text>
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
                {entry && claim ? <Button ref={knowledgeTrigger} variant="pill" surface="media" size={narrow ? 'compact' : 'default'}
                label={claim.label}
                tone={claim.tone}
                icon={narrow ? undefined : claim.icon}
                accessibilityLabel="Knowledge"
                accessibilityValue={{ text: claim.inferred === null ? claim.label : `${claim.label} inferred` }}
                accessibilityHint={claim.inferred === null ? undefined : 'Confirms this'}
                accessibilityState={{ expanded: expandedCapability !== null }}
                disabled={busy || result?.knowledge.claim === 'unavailable' || annotationCapability === undefined}
                onPress={() => {
                    const inferred = claim.inferred;
                    if (inferred !== null && annotationCapability) void commit(client.prepareClaim(
                        { packageId, targetId: entry.targetId, capability: annotationCapability }, inferred));
                    else openClaims();
                }} /> : null}
                {materialContent && entry && !readOnlySourceReason ? <CaptureList
                    key={JSON.stringify([inspection.sourceAnchor, entry.targetId, selectedSense])}
                    client={client} tone="media" presentation="actions" disabled={busy} renderMenu={moreActions} showSecondary={showSecondary}
                    candidates={[{ key: entry.targetId, content: materialContent }]} refreshKey={captureRefresh}
                    onOpenMaterial={id => void openMaterial(id)} /> : null}
                {/* Offered once the lookup has settled, so the controls before it are in place and it does
                    not move under the pointer; its request then survives capture updates. */}
                {inspection.sourceAnchor && (result || error) ? <SourceActions client={client} source={inspection.sourceAnchor} tone="media"
                    showSecondary={showSecondary} disabled={busy} explanationDisabledReason={readOnlySourceReason} onReturnToSource={close}
                    onOpenMaterial={id => void openMaterial(id)} /> : null}
                {busy && openingMaterial.current === scope.current ? <Text tone="media" variant="caption"
                    accessibilityLiveRegion="polite">Saving source progress…</Text> : null}
                {materialError ? <FailureNotice tone="media" message={materialError.message} detail={materialError.detail} /> : null}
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
                {history.length || inspection.sourceForm !== entry.headword ? (
                    <Text tone="media" muted variant="caption" selectable>{history.length ? 'Source selection' : 'In text'}: {inspection.sourceForm}</Text>
                ) : null}
                <Text selectable variant="inspectionBody" tone="media">{entry.summary ?? entry.definition}</Text>
                <Row>
                <Pronunciation presentation={entry.presentation} reading={entry.reading} headword={entry.headword} expanded={showPronunciation} />
                {showDetails && entry.presentation ? <Button label="Pronunciation details" icon="info" iconOnly size="compact" variant="media"
                    accessibilityState={{ expanded: showPronunciation }}
                    onPress={() => setShowPronunciation(value => !value)} /> : null}
                {showDetails ? <PronunciationPlayback key={entry.targetId} client={client} speech={host.available ? host.speech : undefined}
                    text={entry.reading ?? entry.headword} disabled={busy} onOpenVoiceSettings={() => void openVoiceSettings()} /> : null}
                </Row>
                {!history.length && inspection.targets.length > 1 ? <>
                <Button size="compact" label={`Dictionary alternatives (${inspection.targets.length - 1})`} variant="disclosure" surface="media" iconPosition="leading"
                    icon={showAlternatives ? 'chevronDown' : 'chevronRight'}
                    accessibilityState={{ expanded: showAlternatives }} onPress={() => setShowAlternatives(v => !v)} />
                {showAlternatives ? <View style={styles.alternatives}>
                    <Button size="compact" label="‹" accessibilityLabel="Previous sense" variant="media"
                        disabled={index === 0 || busy} onPress={() => setIndex(i => i - 1)} />
                    <Text tone="media" variant="caption">Entry {index + 1} of {inspection.targets.length}</Text>
                    <Button size="compact" label="›" accessibilityLabel="Next sense" variant="media"
                        disabled={index + 1 >= inspection.targets.length || busy} onPress={() => setIndex(i => i + 1)} />
                </View> : null}
                {showAlternatives ? <Text tone="media" muted variant="caption">Dictionary alternatives · not context-ranked</Text> : null}
                </> : null}
                {entry.senses ? <View style={styles.dictionary}>
                    {entry.senses.map((sense, senseIndex) => <View key={senseIndex} style={styles.sense}>
                        <View style={styles.metadata}>
                            <View style={styles.tags}>
                                {sense.labels.length ? sense.labels.map((label, labelIndex) => <View key={labelIndex} style={styles.tag} accessible accessibilityLabel={label}>
                                    <Badge label={label.split(' (')[0]} />
                                </View>) : sense.heading ? <Badge label={sense.heading} /> : null}
                            </View>
                            {(entry.senses?.length ?? 0) > 1 ? <Button label={selectedSense === sense ? 'Using this meaning' : 'Use this meaning'}
                                accessibilityLabel={`Select sense ${senseIndex + 1} for capture`} variant="media" size="compact"
                                accessibilityState={{ selected: selectedSense === sense }}
                                onPress={() => setSelectedSense(sense)} /> : null}
                        </View>
                        {sense.definitions.map((definition, definitionIndex) => (
                            <View key={definitionIndex} style={styles.definitionRow}>
                                <Text variant="inspectionBody" tone="media">•</Text>
                                <View style={styles.definitionText}><Text selectable variant="inspectionBody" tone="media">{definition}</Text></View>
                            </View>
                        ))}
                        {sense.notes.map((note, noteIndex) => <Text key={noteIndex} tone="media" muted variant="caption" selectable>{note}</Text>)}
                    </View>)}
                </View> : entry.partOfSpeech ? <View style={styles.metadata}>
                        <Badge label={entry.partOfSpeech} />
                    </View> : null}
                    {showDetails ? <>
                    {!claim ? <Button ref={knowledgeTrigger} size="compact" label="Knowledge" variant="media"
                        disabled={busy || annotationCapability === undefined}
                        accessibilityState={{ expanded: expandedCapability !== null }} onPress={openClaims} /> : null}
                    <Button ref={graphTrigger} size="compact" label="Linguistic relationships" variant="disclosure" surface="media"
                        icon={showGraph ? 'chevronDown' : 'chevronRight'}
                        accessibilityState={{ expanded: showGraph }} onPress={() => setShowGraph(value => !value)} />
                    {showGraph && result ? <GraphDetails
                        key={JSON.stringify([packageId, entry.targetId, result.packageRevision,
                            knowledge.map(projection => [projection.key.capability, projection.revision])])}
                        client={client} packageId={packageId} targetId={entry.targetId}
                        packageRevision={result.packageRevision} onInspectTarget={inspectGraphTarget} /> : null}
                    <View style={styles.metadata}>
                        <Button size="compact" label="Dictionary source" variant="media"
                            accessibilityState={{ expanded: showSource }} onPress={() => setShowSource(v => !v)} />
                    </View>
                    {showSource ? <>
                        <Text tone="media" muted variant="caption" selectable>{entry.attribution}</Text>
                        {entry.senses?.map((sense, senseIndex) => <Text key={senseIndex} tone="media" muted variant="caption" selectable>{sense.labels.join(' · ')}</Text>)}
                    </> : null}
                    </> : null}
                {materialContent && !readOnlySourceReason ? <Dialog open={captureOpen} onOpenChange={setCaptureOpen} title="Capture Material"
                    focusTarget={() => actionTriggers.current.get('edit-before-capture') ?? knowledgeTrigger.current}>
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
        borderTopWidth: 1, borderTopColor: theme.media.border, paddingTop: theme.spacing.compact, gap: theme.spacing.small
    }, sense: {
        gap: 0
    }, definitionRow: {
        flexDirection: 'row', alignItems: 'flex-start', gap: theme.spacing.small, marginLeft: -theme.spacing.medium
    }, definitionText: {
        flex: 1, minWidth: 0
    },
    metadata: {
        flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: theme.spacing.small
    }, tags: {
        flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.tiny, flexShrink: 1
    }, tag: {
        // A long label wraps inside a narrow panel instead of running past its edge.
        maxWidth: '100%'
    }, alternatives: {
        flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small
    }, pills: {
        flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small
    }, adjustment: {
        gap: theme.spacing.small
    }
}));
