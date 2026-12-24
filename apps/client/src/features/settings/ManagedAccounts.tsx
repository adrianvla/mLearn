import { useEffect, useState } from 'react';
import type { ManagedAccount, ManagedAction } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Facts, Section, SettingActions, SettingRow } from '@mlearn/ui/layout';
import { Switch } from '@mlearn/ui/switch';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Dialog } from '@mlearn/ui/dialog';
import { Text } from '@mlearn/ui/text';
import { SettingField } from '@mlearn/ui/text-field';

/** The address shape the runtime accepts: a site root, nothing after the host. The runtime still decides. */
const siteAddress = /^https?:\/\/[^\s/?#@]+\/?$/i;
const addressHint = 'Enter the institution’s address, like https://school.example.';

type Failed = { readonly at: string; readonly message: string };

export function ManagedAccounts({ client }: { client: RuntimeClient }) {
  const [issuer, setIssuer] = useState('');
  const [token, setToken] = useState('');
  const [accounts, setAccounts] = useState<ManagedAccount[]>([]);
  const [busy, setBusy] = useState<ManagedAction['kind'] | null>('list');
  const [error, setError] = useState<Failed | null>(null);
  const [leaving, setLeaving] = useState<string | null>(null);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let active = true;
    setBusy('list'); setError(null);
    client.managed().then(value => { if (active) setAccounts(value); },
      () => { if (active) setError({ at: 'list', message: 'Accounts couldn’t be loaded.' }); })
      .finally(() => { if (active) setBusy(null); });
    return () => { active = false; };
  }, [client, reload]);

  async function apply(action: ManagedAction, at: string) {
    setBusy(action.kind); setError(null); setLeaving(null);
    try {
      setAccounts(await client.managed(action));
      if (action.kind === 'connect') { setToken(''); setIssuer(''); }
    } catch (cause) {
      setError({ at, message: cause instanceof RuntimeError && cause.code === 'invalid_request'
        ? 'Access denied. Check your institution address and access token.'
        : 'Couldn’t reach the institution. Try again when connected.' });
    } finally { setBusy(null); }
  }
  function connect() {
    if (!siteAddress.test(issuer.trim())) { setError({ at: 'connect', message: addressHint }); return; }
    void apply({ kind: 'connect', issuer: issuer.trim(), token: token.trim() }, 'connect');
  }
  const errorAt = (at: string) => error?.at === at ? <Text accessibilityRole="alert">{error.message}</Text> : null;

  return <>
    {error?.at === 'list' ? <FailureNotice message={error.message}>
      <Button label="Retry" accessibilityLabel="Retry loading accounts" variant="secondary" onPress={() => setReload(value => value + 1)} />
    </FailureNotice> : null}
    {accounts.map(account => <Section key={account.id} title={account.institution}>
      <Facts facts={[
        { label: 'Account', value: `Learner · ${account.issuer}` },
        { label: 'Assignments', value: `${account.assignments.filter(a => a.completed).length} of ${account.assignments.length} complete` },
        { label: 'Shared', value: [account.completion && 'Completion', account.performance && (account.detail ? 'Results and attempts' : 'Summary results')].filter(Boolean).join(' · ') || 'Nothing' },
        { label: 'Private', value: 'Personal Material, conversations and other Knowledge' },
        { label: 'Required packages', value: String(account.required.length) },
        { label: 'Provider', value: 'This device' },
        { label: 'Pending reports', value: String(account.pending), testID: `managed-pending-${account.institution}` },
      ]} />
      {account.performance ? <SettingRow label="Share attempt details">
        <Switch label="Share attempt details" value={account.detail} disabled={!!busy}
          onValueChange={detail => void apply({ kind: 'consent', id: account.id, detail }, account.id)} />
      </SettingRow> : null}
      <SettingActions>
        <Button label="Sync now" variant="secondary" busy={busy === 'sync'} disabled={!!busy} onPress={() => void apply({ kind: 'sync', id: account.id }, account.id)} />
        <Dialog title={`Disconnect ${account.institution}?`}
          description="It stops receiving your completion and results. Your own Material, conversations and Knowledge stay on this device."
          open={leaving === account.id} onOpenChange={open => setLeaving(open ? account.id : null)}
          trigger={<Button label="Disconnect" variant="quiet" disabled={!!busy} />}>
          <Button label="Disconnect" tone="negative" busy={busy === 'disconnect'} disabled={!!busy}
            onPress={() => void apply({ kind: 'disconnect', id: account.id }, account.id)} />
        </Dialog>
      </SettingActions>
      {errorAt(account.id)}
    </Section>)}
    <Section title="Connect an institution">
      <SettingField label="Institution address" value={issuer} onChangeText={setIssuer} autoCapitalize="none" autoCorrect={false}
        maxLength={1024} placeholder="https://school.example" />
      <SettingField label="Access token" value={token} onChangeText={setToken} secureTextEntry autoCapitalize="none" autoCorrect={false} maxLength={4096}
        help="Connecting installs the institution’s language packages and shares assignment completion and summary results." />
      <SettingActions><Button label="Connect" busy={busy === 'connect'} disabled={!issuer.trim() || !token.trim() || !!busy}
        accessibilityHint={!issuer.trim() || !token.trim() ? 'Enter the address and access token first.' : undefined}
        onPress={connect} /></SettingActions>
      {errorAt('connect')}
    </Section>
  </>;
}
