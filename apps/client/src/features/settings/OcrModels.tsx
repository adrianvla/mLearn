import { useCallback, useEffect, useRef, useState } from 'react';
import { AppState } from 'react-native';
import { useFocusEffect } from 'expo-router';
import type { PackageInstallStatus } from '@mlearn/contracts';
import { follow, type NextChange } from '@mlearn/runtime-client';
import type { useRuntime } from '../../bootstrap/RuntimeProvider';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { Progress } from '@mlearn/ui/progress';
import { Row, Stack, SettingRow } from '@mlearn/ui/layout';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { useDeveloperMode } from '../../bootstrap/presentationPreferences';

const phases = {
    downloading: text('package.downloading'),
    validating: text('ocr.checkingDownload'),
    succeeded: text('package.installed'),
    failed: text('package.failed'),
    cancelled: text('state.cancelled'),
} satisfies Record<PackageInstallStatus['phase'], Phrase>;

type Models = NonNullable<Extract<ReturnType<typeof useRuntime>, { available: true }>['ocrModels']>;
export function OcrModels({ client, models }: { readonly client: NextChange; readonly models: Models }) {
    const [developerMode] = useDeveloperMode();
    // Catalog labels name the recognition engines; that is diagnostic detail outside Developer mode.
    const name = (model: { readonly label: string }, index: number): Said => developerMode ? model.label
        : inventory && inventory.items.length > 1 ? text('ocr.modelNumbered', { number: index + 1 }) : text('ocr.model');
    const [focused, setFocused] = useState(false);
    useFocusEffect(useCallback(() => { setFocused(true); return () => setFocused(false); }, []));
    const [foreground, setForeground] = useState(AppState.currentState === 'active');
    const [inventory, setInventory] = useState<Awaited<ReturnType<Models['list']>> | null>(null);
    const [status, setStatus] = useState<PackageInstallStatus | null>(null);
    const [pending, setPending] = useState<{ id: string; kind: string } | null>(null);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<Failure | null>(null);
    const [reload, setReload] = useState(0);
    const [removing, setRemoving] = useState<string | null>(null);
    const [cancelling, setCancelling] = useState(false);
    const [result, setResult] = useState<{ id: string; value: Awaited<ReturnType<Models['test']>> } | null>(null);
    const alive = useRef(true), running = useRef(false), cancelLock = useRef(false);
    const enabled = focused && foreground;
    const active = status?.phase === 'downloading' || status?.phase === 'validating';
    useEffect(() => {
        if (!active) { cancelLock.current = false; setCancelling(false); }
    }, [active]);
    useEffect(() => {
        alive.current = true;
        const subscription = AppState.addEventListener('change', state => setForeground(state === 'active'));
        return () => { alive.current = false; subscription.remove(); };
    }, []);
    useEffect(() => {
        if (!enabled) return;
        let current = true;
        setLoading(true);
        void models.list().then(value => {
            if (current) { setInventory(value); setStatus(value.installation); }
        }).catch((cause: unknown) => {
            if (current) setError(failure(cause, text('ocr.lost')));
        }).finally(() => { if (current) setLoading(false); });
        return () => { current = false; };
    }, [models, enabled, reload]);
    useEffect(() => {
        if (!enabled) return;
        const left = new AbortController();
        void follow(client, 'recognition_models', models.status, {
            signal: left.signal,
            told: value => { setStatus(value); },
            failed: cause => setError(failure(cause, text('ocr.progressLost'))),
            recovered: () => setError(null),
        });
        return () => left.abort();
    }, [client, models, enabled, reload]);
    async function run(id: string, kind: string, action: () => Promise<void>) {
        if (running.current) return;
        running.current = true; setPending({ id, kind }); setError(null); setResult(null);
        try { await action(); }
        catch (cause) { if (alive.current) setError(failure(cause, kind === 'install' ? text('ocr.modelNotInstalled') : kind === 'remove' ? text('ocr.notRemoved') : text('ocr.notTested'))); }
        finally {
            running.current = false;
            if (alive.current) { setPending(null); setReload(value => value + 1); }
        }
    }
    async function cancel() {
        if (cancelLock.current) return;
        cancelLock.current = true; setCancelling(true);
        try { const value = await models.cancel(); if (alive.current) setStatus(value); }
        catch (cause) {
            cancelLock.current = false;
            if (alive.current) { setCancelling(false); setError(failure(cause, text('ocr.notCancelled'))); }
        }
    }
    return <Stack>
        {error ? null : <Row><Button label={text('ocr.refresh')} variant="secondary" disabled={loading}
            onPress={() => { setError(null); setReload(value => value + 1); }} /></Row>}
        {loading ? <Text variant="caption" accessibilityLiveRegion="polite">{text('ocr.checking')}</Text> : null}
        {inventory?.catalogReason ? <FailureNotice message={text('ocr.noDownloads')}
            detail={inventory.catalogReason} /> : null}
        {error ? <FailureNotice message={error.message} detail={error.detail}>
            <Button label={text('action.retry')} accessibilityLabel={text('ocr.retry')} variant="secondary" disabled={loading}
                onPress={() => { setError(null); setReload(value => value + 1); }} />
        </FailureNotice> : null}
        {inventory && !inventory.items.length ? <Text>{text('ocr.none')}</Text> : null}
        {inventory?.items.map((model, index) => <SettingRow key={model.id} label={name(model, index)} description={<>
            {developerMode ? <Text variant="detail" muted selectable>{text('ocr.modelDetails', { target: model.target, size: model.bytes })}</Text> : null}
            <Text variant="caption" tone={model.installed ? 'success' : undefined}>
                {text(!model.installed ? 'ocr.notInstalled' : model.installedRevision !== model.revision ? 'ocr.updateAvailable' : 'package.installed')}
            </Text>
            {/* Before installation its resources are expectedly absent; only an installed model can be unusable. */}
            {model.installed && model.reason ? <FailureNotice message={text('ocr.unusable')} detail={model.reason} /> : null}
            {result?.id === model.id ? <>
                {developerMode ? <Text variant="caption" accessibilityLiveRegion="polite">
                    {text('ocr.testResult', { regions: result.value.detectedRegions, time: result.value.elapsedMs })}
                </Text> : null}
                {result.value.isRight ? null : <FailureNotice message={text('ocr.readsWrong')} />}
                {result.value.rawRecognition ? <Text selectable>{result.value.rawRecognition}</Text> : null}
            </> : null}
        </>}>
            <Row>
                {!model.installed || model.installedRevision !== model.revision ? <Button
                    label={model.installed ? text('ocr.update') : text('ocr.install')}
                    accessibilityLabel={text(model.installed ? 'package.updateNamed' : 'package.installNamed', { package: name(model, index) })} variant="secondary"
                    busy={pending?.id === model.id && pending.kind === 'install'} disabled={pending !== null || active}
                    onPress={() => void run(model.id, 'install', () => models.install(model.id))} /> : null}
                {model.installed ? <>
                    <Button label={text('ocr.testOne')} accessibilityLabel={text('ocr.test', { model: name(model, index) })} variant="secondary"
                        busy={pending?.id === model.id && pending.kind === 'test'} disabled={pending !== null || active}
                        onPress={() => void run(model.id, 'test', async () => {
                            const value = await models.test(model.id);
                            if (alive.current) setResult({ id: model.id, value });
                        })} />
                    <Dialog title={text('ocr.removeTitle')} description={text('ocr.removeHelp', { model: name(model, index) })}
                        open={removing === model.id} onOpenChange={open => setRemoving(open ? model.id : null)}
                        trigger={<Button label={text('ocr.remove')} accessibilityLabel={text('package.removeNamed', { package: name(model, index) })} variant="quiet" disabled={pending !== null || active} />}>
                        <Button label={text('ocr.removeConfirm')} tone="negative" onPress={() => {
                            setRemoving(null); void run(model.id, 'remove', () => models.remove(model.id));
                        }} />
                    </Dialog>
                </> : null}
            </Row>
        </SettingRow>)}
        {/* A finished install is shown by its model row; this row reports work in progress or a failure. */}
        {status && status.phase !== 'succeeded' ? <SettingRow label={(() => {
            const index = inventory?.items.findIndex(model => model.id === status.command.packageId) ?? -1;
            return inventory && index >= 0 ? name(inventory.items[index], index) : text('ocr.model');
        })()}
            description={<>
                <Text variant="caption" accessibilityLiveRegion="polite">{phases[status.phase]}</Text>
                {active ? <Progress label={text('ocr.installation')} value={status.totalBytes && status.totalBytes > 0
                    ? status.downloadedBytes / status.totalBytes * 100 : undefined} /> : null}
                {status.phase === 'failed' ? <FailureNotice message={text('ocr.failed')} detail={status.message} /> : null}
            </>}>
            {active ? <Button label={cancelling ? text('ocr.cancelRequested') : text('ocr.cancel')}
                accessibilityLabel={text('ocr.cancel')} variant="secondary" disabled={cancelling}
                onPress={() => void cancel()} /> : null}
        </SettingRow> : null}
    </Stack>;
}
