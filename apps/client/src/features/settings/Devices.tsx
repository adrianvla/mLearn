import { useEffect, useRef, useState } from 'react';
import type { DeviceCommand, DeviceConflict, DeviceStatus } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Row, Section, SettingActions, SettingRow } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { SettingField } from '@mlearn/ui/text-field';
import { follow, type RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase } from '@mlearn/texts';

const conflictKind: Record<DeviceConflict['kind'], Phrase> = {
  knowledge: text('place.knowledge'), material: text('place.material'), review: text('place.review'), other: text('devices.otherChange'),
};
const conflictReason: Record<DeviceConflict['reason'], Phrase> = {
  superseded: text('devices.superseded'),
  diverged: text('devices.diverged'),
  unavailable: text('devices.waits'),
  newer: text('devices.newer'),
};

/** The runtime tells times in UTC; the learner reads them by their own clock. */
const localTime = (at: string) => Date.parse(`${at.replace(' ', 'T')}Z`);
/** Between answers given apart the clocks decide, so a device whose clock is off says by how much. */
function clockText(ahead: number) {
  const minutes = Math.abs(ahead);
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
  const [first, second] = [days ? text('devices.days', { days }) : null, hours ? text('devices.hours', { hours }) : null,
    minutes % 60 ? text('devices.minutes', { minutes: minutes % 60 }) : null].filter(part => part !== null);
  const by = first && second ? text('devices.twoParts', { first, second }) : first ?? text('devices.minutes', { minutes: 0 });
  return text(ahead > 0 ? 'devices.clockAhead' : 'devices.clockBehind', { by });
}

