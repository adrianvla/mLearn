# Device sync and the self-hosted relay

mLearn devices sync learner commands, not screens. Each profile keeps a device journal
(`crates/storage/src/devices.rs`): every admitted claim, Material write or removal, and
Review command, in admission order, with a Lamport device clock. A sync replays the other
device's journal entries through the same storage owners that admitted them locally.

| Data | Rule |
| --- | --- |
| Knowledge claims | Newest per (package, target, capability) by device clock, ties by command identity. A received claim is validated by its language package before admission. Review evidence is never overridden by a claim and never overrides one. |
| Material | Newest write per item wins. Removal is a tombstone: it beats any concurrent edit, and nothing resurrects it. Re-creating a removed item makes a new item. |
| Review | Commands replay with their recorded admissions and time, producing the same encounters and attempts. A session continued on both devices while apart keeps each device's progress and is listed under Sync conflicts. |
| Sources | Anchors travel; files do not. A source missing on this device shows "not found on this device" with Locate and Skip. |
| Not synced yet | Authored media files, conversations, collections, view preferences, package installs, Review history recorded before the device journal existed. |

A received entry never stops the ones behind it. One that cannot be applied is kept whole in
`device_held`, listed under Sync conflicts, and applied once what it needs is here: a media
file, a language package, or a newer application. It never enters `device_journal`, which the
previous application could not send. After one refused command of a Review session, its later
commands from that device are kept too: they belong to the other device's branch and must not
act on this one's answers.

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
- Blob: base64 of a random 96-bit nonce followed by the ChaCha20-Poly1305 ciphertext of a JSON
  array of at most 16 journal entries, with the mailbox identifier as associated data.
- The relay never sees the pairing secret, keys or plaintext, and cannot forge or redirect a
  blob. It does see mailbox identifiers, blob sizes, timing and client addresses. Put it
  behind TLS (for example a TCP proxy) if that metadata matters.

Protocol: one JSON object per line over TCP, one reply per request.

| Request | Reply |
| --- | --- |
| `{"type":"put","box":<64 hex>,"blob":<base64>}` | `{"type":"stored"}` |
| `{"type":"take","box":<64 hex>}` | `{"type":"blobs","items":[{"seq":n,"blob":...}]}`, oldest first, at most 16 and at most one line of 512 KiB |
| `{"type":"ack","box":<64 hex>,"through":n}` | `{"type":"acked"}`; deletes blobs up to `n` |
| anything invalid | `{"type":"error","code":"invalid" \| "full" \| "rate_limited"}` |

Limits: 512 KiB per line, 256 blobs per mailbox, 10,000 mailboxes, 14-day blob lifetime,
100 requests per second per connection, 60 s idle timeout. With `--dir`, mailboxes survive
restarts (one JSON file per mailbox); without it they live in memory.

The relay route keeps its own send cursor. A blob that expires before the partner collects
it is sent again by the next direct sync, and admission ignores what already arrived.
