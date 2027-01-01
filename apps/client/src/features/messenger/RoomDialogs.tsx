import { useCallback, useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { Character, Conversation, ConversationMessage, ConversationWorld } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { personName } from './conversationPreview';
import { divider } from '@mlearn/ui/surface';
import { text } from '@mlearn/texts';

export function SceneDialog({ client, conversation }: { readonly client: RuntimeClient; readonly conversation: Conversation }) {
  const [open, setOpen] = useState(false);
  const [world, setWorld] = useState<ConversationWorld | null>(null);
  const [scenario, setScenario] = useState('');
  const [canon, setCanon] = useState<{ position: string; text: string }[]>([]);
  const [progress, setProgress] = useState('0');
  const [error, setError] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<ReturnType<RuntimeClient['prepareConversationWorld']> | null>(null);
  async function load() {
    setBusy(true); setError(null);
    try {
      const value = await client.conversationWorld(conversation.id);
      setWorld(value); setScenario(value.scenario); setProgress(String(value.progress));
      setCanon(value.canon.map(entry => ({ position: String(entry.position), text: entry.text })));
    } catch (cause) { setError(failure(cause, text('scene.lost'))); }
    finally { setBusy(false); }
  }
  const numbers = canon.every(entry => /^\d{1,6}$/.test(entry.position)) && /^\d{1,6}$/.test(progress);
  async function save() {
    if (!world || !numbers) return;
    const command = pending ?? client.prepareConversationWorld({ ...world, scenario, progress: Number(progress),
      canon: canon.filter(entry => entry.text.trim()).map(entry => ({ position: Number(entry.position), text: entry.text.trim() })) });
    setPending(command); setBusy(true); setError(null);
    try { setWorld(await client.saveConversationWorld(command)); setPending(null); }
    catch (cause) { setError(failure(cause, text('scene.notSaved'))); }
    finally { setBusy(false); }
  }
  return <Dialog open={open} onOpenChange={value => { if (busy) return; setOpen(value); setPending(null); if (value) void load(); }}
    title={text('scene.title')} trigger={<Button label={text('scene.title')} variant="quiet" size="compact" />}>
    <TextField label={text('scene.scene')} placeholder={text('scene.placeholder')} value={scenario} onChangeText={setScenario}
      multiline maxLength={2048} editable={!busy && !pending} />
    <Text variant="caption">{text('scene.canon')}</Text>
    {canon.map((entry, index) => <Row key={index}>
      <View style={styles.position}><TextField label={text('scene.canonPoint', { number: index + 1 })} value={entry.position} keyboardType="number-pad"
        onChangeText={value => setCanon(previous => previous.map((item, at) => at === index ? { ...item, position: value } : item))}
        maxLength={6} editable={!busy && !pending} /></View>
      <View style={styles.grow}><TextField label={text('scene.canonNumber', { number: index + 1 })} value={entry.text} maxLength={600} editable={!busy && !pending}
        onChangeText={value => setCanon(previous => previous.map((item, at) => at === index ? { ...item, text: value } : item))} /></View>
      <Button label={text('action.remove')} accessibilityLabel={text('scene.removeCanon', { number: index + 1 })} variant="quiet" size="compact" disabled={busy || Boolean(pending)}
        onPress={() => setCanon(previous => previous.filter((_, at) => at !== index))} />
    </Row>)}
    <Button label={text('scene.addCanon')} variant="quiet" size="compact" disabled={busy || Boolean(pending) || canon.length >= 16}
      onPress={() => setCanon(previous => [...previous, { position: progress, text: '' }])} />
    <TextField label={text('scene.progress')} value={progress} onChangeText={setProgress} keyboardType="number-pad" maxLength={6}
      editable={!busy && !pending} />
    <Text variant="caption" muted>{text('scene.progressHelp')}</Text>
    {!numbers ? <Text variant="caption">{text('scene.wholeNumbers')}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      {!world ? <Button label={text('action.retry')} accessibilityLabel={text('scene.retry')} variant="secondary" onPress={() => void load()} /> : null}
    </FailureNotice> : null}
    <Button label={pending ? text('scene.retrySave') : text('scene.save')} disabled={busy || !world || !numbers} onPress={() => void save()} />
  </Dialog>;
}

export function IntegrateDialog({ client, thread, messages, onIntegrated }: {
  readonly client: RuntimeClient; readonly thread: Conversation; readonly messages: readonly ConversationMessage[];
  readonly onIntegrated: (room: Conversation) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const [rooms, setRooms] = useState<Conversation[]>([]);
  const [roomId, setRoomId] = useState('');
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [error, setError] = useState<Failure | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<ReturnType<RuntimeClient['prepareThreadIntegration']> | null>(null);
  const complete = messages.filter(message => message.status === 'complete');
  async function load() {
    setBusy(true); setError(null);
    try {
      const page = await client.conversations();
      const matching = page.items.filter(item => item.kind === 'room' && item.packageId === thread.packageId);
      setRooms(matching); setRoomId(matching[0]?.id ?? '');
      setChosen(new Set(complete.map(message => message.id)));
    } catch (cause) { setError(failure(cause, text('integrate.listLost'))); }
    finally { setBusy(false); }
  }
  async function integrate() {
    const room = rooms.find(item => item.id === roomId);
    if (!room) return;
    const command = pending ?? client.prepareThreadIntegration(thread, room,
      complete.filter(message => chosen.has(message.id)).map(message => ({ id: message.id, revision: message.revision })));
    setPending(command); setBusy(true); setError(null);
    try { const value = await client.integrateThread(command); setPending(null); setOpen(false); await onIntegrated(value); }
    catch (cause) { setError(failure(cause, text('integrate.notAdded'))); }
    finally { setBusy(false); }
  }
  return <Dialog open={open} onOpenChange={value => { if (busy) return; setOpen(value); setPending(null); if (value) void load(); }}
    title={text('integrate.title')} trigger={<Button label={text('integrate.title')} variant="quiet" size="compact" />}>
    {rooms.length ? <Select label={text('integrate.conversation')} value={roomId} onValueChange={setRoomId} disabled={busy || Boolean(pending)}
      options={rooms.map(room => ({ value: room.id, label: room.title }))} />
      : !busy && !error ? <Text muted>{text('integrate.none')}</Text> : null}
    <Text variant="caption">{text('integrate.messages')}</Text>
    {complete.map(message => <Button key={message.id} label={message.text.slice(0, 120) || '—'} variant="secondary" size="compact"
      accessibilityState={{ selected: chosen.has(message.id) }} disabled={busy || Boolean(pending)}
      onPress={() => setChosen(previous => {
        const next = new Set(previous);
        if (next.has(message.id)) next.delete(message.id); else next.add(message.id);
        return next;
      })} />)}
    <Text variant="caption" muted>{text('integrate.help')}</Text>
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
    <Button label={pending ? text('integrate.retry') : text('integrate.add')} disabled={busy || !roomId || !chosen.size} onPress={() => void integrate()} />
  </Dialog>;
}

export function MemoryDialog({ client, conversation, people }: {
  readonly client: RuntimeClient; readonly conversation: Conversation; readonly people: readonly Character[];
}) {
  const [open, setOpen] = useState(false);
  const [personId, setPersonId] = useState(conversation.participants[0] ?? '');
  const [items, setItems] = useState<ConversationMessage[] | null>(null);
  const [older, setOlder] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const reading = useRef<object | null>(null);
  const read = useCallback(async (before: number | null) => {
    const own = reading.current = {};
    setBusy(true); setError(null);
    if (before === null) { setItems(null); setOlder(null); }
    try {
      let page = await client.conversationMemory(conversation.id, personId, before);
      // After a long absence a page can hold nothing that this person knows.
      while (reading.current === own && !page.items.length && page.next !== null)
        page = await client.conversationMemory(conversation.id, personId, page.next);
      if (reading.current !== own) return;
      setItems(previous => [...previous ?? [], ...page.items]); setOlder(page.next);
    } catch (cause) { if (reading.current === own) setError(failure(cause, text('memory.lost'))); }
    finally { if (reading.current === own) setBusy(false); }
  }, [client, conversation.id, personId]);
  useEffect(() => {
    if (!open || !personId) return;
    void read(null);
    return () => { reading.current = null; };
  }, [open, personId, read]);
  const name = (id: string | null) => id ? personName(id, people, conversation) : text('contact.one');
  const saidBy = (message: ConversationMessage) => message.role === 'user' ? text('memory.you') : name(message.participantId);
  return <Dialog open={open} onOpenChange={setOpen} title={text('memory.title')}
    trigger={<Button label={text('memory.title')} variant="quiet" size="compact" />}>
    <Select label={text('memory.person')} value={personId} onValueChange={setPersonId}
      options={conversation.participants.map(id => ({ value: id, label: name(id), quotes: null }))} />
    {items === null && !error ? <Text accessibilityLiveRegion="polite">{text('memory.loading')}</Text> : null}
    {items?.length === 0 ? <Text muted>{text('memory.none')}</Text> : null}
    {items?.map(message => <View key={message.id} style={styles.memory}>
      <Text variant="caption" muted>{message.integratedFrom ? text('memory.fromPractice', { person: saidBy(message) }) : saidBy(message)}</Text>
      <Text selectable>{message.text}</Text>
    </View>)}
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label={text('action.retry')} accessibilityLabel={text('memory.retry')} variant="secondary" onPress={() => void read(older)} />
    </FailureNotice> : older !== null ? <Button label={text('conversation.older')} variant="quiet" size="compact" busy={busy} onPress={() => void read(older)} /> : null}
  </Dialog>;
}

const styles = StyleSheet.create(theme => ({
  grow: { flex: 1, minWidth: 0 },
  position: { width: 96 },
  memory: { gap: theme.spacing.tiny, paddingVertical: theme.spacing.small, ...divider(theme, 'bottom') },
}));
