import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { OcrCorrection, OcrEvidence, OcrQuad, OcrRegion } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { text as say, type Phrase } from '@mlearn/texts';
import type { useImageReader } from './useImageReader';
import { notices } from './readerNotice';

const corners: readonly (keyof OcrQuad)[] = ['topLeft', 'topRight', 'bottomRight', 'bottomLeft'];
const coordinateLabels = [say('reader.topLeftX'), say('reader.topLeftY'), say('reader.topRightX'), say('reader.topRightY'),
    say('reader.bottomRightX'), say('reader.bottomRightY'), say('reader.bottomLeftX'), say('reader.bottomLeftY')];

/** Edits are drafts until the native revision-checked correction commits.
 * Reading evidence and loading the current version are explicit, separate acts.
 */
export function ImageRecognition({ client, reader, onClose, children }: {
    readonly client: RuntimeClient;
    readonly reader: ReturnType<typeof useImageReader>;
    readonly onClose: () => void;
    readonly children?: ReactNode;
}) {
    const [selectedKey, setSelectedKey] = useState('');
    // Correction is a deliberate act: closed until asked for; the area's corner
    // positions are a further step inside it.
    const [editing, setEditing] = useState(false);
    const [adjusting, setAdjusting] = useState(false);
    const regions = reader.pages.flatMap(item => item.page ? item.page.regions.map(region => ({
        key: JSON.stringify([item.descriptor.resourceId, region.id]), page: item.page!, region,
        pageIndex: item.descriptor.pageIndex,
    })) : []);
    const selected = regions.find(region => region.key === selectedKey) ?? regions[0];
    const identity = selected ? JSON.stringify([selected.page.sourceId, selected.page.resourceId,
        selected.page.ocrRevision, selected.region.id]) : '';
    const current = useRef(identity); current.current = identity;
    const command = useRef<OcrCorrection | null>(null);
    const lock = useRef(false);
    const [text, setText] = useState('');
    const [coordinates, setCoordinates] = useState<string[]>(Array(8).fill(''));
    const [pending, setPending] = useState(false);
    const [error, setError] = useState<Phrase | null>(null);
    const [notice, setNotice] = useState<Phrase | null>(null);
    const [evidence, setEvidence] = useState<OcrEvidence | null>(null);
    const [evidencePending, setEvidencePending] = useState(false);
    const evidenceText = useMemo(() => evidence ? JSON.stringify(evidence, null, 2) : '', [evidence]);
    function loadDraft(region: OcrRegion | undefined) {
        setText(region?.text ?? '');
        setCoordinates(region ? corners.flatMap(corner => [
            String(region.quad[corner].x * 100), String(region.quad[corner].y * 100),
        ]) : Array(8).fill(''));
    }
    useEffect(() => {
        command.current = null; lock.current = false;
        setPending(false); setError(null); setNotice(null); setEvidence(null); setEvidencePending(false);
        loadDraft(selected?.region);
    }, [identity]);
    useEffect(() => () => { current.current = ''; }, []);
    const point = (index: number) => ({ x: Number(coordinates[index]) / 100, y: Number(coordinates[index + 1]) / 100 });
    const quad = { topLeft: point(0), topRight: point(2), bottomRight: point(4), bottomLeft: point(6) };
    const finite = coordinates.every(value => value.trim() !== '' && Number.isFinite(Number(value)));
    function edited() { command.current = null; setError(null); setNotice(null); }
    async function save() {
        if (!selected || lock.current || !finite) return;
        lock.current = true; setPending(true); setError(null); setNotice(null);
        const active = () => current.current === identity;
        try {
            command.current ??= client.prepareOcrCorrection(selected.page, { ...selected.region, text, quad });
            const result = await client.correctOcr(command.current);
            if (!active()) return;
            command.current = null;
            // Preserve the explicit native correction. Automatic package
            // postprocessing must not rewrite an authored alignment/text edit.
            await reader.receive(result, true);
        } catch {
            if (active()) setError(notices.correctionFailed.message);
        } finally {
            if (active()) { lock.current = false; setPending(false); }
        }
    }
    async function loadCurrent() {
        if (!selected || lock.current) return;
        lock.current = true; setPending(true); setError(null);
        try {
            const result = await client.readOcr(selected.page.sourceId, selected.page.resourceId);
            if (current.current !== identity) return;
            if (!result) throw new Error('missing saved recognition');
            command.current = null;
            await reader.receive(result, true);
            const nextIdentity = JSON.stringify([result.sourceId, result.resourceId, result.ocrRevision, selected.region.id]);
            if (current.current === identity || current.current === nextIdentity) {
                loadDraft(result.regions.find(region => region.id === selected.region.id));
                setNotice(say('reader.savedTextReloaded'));
            }
        } catch {
            if (current.current === identity) setError(say('reader.savedTextLost'));
        } finally {
            if (current.current === identity) { lock.current = false; setPending(false); }
        }
    }
    async function inspectEvidence(revision: number) {
        if (!selected || evidencePending) return;
        setEvidencePending(true); setError(null);
        try {
            const value = await client.ocrEvidence(selected.page.sourceId, selected.page.resourceId, revision);
            if (current.current === identity) setEvidence(value);
        } catch {
            if (current.current === identity) setError(say('reader.detailsLost'));
        } finally { if (current.current === identity) setEvidencePending(false); }
    }
    return <View style={styles.panel} testID="reader-recognition-panel">
        <View style={styles.heading}>
            <View style={styles.title}><Text variant="groupTitle" accessibilityRole="header">{say('reader.options')}</Text></View>
            <Button label={say('reader.closeOptions')} icon="close" iconOnly variant="quiet" size="compact" onPress={onClose} />
        </View>
        {children}
        <Button label={say('reader.correctText')} variant="disclosure" disabled={!regions.length}
            accessibilityState={{ expanded: editing && regions.length > 0 }} onPress={() => setEditing(value => !value)} />
        {!regions.length ? <Text variant="detail" muted>{reader.recognition === 'working' ? say('reader.recognizing') : say('reader.noRecognizedText')}</Text> : null}
        {editing && regions.length ? <Select label={say('reader.textBlock')} value={selected?.key ?? ''} disabled={pending}
            options={regions.map(value => ({ value: value.key,
                label: say('reader.pageText', { page: value.pageIndex + 1, excerpt: Array.from(value.region.text).slice(0, 48).join('') }) }))}
            onValueChange={setSelectedKey} /> : null}
        {editing && selected ? <>
            <TextField label={say('reader.recognizedText')} multiline value={text} maxLength={32768} editable={!pending && !reader.recognizing}
                onChangeText={value => { edited(); setText(value); }} />
            {selected.region.candidates.length ? <Select label={say('reader.otherReadings')} value="" disabled={pending}
                placeholder={say('reader.useOtherReading')}
                options={selected.region.candidates.map((candidate, index) => ({ value: String(index),
                    label: candidate.text }))}
                onValueChange={value => {
                    const candidate = selected.region.candidates[Number(value)];
                    if (candidate) { edited(); setText(candidate.text); }
                }} /> : null}
            <Button label={say('reader.adjustArea')} variant="disclosure" size="compact" accessibilityState={{ expanded: adjusting }}
                onPress={() => setAdjusting(value => !value)} />
            {adjusting ? corners.map((corner, index) => <Row key={corner}>
                {[index * 2, index * 2 + 1].map(position => <TextField key={position} label={coordinateLabels[position]}
                    value={coordinates[position]} keyboardType="numeric" editable={!pending && !reader.recognizing} onChangeText={value => {
                        edited(); setCoordinates(previous => previous.map((coordinate, index) => index === position ? value : coordinate));
                    }} />)}
            </Row>) : null}
            <Row>
                <Button label={command.current ? say('reader.retryCorrection') : say('reader.saveCorrection')} busy={pending}
                    disabled={!finite || !!reader.recognizing} onPress={() => void save()} />
                <Button label={say('reader.reloadSavedText')} variant="secondary" disabled={pending}
                    onPress={() => void loadCurrent()} />
                <Button label={say('reader.recognizeArea')} variant="secondary" disabled={pending || !!reader.recognizing || !reader.provider}
                    onPress={() => {
                        const values = corners.map(corner => selected.region.quad[corner]);
                        const x = Math.max(0, Math.min(...values.map(point => point.x)));
                        const y = Math.max(0, Math.min(...values.map(point => point.y)));
                        const right = Math.min(1, Math.max(...values.map(point => point.x)));
                        const bottom = Math.min(1, Math.max(...values.map(point => point.y)));
                        if (right > x && bottom > y) void reader.recognize(selected.page.resourceId,
                            { x, y, width: right - x, height: bottom - y });
                        else { setAdjusting(true); setError(say('reader.areaOutside')); }
                    }} />
            </Row>
            {reader.recognizing ? <Text accessibilityLiveRegion="polite">{say('reader.recognizing')}</Text> : null}
            {error ? <Text accessibilityRole="alert">{error}</Text> : null}
            {notice ? <Text accessibilityLiveRegion="polite">{notice}</Text> : null}
            <Row>
                <Button label={say('source.details')} variant="disclosure" size="compact" busy={evidencePending}
                    accessibilityState={{ expanded: evidence !== null }}
                    onPress={() => { if (evidence) setEvidence(null); else void inspectEvidence(selected.page.ocrRevision); }} />
                {evidence?.parentRevision ? <Button label={say('reader.earlierVersion')} variant="secondary" size="compact"
                    disabled={evidencePending} onPress={() => { if (evidence.parentRevision) void inspectEvidence(evidence.parentRevision); }} /> : null}
            </Row>
            {evidence ? <Text testID="ocr-evidence" variant="detail" selectable>{evidenceText}</Text> : null}
        </> : null}
    </View>;
}
const styles = StyleSheet.create(theme => ({
    panel: { gap: theme.spacing.compact },
    heading: { flexDirection: 'row', alignItems: 'flex-start', gap: theme.spacing.small },
    title: { flex: 1, minWidth: 0 },
}));
