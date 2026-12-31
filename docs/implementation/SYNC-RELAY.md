# Device sync and the self-hosted relay

mLearn devices sync learner commands, not screens. Each profile keeps a device journal
(`crates/storage/src/devices.rs`): every admitted claim, Material write or removal, and
Review command, in admission order, with a device clock: the time in microseconds, but always
later than every change this device has seen. The later tap therefore wins, and a clock set back
never reorders what a device already knows. A time more than a day ahead is a wrong clock: only a
later change to the same thing follows it, not everything else. The previous application counted instead of using
the time, so its changes sort before those of a current one until it has synced once. A sync
replays the other device's journal entries through the same storage owners that admitted them
locally.

| Data | Rule |
| --- | --- |
| Knowledge claims | Newest per (package, target, capability) by device clock, ties by command identity. A received claim is validated by its language package before admission. Review evidence is never overridden by a claim and never overrides one. |
| Material | Newest write per item wins. Removal is a tombstone: it beats any concurrent edit, and neither an edit nor an import of the file it came from brings it back. The learner can take it back for 30 days: that is a change of its own with a later clock, brings the whole item, and wins everywhere until the item is removed again. Making the item again by hand, or restoring it from an mLearn archive, makes a new item. |
| Review | Commands replay with their recorded admissions and time, producing the same encounters and attempts. A session continued on both devices while apart keeps each device's progress and is listed under Sync conflicts. The answers of both branches count: `review_answers` holds what each answer decided, and the latest one gives the item its state and its next date, whatever order they arrived in. An answer travels with the conditions it was given under. |
| Imports | An imported content counts directly after what the item was before, so an edit by the learner on any device stays; of two files, the newer one counts. Every origin of an item travels, also of a removed one, so importing the same file on the other device finds it. Origins and imported words are sent from their own tables, never through the journal and never back to the device they came from; where two imports disagree about a word, the one stated later counts, below anything the learner said here. |
| Sources | Anchors travel; files do not. A source missing on this device shows "not found on this device" with Locate and Skip. |
| Files of items | An item appears at once with its text and names the files that are missing. The files follow over the direct connection, in the background and never through the relay: the device that misses one asks for it in parts of 240 KiB, goes on where an interrupted connection stopped, and counts the file only when its size and SHA-256 fit. |
| Not synced yet | Conversations, collections, view preferences, package installs, Review history recorded before the device journal existed. |

A received entry never stops the ones behind it. One that cannot be applied is kept whole in
`device_held`, listed under Sync conflicts, and applied once what it needs is here, such as a newer application. It never enters `device_journal`, which the
previous application could not send. A Review command names the command it followed (`after`)
and applies only directly after that one: a command that arrives before its predecessor waits
for it, and one that belongs to another device's branch never acts on this device's answers.
The previous application names none. This version adds the predecessor when it sends such a
command; from a device still on the previous one, the later commands of a session are kept as
well after one was refused.

Messages from a version that reads checked answers and pieces end with a space, which older
versions ignore. An entry above the message limit travels as numbered pieces named by the
digest of the whole. Neither is sent to an older version: such an entry waits in
`device_withheld` with the rest of its session until the other device is updated.

Every command is idempotent by its command identity, so a resend, a replayed relay blob or
a second route never admits evidence twice.

## Pairing (local network)

Settings > Devices > Show pairing PIN opens a two-minute invitation on this device (its LAN
address, an eight-digit PIN, and a `_mlearn-sync._tcp` mDNS advertisement where the platform
allows). On the other device, Find nearby or type the address, enter the PIN, and choose
Pair and sync. The devices run SPAKE2 over the PIN, confirm the key, and store a 256-bit
pairing secret in their profiles. Later syncs with Select > Allow sync / Sync now repeat
SPAKE2 with that secret. Traffic uses ChaCha20-Poly1305 with per-direction counters. Only
private, loopback and link-local addresses are accepted. Pairing more than five devices
shows a warning; nothing blocks it.

## Relay

A relay is optional; every local workflow works without it. There is no hosted default.

```sh
node tools/sync-relay.mjs --host 0.0.0.0 --port 7792 --dir /var/lib/mlearn-relay
```

Enter `host:7792` under Settings > Devices > Relay on each paired device, then use Sync
through relay. Each device posts sealed batches to its own mailbox and reads its partner's.

- Mailbox identifier: `SHA-256("mlearn-mailbox-v1" || secret || side)`, where side is 1 for
  the device that entered the PIN. Key: `SHA-256("mlearn-mailbox-key-v1" || secret || side)`.
- Blob: base64 of a random 96-bit nonce followed by the ChaCha20-Poly1305 ciphertext of one JSON
  message, at most 16 journal entries or a confirmation, with the mailbox identifier as associated data.
- The relay never sees the pairing secret, keys or plaintext, and cannot forge or redirect a
  blob. It does see mailbox identifiers, blob sizes, timing and client addresses. Put it
  behind TLS (for example a TCP proxy) if that metadata matters.

Protocol: one JSON object per line over TCP, one reply per request.

| Request | Reply |
| --- | --- |
| `{"type":"put","box":<64 hex>,"blob":<base64>}` | `{"type":"stored"}` |
| `{"type":"take","box":<64 hex>}` | `{"type":"blobs","items":[{"seq":n,"blob":...}]}`, oldest first, at most 16 and at most one line of 512 KiB |
| `{"type":"ack","box":<64 hex>,"through":n}` | `{"type":"acked"}`; deletes blobs up to `n` |
| `{"type":"held","box":<64 hex>}` | `{"type":"held","count":n}`, how many blobs wait |
| anything invalid | `{"type":"error","code":"invalid" \| "full" \| "rate_limited"}` |

Limits: 512 KiB per line, 256 blobs per mailbox, 10,000 mailboxes, 14-day blob lifetime,
100 requests per second per connection, 60 s idle timeout. With `--dir`, mailboxes survive
restarts (one JSON file per mailbox); without it they live in memory.

What was posted is not received yet. Messages with changes carry a random run and a number without
gaps. A device that collected some posts a confirmation to its own mailbox: the run, and the last
number before which nothing is missing. A device that finds its mailbox empty and has no
confirmation for what it posted sends it again as a new run, so a message that expired, was lost
with the relay or could not be opened comes again. Receiving something twice changes nothing.
"Last sync" is the time up to which everything of this device is confirmed. What a direct sync
brought across is not sent through the relay any more.

A device reads its mailbox before it posts, so two full mailboxes empty each other. A full
mailbox pauses posting to that device only.
The largest entry, an event of 1 MiB, fits in a mailbox.
