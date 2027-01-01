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
import { text, type Phrase } from '@mlearn/texts';

/** The address shape the runtime accepts: a site root, nothing after the host. The runtime still decides. */
const siteAddress = /^https?:\/\/[^\s/?#@]+\/?$/i;
const addressHint = text('managed.addressHelp');

type Failed = { readonly at: string; readonly message: Phrase };

function shared({ completion, performance, detail }: ManagedAccount): Phrase {
  const [first, second] = [completion ? text('managed.completion') : null, performance ? text(detail ? 'managed.resultsAndAttempts' : 'managed.summaryResults') : null]
    .filter(part => part !== null);
  return first && second ? text('managed.sharedBoth', { first, second }) : first ?? text('managed.nothing');
}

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
      () => { if (active) setError({ at: 'list', message: text('managed.lost') }); })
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
        ? text('managed.denied')
        : text('managed.unreachable') });
    } finally { setBusy(null); }
  }
  function connect() {
    if (!siteAddress.test(issuer.trim())) { setError({ at: 'connect', message: addressHint }); return; }
    void apply({ kind: 'connect', issuer: issuer.trim(), token: token.trim() }, 'connect');
  }
  const errorAt = (at: string) => error?.at === at ? <Text accessibilityRole="alert">{error.message}</Text> : null;

  return <>
    {error?.at === 'list' ? <FailureNotice message={error.message}>
      <Button label={text('action.retry')} accessibilityLabel={text('managed.retry')} variant="secondary" onPress={() => setReload(value => value + 1)} />
    </FailureNotice> : null}
    {accounts.map(account => <Section key={account.id} title={account.institution}>
      <Facts facts={[
        { label: text('managed.account'), value: text('managed.learner', { address: account.issuer }) },
        { label: text('managed.assignments'), value: text('managed.completed', { done: account.assignments.filter(a => a.completed).length, all: account.assignments.length }) },
        { label: text('managed.shared'), value: shared(account) },
        { label: text('managed.private'), value: text('managed.privateHelp') },
        { label: text('managed.requiredPackages'), value: String(account.required.length) },
        { label: text('managed.provider'), value: text('managed.thisDevice') },
        { label: text('managed.pending'), value: String(account.pending), testID: `managed-pending-${account.institution}` },
      ]} />
      {account.performance ? <SettingRow label={text('managed.shareDetails')}>
        <Switch label={text('managed.shareDetails')} value={account.detail} disabled={!!busy}
          onValueChange={detail => void apply({ kind: 'consent', id: account.id, detail }, account.id)} />
      </SettingRow> : null}
      <SettingActions>
        <Button label={text('sync.now')} variant="secondary" busy={busy === 'sync'} disabled={!!busy} onPress={() => void apply({ kind: 'sync', id: account.id }, account.id)} />
        <Dialog title={text('managed.disconnectNamed', { institution: account.institution })}
          description={text('managed.disconnectHelp')}
          open={leaving === account.id} onOpenChange={open => setLeaving(open ? account.id : null)}
          trigger={<Button label={text('managed.disconnect')} variant="quiet" disabled={!!busy} />}>
          <Button label={text('managed.disconnect')} tone="negative" busy={busy === 'disconnect'} disabled={!!busy}
            onPress={() => void apply({ kind: 'disconnect', id: account.id }, account.id)} />
        </Dialog>
      </SettingActions>
      {errorAt(account.id)}
    </Section>)}
    <Section title={text('managed.connectOne')}>
      <SettingField label={text('managed.address')} value={issuer} onChangeText={setIssuer} autoCapitalize="none" autoCorrect={false}
        maxLength={1024} placeholder={text('managed.addressExample')} />
      <SettingField label={text('managed.token')} value={token} onChangeText={setToken} secureTextEntry autoCapitalize="none" autoCorrect={false} maxLength={4096}
        help={text('managed.connectHelp')} />
      <SettingActions><Button label={text('managed.connect')} busy={busy === 'connect'} disabled={!issuer.trim() || !token.trim() || !!busy}
        accessibilityHint={!issuer.trim() || !token.trim() ? text('managed.needsBoth') : undefined}
        onPress={connect} /></SettingActions>
      {errorAt('connect')}
    </Section>
  </>;
}
