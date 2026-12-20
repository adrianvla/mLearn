import { useEffect, useState } from 'react';
import type { ManagedAccount, ManagedAction } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { Facts, Row, Section } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';

export function ManagedAccounts({ client }: { client: RuntimeClient }) {
  const [issuer, setIssuer] = useState('');
  const [token, setToken] = useState('');
  const [accounts, setAccounts] = useState<ManagedAccount[]>([]);
  const [busy, setBusy] = useState<ManagedAction['kind'] | null>('list');
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    client.managed().then(value => { if (active) setAccounts(value); },
      () => { if (active) setError('Accounts couldn’t be loaded.'); })
      .finally(() => { if (active) setBusy(null); });
    return () => { active = false; };
  }, [client]);

  async function apply(action: ManagedAction) {
    setBusy(action.kind); setError(null);
    try {
      setAccounts(await client.managed(action));
      if (action.kind === 'connect') { setToken(''); setIssuer(''); }
    } catch (cause) {
      setError(cause instanceof RuntimeError && cause.code === 'invalid_request'
        ? 'Access denied. Check your institution address and access token.'
        : 'Couldn’t reach the institution. Try again when connected.');
    } finally { setBusy(null); }
  }

  return <>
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
      <Row>
        <Button label="Sync now" variant="secondary" busy={busy === 'sync'} disabled={!!busy} onPress={() => void apply({ kind: 'sync', id: account.id })} />
        {account.performance ? <Button label={account.detail ? 'Share summaries only' : 'Share attempt details'}
          variant="secondary" disabled={!!busy} onPress={() => void apply({ kind: 'consent', id: account.id, detail: !account.detail })} /> : null}
        <Button label="Disconnect" variant="quiet" disabled={!!busy} onPress={() => void apply({ kind: 'disconnect', id: account.id })} />
      </Row>
    </Section>)}
    {error ? <Text accessibilityRole="alert">{error}</Text> : null}
    <Section title="Connect an institution">
      <TextField label="Institution address" value={issuer} onChangeText={setIssuer} autoCapitalize="none" autoCorrect={false} maxLength={1024} />
      <TextField label="Access token" value={token} onChangeText={setToken} secureTextEntry autoCapitalize="none" autoCorrect={false} maxLength={4096} />
      <Text muted variant="caption">Connecting installs required language packages and shares assignment completion and summary results.</Text>
      <Row><Button label="Connect" busy={busy === 'connect'} disabled={!issuer.trim() || !token.trim() || !!busy}
        onPress={() => void apply({ kind: 'connect', issuer: issuer.trim(), token: token.trim() })} /></Row>
    </Section>
  </>;
}
