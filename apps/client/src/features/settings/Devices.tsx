import { useEffect, useRef, useState } from 'react';
import type { DeviceCommand, DeviceConflict, DeviceStatus } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Row, Section, SettingActions, SettingRow } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { SettingField } from '@mlearn/ui/text-field';
import { follow, type RuntimeClient } from '@mlearn/runtime-client';

const conflictKind: Record<DeviceConflict['kind'], string> = {
  knowledge: 'Knowledge', material: 'Material', review: 'Review', other: 'Other change',
};
const conflictReason: Record<DeviceConflict['reason'], string> = {
  superseded: 'Changed on both devices; the newer change was kept',
  diverged: 'Continued on both devices; this device kept its own progress',
  unavailable: 'Waits for something that isn’t on this device yet. It is kept whole',
  newer: 'Made by a newer version of mLearn. Kept until you update mLearn on this device',
};

/** The runtime tells times in UTC; the learner reads them by their own clock. */
const localTime = (at: string) => new Date(`${at.replace(' ', 'T')}Z`).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
/** Between answers given apart the clocks decide, so a device whose clock is off says by how much. */
function clockText(ahead: number) {
  const minutes = Math.abs(ahead);
  const parts = [[Math.floor(minutes / 1440), 'd'], [Math.floor(minutes / 60) % 24, 'h'], [minutes % 60, 'min']] as const;
  return `Its clock is ${parts.filter(([count]) => count).slice(0, 2).map(([count, unit]) => `${count} ${unit}`).join(' ')} ${ahead > 0 ? 'ahead' : 'behind'}`;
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
    <Section title="Local sync">
      {!state && unread ? <FailureNotice message="Devices couldn’t be loaded.">
        <Button label="Retry" accessibilityLabel="Retry loading devices" variant="secondary" onPress={() => setReload(value => value + 1)} />
      </FailureNotice> : null}
      {otherVersion ? <Text accessibilityRole="alert">The other device has a different version of mLearn. Update both, then try again.</Text>
        : spent ? <Text accessibilityRole="alert">That PIN was used or has expired. Show a new PIN to try again.</Text>
        : failed || state?.failed ? <Text accessibilityRole="alert">Connection failed. Check both devices and try again.</Text> : null}
      {state?.address ? <>
        <SettingRow label={state.address} description={<Text muted variant="detail">Open for two minutes</Text>}>
          {state.pin ? <Text testID="device-pin" variant="heading">{state.pin}</Text> : <Text>Waiting for the paired device</Text>}
        </SettingRow>
        <SettingActions><Button label="Cancel" variant="secondary" disabled={busy !== null} onPress={() => void run({ kind: 'cancel' })} /></SettingActions>
      </> : state ? <>
        <SettingRow label={state.name} description={<Text muted variant="detail">Knowledge, Material and Review</Text>}>
          <Button label={peer ? 'Allow sync' : 'Show pairing PIN'} variant={connecting ? 'secondary' : undefined} disabled={busy !== null} onPress={() => void run({ kind: 'receive', peer })} />
        </SettingRow>
        <SettingRow label="Other device">
          <Button label="Find nearby" busy={busy === 'discover'} disabled={busy !== null} variant="secondary" onPress={() => void run({ kind: 'discover' })} />
        </SettingRow>
        {searched && !state.nearby.length ? <Text muted variant="detail">No devices found nearby. Enter the other device’s address.</Text> : null}
        {state.nearby.map(a => <Button key={a} label={a} variant="secondary" onPress={() => setAddress(a)} />)}
        <SettingField label="Address and port" value={address} onChangeText={setAddress} maxLength={64} autoCorrect={false} />
        {!peer ? <SettingField label="Pairing PIN" value={pin} onChangeText={setPin} maxLength={8} keyboardType="number-pad" secureTextEntry /> : null}
        <SettingActions>
          {connecting ? <Button label={peer ? 'Sync now' : 'Pair and sync'} disabled={busy !== null}
            onPress={() => void run({ kind: 'connect', address: address.trim(), peer, pin: peer ? null : pin })} /> : null}
          {peer ? <Button label="Pair a different device" variant="secondary" onPress={() => setPeer(null)} /> : null}
        </SettingActions>
      </> : null}
    </Section>
    {state?.peers.length ? <Section title="Paired devices">
      {state.warnLimit ? <Text>More than five devices are paired. Unpair any you no longer use.</Text> : null}
      {state.peers.map(p => <SettingRow key={p.id} label={p.name ?? 'Paired device'}
        description={<>
          <Text muted variant="detail">{p.lastSync ? `Last sync ${localTime(p.lastSync)}` : 'Not synced yet'}</Text>
          {p.unconfirmed ? <Text muted variant="detail">Changes wait at the relay until this device syncs</Text> : null}
          {p.clockAhead === null ? null : <Text variant="detail">{clockText(p.clockAhead)}</Text>}
        </>}>
        {!state.address ? <Row>
          <Button label={peer === p.id ? 'Selected' : 'Select'} variant="secondary" disabled={busy !== null}
            accessibilityState={{ selected: peer === p.id }} onPress={() => setPeer(p.id)} />
          <Button label="Unpair" variant="secondary" disabled={busy !== null} onPress={() => void run({ kind: 'unpair', peer: p.id })} />
        </Row> : null}
      </SettingRow>)}
    </Section> : null}
    {state ? <Section title="Relay">
      <SettingField label="Relay address" value={relay ?? state.relay ?? ''} onChangeText={setRelay} maxLength={256}
        autoCorrect={false} autoCapitalize="none" placeholder="host:port"
        help="Optional. A relay you run; it stores encrypted changes for your paired devices." />
      <SettingActions>
        {relay !== null && relay.trim() !== (state.relay ?? '') ? <Button label="Save relay" disabled={busy !== null}
          onPress={() => void run({ kind: 'set_relay', address: relay.trim() || null })} /> : null}
        {state.relay && relay === null ? <Button label="Sync through relay" variant="secondary" disabled={busy !== null || !state.peers.length}
          onPress={() => void run({ kind: 'relay_sync' })} /> : null}
      </SettingActions>
      {state.relay && relay === null && !state.peers.length ? <Text muted variant="detail">Pair a device first.</Text> : null}
    </Section> : null}
    {state?.conflicts.length ? <Section title="Changes not used">
      {state.conflicts.map((c, index) => <SettingRow key={`${c.at}-${index}`} label={conflictKind[c.kind]}
        description={<Text muted variant="detail">{`${conflictReason[c.reason]} · ${localTime(c.at)}`}</Text>} />)}
    </Section> : null}
  </>;
}
