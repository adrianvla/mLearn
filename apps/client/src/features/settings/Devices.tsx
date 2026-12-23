import { useEffect, useState } from 'react';
import type { DeviceCommand, DeviceConflict, DeviceStatus } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { Row, Section, SettingRow } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import type { RuntimeClient } from '@mlearn/runtime-client';

const conflictKind: Record<DeviceConflict['kind'], string> = {
  knowledge: 'Knowledge', material: 'Material', review: 'Review', other: 'Other change',
};
const conflictReason: Record<DeviceConflict['reason'], string> = {
  superseded: 'Changed on both devices; the newer change was kept',
  diverged: 'Continued on both devices; this device kept its own progress',
  unavailable: 'Waits for a language package or a media file that isn’t on this device. Nothing is lost',
  newer: 'Made by a newer version of mLearn. Kept until you update mLearn on this device',
};

export function Devices({ client }: { client: RuntimeClient }) {
  const [state, setState] = useState<DeviceStatus>();
  const [address, setAddress] = useState('');
  const [pin, setPin] = useState('');
  const [peer, setPeer] = useState<string | null>(null);
  const [relay, setRelay] = useState<string | null>(null);
  const [busy, setBusy] = useState<DeviceCommand['kind'] | null>(null);
  const [searched, setSearched] = useState(false);
  const [failed, setFailed] = useState(false);
  // An invitation the other device closed without pairing: its PIN was used (wrong) or it expired.
  const [spent, setSpent] = useState(false);
  useEffect(() => {
    let active = true;
    void client.devices({ kind: 'status' }).then(s => { if (active) setState(s); })
      .catch(() => { if (active) setFailed(true); });
    return () => { active = false; void client.devices({ kind: 'cancel' }).catch(() => {
      // The native invitation also expires independently on host teardown.
    }); };
  }, [client]);
  const open = state?.port ?? null;
  useEffect(() => {
    if (open === null) return;
    let active = true;
    // The other device completes the invitation; follow it until it closes or expires.
    const follow = setTimeout(() => {
      void client.devices({ kind: 'status' }).then(s => {
        if (!active) return;
        // A pairing that went through adds a peer or records its sync; anything else closed unused.
        const paired = s.peers.some(p => state?.peers.find(o => o.id === p.id)?.lastSync !== p.lastSync);
        if (state?.address && !s.address && !paired) setSpent(true);
        setState(s);
      }).catch(() => { if (active) setFailed(true); });
    }, 1000);
    return () => { active = false; clearTimeout(follow); };
  }, [client, open, state]);
  async function run(command: DeviceCommand) {
    setBusy(command.kind);
    setFailed(false);
    setSpent(false);
    setSearched(false);
    try {
      const next = await client.devices(command);
      setState(next);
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
      {spent ? <Text accessibilityRole="alert">That PIN was used or has expired. Show a new PIN to try again.</Text>
        : failed || state?.failed ? <Text accessibilityRole="alert">Connection failed. Check both devices and try again.</Text> : null}
      {state?.address ? <>
        <SettingRow label={state.address} description={<Text muted variant="detail">Open for two minutes</Text>}>
          {state.pin ? <Text testID="device-pin" variant="heading">{state.pin}</Text> : <Text>Waiting for the paired device</Text>}
        </SettingRow>
        <Row><Button label="Cancel" variant="secondary" disabled={busy !== null} onPress={() => void run({ kind: 'cancel' })} /></Row>
      </> : state ? <>
        <SettingRow label="On this device" description={<Text muted variant="detail">Knowledge, Material and Review</Text>}>
          <Button label={peer ? 'Allow sync' : 'Show pairing PIN'} disabled={busy !== null} onPress={() => void run({ kind: 'receive', peer })} />
        </SettingRow>
        <SettingRow label="Other device">
          <Button label="Find nearby" busy={busy === 'discover'} disabled={busy !== null} variant="secondary" onPress={() => void run({ kind: 'discover' })} />
        </SettingRow>
        {searched && !state.nearby.length ? <Text muted variant="detail">No devices found nearby. Enter the other device’s address.</Text> : null}
        {state.nearby.map(a => <Button key={a} label={a} variant="secondary" onPress={() => setAddress(a)} />)}
        <TextField label="Address and port" value={address} onChangeText={setAddress} maxLength={64} autoCorrect={false} />
        {!peer ? <TextField label="Pairing PIN" value={pin} onChangeText={setPin} maxLength={8} keyboardType="number-pad" secureTextEntry /> : null}
        <Row>
          {address && (peer || pin.length === 8) ? <Button label={peer ? 'Sync now' : 'Pair and sync'} disabled={busy !== null}
            onPress={() => void run({ kind: 'connect', address: address.trim(), peer, pin: peer ? null : pin })} /> : null}
          {peer ? <Button label="Pair a different device" variant="secondary" onPress={() => setPeer(null)} /> : null}
        </Row>
      </> : null}
    </Section>
    {state?.peers.length ? <Section title="Paired devices">
      {state.warnLimit ? <Text>More than five devices are paired. Unpair any you no longer use.</Text> : null}
      {state.peers.map(p => <SettingRow key={p.id} label={`Device ${p.id.slice(0, 8)}`}
        description={<Text muted variant="detail">{p.lastSync ? `Last sync ${p.lastSync} UTC` : 'Not synced yet'}</Text>}>
        {!state.address ? <Row>
          <Button label={peer === p.id ? 'Selected' : 'Select'} variant="secondary" disabled={busy !== null}
            accessibilityState={{ selected: peer === p.id }} onPress={() => setPeer(p.id)} />
          <Button label="Unpair" variant="secondary" disabled={busy !== null} onPress={() => void run({ kind: 'unpair', peer: p.id })} />
        </Row> : null}
      </SettingRow>)}
    </Section> : null}
    {state ? <Section title="Relay">
      <TextField label="Relay address" value={relay ?? state.relay ?? ''} onChangeText={setRelay} maxLength={256}
        autoCorrect={false} autoCapitalize="none" placeholder="host:port"
        help="Optional. A relay you run; it stores encrypted changes for your paired devices." />
      <Row>
        {relay !== null && relay.trim() !== (state.relay ?? '') ? <Button label="Save relay" disabled={busy !== null}
          onPress={() => void run({ kind: 'set_relay', address: relay.trim() || null })} /> : null}
        {state.relay && relay === null ? <Button label="Sync through relay" variant="secondary" disabled={busy !== null || !state.peers.length}
          onPress={() => void run({ kind: 'relay_sync' })} /> : null}
      </Row>
      {state.relay && relay === null && !state.peers.length ? <Text muted variant="detail">Pair a device first.</Text> : null}
    </Section> : null}
    {state?.conflicts.length ? <Section title="Sync conflicts">
      {state.conflicts.map((c, index) => <SettingRow key={`${c.at}-${index}`} label={conflictKind[c.kind]}
        description={<Text muted variant="detail">{`${conflictReason[c.reason]} · ${c.at} UTC`}</Text>} />)}
    </Section> : null}
  </>;
}