export function Devices({ client }: { client: RuntimeClient }) {
  const [state, setState] = useState<DeviceStatus>();
  const [address, setAddress] = useState('');
  const [pin, setPin] = useState('');
  const [peer, setPeer] = useState<string | null>(null);
  const [relay, setRelay] = useState<string | null>(null);
  const [busy, setBusy] = useState<DeviceCommand['kind'] | null>(null);
  const [searched, setSearched] = useState(false);
  const [failed, setFailed] = useState(false);
  const [otherVersion, setOtherVersion] = useState(false);
  // An invitation the other device closed without pairing: its PIN was used (wrong) or it expired.
  const [spent, setSpent] = useState(false);
  const [unread, setUnread] = useState(false);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let active = true;
    setUnread(false);
    void client.devices({ kind: 'status' }).then(s => { if (active) setState(s); })
      .catch(() => { if (active) setUnread(true); });
    return () => { active = false; void client.devices({ kind: 'cancel' }).catch(() => {
      // The native invitation also expires independently on host teardown.
    }); };
  }, [client, reload]);
  const open = state?.port ?? null;
  const connecting = !!address && (!!peer || pin.length === 8);
  const invited = useRef<DeviceStatus['peers']>([]);
  useEffect(() => {
    if (open === null) return;
    const left = new AbortController();
    // The other device completes the invitation; follow it until it closes or expires.
    void follow(client, 'devices', () => client.devices({ kind: 'status' }), {
      signal: left.signal,
      told: s => {
        setOtherVersion(s.otherVersion);
        setState(s);
        if (s.address) return;
        // A pairing that went through adds a peer or records its sync; anything else closed unused.
        if (!s.peers.some(p => invited.current.find(o => o.id === p.id)?.lastSync !== p.lastSync)) setSpent(true);
        return 'done';
      },
      failed: () => setFailed(true),
      recovered: () => setFailed(false),
    });
    return () => left.abort();
  }, [client, open]);
  async function run(command: DeviceCommand) {
    setBusy(command.kind);
    setFailed(false);
    setSpent(false);
    setOtherVersion(false);
    setSearched(false);
    try {
      const next = await client.devices(command);
      invited.current = next.peers;
      setState(next);
      setOtherVersion(next.otherVersion);
      if (command.kind === 'discover') setSearched(true);
      if (command.kind === 'set_relay') setRelay(null);
      if (command.kind === 'connect' || command.kind === 'unpair') {
        setPeer(null);
        setAddress('');
      }
    } catch { setFailed(true); }
    finally { setPin(''); setBusy(null); }
  }
  return <>
    <Section title={text('devices.localSync')}>
      {!state && unread ? <FailureNotice message={text('devices.lost')}>
        <Button label={text('action.retry')} accessibilityLabel={text('devices.retry')} variant="secondary" onPress={() => setReload(value => value + 1)} />
      </FailureNotice> : null}
      {otherVersion ? <Text accessibilityRole="alert">{text('devices.otherVersion')}</Text>
        : spent ? <Text accessibilityRole="alert">{text('devices.pinSpent')}</Text>
        : failed || state?.failed ? <Text accessibilityRole="alert">{text('devices.connectionFailed')}</Text> : null}
      {state?.address ? <>
        <SettingRow label={state.address} description={<Text muted variant="detail">{text('devices.openForTwoMinutes')}</Text>}>
          {state.pin ? <Text testID="device-pin" variant="heading">{state.pin}</Text> : <Text>{text('devices.waiting')}</Text>}
        </SettingRow>
        <SettingActions><Button label={text('action.cancel')} variant="secondary" disabled={busy !== null} onPress={() => void run({ kind: 'cancel' })} /></SettingActions>
      </> : state ? <>
        <SettingRow label={state.name} description={<Text muted variant="detail">{text('devices.whatSyncs')}</Text>}>
          <Button label={peer ? text('devices.allow') : text('devices.showPin')} variant={connecting ? 'secondary' : undefined} disabled={busy !== null} onPress={() => void run({ kind: 'receive', peer })} />
        </SettingRow>
        <SettingRow label={text('devices.other')}>
          <Button label={text('devices.findNearby')} busy={busy === 'discover'} disabled={busy !== null} variant="secondary" onPress={() => void run({ kind: 'discover' })} />
        </SettingRow>
        {searched && !state.nearby.length ? <Text muted variant="detail">{text('devices.noneNearby')}</Text> : null}
        {state.nearby.map(a => <Button key={a} label={a} variant="secondary" onPress={() => setAddress(a)} />)}
        <SettingField label={text('devices.address')} value={address} onChangeText={setAddress} maxLength={64} autoCorrect={false} />
        {!peer ? <SettingField label={text('devices.pin')} value={pin} onChangeText={setPin} maxLength={8} keyboardType="number-pad" secureTextEntry /> : null}
        <SettingActions>
          {connecting ? <Button label={peer ? text('sync.now') : text('devices.pairAndSync')} disabled={busy !== null}
            onPress={() => void run({ kind: 'connect', address: address.trim(), peer, pin: peer ? null : pin })} /> : null}
          {peer ? <Button label={text('devices.pairAnother')} variant="secondary" onPress={() => setPeer(null)} /> : null}
        </SettingActions>
      </> : null}
    </Section>
    {state?.peers.length ? <Section title={text('devices.paired')}>
      {state.warnLimit ? <Text>{text('devices.tooMany')}</Text> : null}
      {state.peers.map(p => <SettingRow key={p.id} label={p.name ?? text('devices.pairedOne')}
        description={<>
          <Text muted variant="detail">{p.lastSync ? text('devices.lastSync', { at: localTime(p.lastSync) }) : text('devices.notSynced')}</Text>
          {p.unconfirmed ? <Text muted variant="detail">{text('devices.waitsAtRelay')}</Text> : null}
          {p.clockAhead === null ? null : <Text variant="detail">{clockText(p.clockAhead)}</Text>}
        </>}>
        {!state.address ? <Row>
          <Button label={peer === p.id ? text('state.selected') : text('action.select')} variant="secondary" disabled={busy !== null}
            accessibilityState={{ selected: peer === p.id }} onPress={() => setPeer(p.id)} />
          <Button label={text('devices.unpair')} variant="secondary" disabled={busy !== null} onPress={() => void run({ kind: 'unpair', peer: p.id })} />
        </Row> : null}
      </SettingRow>)}
    </Section> : null}
    {state ? <Section title={text('relay.title')}>
      <SettingField label={text('relay.address')} value={relay ?? state.relay ?? ''} onChangeText={setRelay} maxLength={256}
        autoCorrect={false} autoCapitalize="none" placeholder={text('relay.addressExample')}
        help={text('relay.help')} />
      <SettingActions>
        {relay !== null && relay.trim() !== (state.relay ?? '') ? <Button label={text('relay.save')} disabled={busy !== null}
          onPress={() => void run({ kind: 'set_relay', address: relay.trim() || null })} /> : null}
        {state.relay && relay === null ? <Button label={text('relay.sync')} variant="secondary" disabled={busy !== null || !state.peers.length}
          onPress={() => void run({ kind: 'relay_sync' })} /> : null}
      </SettingActions>
      {state.relay && relay === null && !state.peers.length ? <Text muted variant="detail">{text('relay.needsDevice')}</Text> : null}
    </Section> : null}
    {state?.conflicts.length ? <Section title={text('devices.notUsed')}>
      {state.conflicts.map((c, index) => <SettingRow key={`${c.at}-${index}`} label={conflictKind[c.kind]}
        description={<Text muted variant="detail">{text('devices.conflict', { reason: conflictReason[c.reason], at: localTime(c.at) })}</Text>} />)}
    </Section> : null}
  </>;
}
