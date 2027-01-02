import { useRef, useState } from 'react';
import type { PackageInstallPhase, PackageSummary, Snapshot } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Progress } from '@mlearn/ui/progress';
import { Dialog } from '@mlearn/ui/dialog';
import { Row, Stack, SettingRow } from '@mlearn/ui/layout';
import type { usePackageInstall } from './usePackageInstall';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { explained, failure, type Failure } from '../failure';
import { forgetLanguages } from '../linguistic';
import { WritingScope } from '@mlearn/ui/writing';
import { text, type Phrase } from '@mlearn/texts';

/** The release part of a package version; data-build metadata is not shown to learners. */
export function releaseVersion(version: string) {
  return version.split(/[-+]/)[0];
}

const phases = {
  downloading: text('package.downloading'),
  validating: text('package.validating'),
  succeeded: text('package.installed'),
  failed: text('package.failed'),
  cancelled: text('state.cancelled'),
} satisfies Record<PackageInstallPhase, Phrase>;

export function LanguagePackageInstall({ client, snapshot, install, onRemoved }: {
  readonly client: RuntimeClient;
  readonly snapshot: Snapshot;
  readonly install: ReturnType<typeof usePackageInstall>;
  readonly onRemoved: () => Promise<void>;
}) {
  const [removing, setRemoving] = useState<string | null>(null);
  const [removal, setRemoval] = useState<{ readonly id: string; readonly busy: boolean; readonly error: Failure | null } | null>(null);
  async function remove(id: string) {
    setRemoving(null);
    setRemoval({ id, busy: true, error: null });
    try {
      await client.removePackage(id);
      forgetLanguages();
      await onRemoved();
      setRemoval(null);
    } catch (cause: unknown) {
      setRemoval({ id, busy: false, error: failure(cause, text('package.notRemoved')) });
    }
  }
  const [catalog, setCatalog] = useState<PackageSummary[]>([]);
  const [catalogError, setCatalogError] = useState<Failure | null>(null);
  const [checking, setChecking] = useState(false);
  const checkingRef = useRef(false);
  const status = install.status;
  const installedLanguages = snapshot.installedPackages.filter(item => item.capabilities.includes('read'));
  const active = status?.phase === 'downloading' || status?.phase === 'validating';
  const retryable = status?.phase === 'failed' || status?.phase === 'cancelled';
  const packageName = catalog.find(item => item.id === install.command?.packageId)?.displayName
    ?? snapshot.installedPackages.find(item => item.id === install.command?.packageId)?.displayName
    ?? text('package.one');

  async function checkCatalog() {
    if (checkingRef.current) return;
    checkingRef.current = true;
    setChecking(true);
    try {
      setCatalog((await client.availablePackages()).filter(item => item.capabilities.includes('read')));
      setCatalogError(null);
    } catch (cause: unknown) {
      setCatalogError(failure(cause, text('package.notChecked')));
    } finally { checkingRef.current = false; setChecking(false); }
  }

  // A failed job is reported once with Retry beside it; the submit error is the same failure.
  const failedHere = status?.phase === 'failed' && status.command.commandId === install.command?.commandId;
  // A damaged one has its own row above, with the press that installs it again.
  const isDamaged = (id: string) => snapshot.packageIssues?.some(issue => issue.packageId === id);
  const listed = [...installedLanguages, ...catalog.filter(item => !isDamaged(item.id) && !installedLanguages.some(value => value.id === item.id))];
  // A failed or cancelled job of a listed package is shown in that package's row, Retry in place of Install.
  const retryIn = retryable && status && listed.some(item => item.id === status.command.packageId) ? status.command.packageId : null;
  const busyReason = active || install.submitting ? text('package.waitForOther') : undefined;
  return <Stack>
    {!snapshot.catalogConfigured ? <Text muted>{text('package.noDownloads')}</Text>
      : catalogError ? null : <Row>
        <Button label={checking ? text('package.checking') : text('package.check')} variant="secondary"
          disabled={checking || active || install.submitting} tooltip={busyReason} accessibilityHint={busyReason}
          onPress={() => void checkCatalog()} />
      </Row>}
    {catalogError && <FailureNotice message={catalogError.message} detail={catalogError.detail}>
      <Button label={text('action.retry')} accessibilityLabel={text('package.retryCheck')} variant="secondary" disabled={checking}
        onPress={() => void checkCatalog()} />
    </FailureNotice>}
    {install.command && status?.phase !== 'succeeded' && retryIn === null && <SettingRow label={packageName} description={<>
        {failedHere ? null : <Text accessibilityLiveRegion="polite">{status ? phases[status.phase] : text('state.starting')}</Text>}
        {active && <Progress label={text('package.progress', { package: packageName })}
          value={status.totalBytes !== null && status.totalBytes > 0
            ? status.downloadedBytes / status.totalBytes * 100 : undefined} />}
        {failedHere && <FailureNotice {...status.failure ? explained(status.failure, text('package.notInstalled')) : { message: text('package.notInstalled'), detail: null }}>
          <Button label={text('action.retry')} accessibilityLabel={text('package.retryInstalling', { package: packageName })} variant="secondary" disabled={!install.canStart}
            onPress={() => install.start(status.command.packageId)} />
        </FailureNotice>}
        {active && install.cancelRequested === status.command.commandId && <Text variant="caption">{text('state.cancelling')}</Text>}
      </>}>
      <Row>
        {active && <Button label={install.cancelError ? text('package.retryCancel') : text('package.cancel')} variant="secondary"
          disabled={install.cancelRequested === status.command.commandId && !install.cancelError}
          onPress={() => void install.cancel()} />}
        {retryable && !failedHere && <Button label={text('package.retry')} variant="secondary" disabled={!install.canStart}
          onPress={() => install.start(status.command.packageId)} />}
      </Row>
    </SettingRow>}
    {install.installError && !failedHere && <FailureNotice message={install.installError.message} detail={install.installError.detail}>
      {install.canReplay && <Button label={text('package.replay')} variant="secondary" onPress={install.replay} />}
    </FailureNotice>}
    {!install.installError && install.canReplay && <Row><Button label={text('package.replay')} variant="secondary" onPress={install.replay} /></Row>}
    {install.cancelError && <FailureNotice message={install.cancelError.message} detail={install.cancelError.detail} />}
    {install.readError && <FailureNotice message={install.readError.message} detail={install.readError.detail}>
      <Button label={text('package.retryStatus')} variant="secondary" onPress={install.retryRead} />
    </FailureNotice>}
    {install.refreshError && <FailureNotice message={install.refreshError.message} detail={install.refreshError.detail}>
      <Button label={text('package.reload')} variant="secondary" onPress={install.retryRefresh} />
    </FailureNotice>}
    {listed.map(item => {
      const current = installedLanguages.find(value => value.id === item.id);
      const installed = current !== undefined;
      const available = catalog.find(value => value.id === item.id);
      // An installed package is offered again only when the catalog has a different release.
      const retrying = retryIn === item.id;
      const offered = available !== undefined && (!current || available.version !== current.version) && !retrying;
      return <WritingScope.Provider key={item.id} value={item.writing ?? null}><SettingRow label={item.displayName ?? text('package.unnamed')} description={
          <>
          <Text variant="detail" muted>{text('package.version', { version: releaseVersion(item.version) ?? '' })}</Text>
          {retrying && failedHere ? <FailureNotice {...status.failure ? explained(status.failure, text('package.notInstalled')) : { message: text('package.notInstalled'), detail: null }} /> : null}
          {retrying && !failedHere ? <Text variant="detail" accessibilityLiveRegion="polite">{phases.cancelled}</Text> : null}
          {removal?.id === item.id && removal.error ? <FailureNotice message={removal.error.message} detail={removal.error.detail}>
            <Button label={text('action.retry')} accessibilityLabel={text('package.retryRemoving', { package: item.displayName ?? text('package.oneInside') })} variant="secondary"
              onPress={() => void remove(item.id)} />
          </FailureNotice> : null}
        </>
        }>
        <Row>
          {installed ? <Text variant="detail" tone="success"
            accessibilityLabel={text('package.isInstalled', { package: item.displayName ?? text('package.one') })}>{text('package.installed')}</Text> : null}
          {offered ? <Button label={text(installed ? 'package.updateNamed' : 'package.installNamed', { package: item.displayName ?? text('package.oneInside') })}
            variant="secondary" disabled={!snapshot.catalogConfigured || !install.canStart} tooltip={busyReason} accessibilityHint={busyReason}
            onPress={() => install.start(item.id)} /> : null}
          {retrying ? <Button label={text('package.retry')} variant="secondary" disabled={!install.canStart}
            onPress={() => install.start(item.id)} /> : null}
          {installed && snapshot.catalogConfigured ? <Dialog title={text('package.remove')}
            description={text('package.removeHelp', { package: item.displayName ?? text('package.thisOne') })}
            open={removing === item.id} onOpenChange={open => setRemoving(open ? item.id : null)}
            trigger={<Button label={text('action.remove')} accessibilityLabel={text('package.removeNamed', { package: item.displayName ?? text('package.oneInside') })} variant="quiet"
              busy={removal?.id === item.id && removal.busy} disabled={active || install.submitting || removal?.busy === true} />}>
            <Button label={text('package.removeConfirm')} tone="negative" onPress={() => void remove(item.id)} />
          </Dialog> : null}
        </Row>
      </SettingRow></WritingScope.Provider>;
    })}
  </Stack>;
}
