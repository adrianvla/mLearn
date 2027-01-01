// Development and test relay for Watch Together: JSON lines over TCP. It is not a
// product server: no accounts, no persistence, no TLS. It orders playback changes per
// party and forwards only playback state and the party's source identity, never media.
//   node tools/watch-relay.mjs [--port 7791]
// then start the app with MLEARN_WATCH_TOGETHER_RELAY=127.0.0.1:7791.
import { createServer } from 'node:net';
import { randomInt } from 'node:crypto';

const LINE_BYTES = 8192;
const MESSAGES_PER_SECOND = 30;
const PEERS_PER_PARTY = 8;
const EMPTY_PARTY_MS = 60_000;
const PING_MS = 5_000;
const CODE_ALPHABET = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';

const text = (value, max) => typeof value === 'string' && value.length > 0 && value.length <= max;
const uint = (value, max = 0xffffffff) => Number.isInteger(value) && value >= 0 && value <= max;
const validSource = source => source && typeof source === 'object'
  && text(source.contentRevision, 128) && /^[0-9a-f]+$/.test(source.contentRevision)
  && text(source.title, 256) && uint(source.durationMs);

export async function startWatchRelay({ port = 0, host = '127.0.0.1' } = {}) {
  /** @type {Map<string, {code: string, source: object, revision: number, playback: object | null, seats: Map<string, {token: string, socket: import('node:net').Socket | null}>, expires: NodeJS.Timeout | null}>} */
  const parties = new Map();
  const sockets = new Set();
  let refusing = false;
  let closed = false;

  const now = () => performance.now();
  const write = (socket, message) => { if (socket && !socket.destroyed) socket.write(`${JSON.stringify(message)}\n`); };
  const active = party => [...party.seats.values()].filter(seat => seat.socket);
  const broadcast = (party, message) => { for (const seat of active(party)) write(seat.socket, message); };
  const shared = playback => playback && { ...playback, acceptedAt: undefined, ageMs: Math.round(now() - playback.acceptedAt) };
  const participants = party => broadcast(party, { type: 'participants', count: active(party).length });
  const scheduleExpiry = party => {
    clearTimeout(party.expires);
    party.expires = closed || active(party).length ? null : setTimeout(() => parties.delete(party.code), EMPTY_PARTY_MS);
  };
  const newCode = () => {
    for (;;) {
      const code = Array.from({ length: 6 }, () => CODE_ALPHABET[randomInt(CODE_ALPHABET.length)]).join('');
      if (!parties.has(code)) return code;
    }
  };

  function seat(socket, party, peer, token) {
    const existing = party.seats.get(peer);
    if (existing && existing.token !== token) return write(socket, { type: 'error', code: 'invalid' });
    if (!existing && party.seats.size >= PEERS_PER_PARTY) return write(socket, { type: 'error', code: 'party_full' });
    if (existing?.socket && existing.socket !== socket) existing.socket.destroy();
    party.seats.set(peer, { token, socket });
    socket.membership = { party, peer };
    scheduleExpiry(party);
    write(socket, { type: 'joined', party: party.code, source: party.source,
      participants: active(party).length, playback: shared(party.playback) });
    participants(party);
  }

  function handle(socket, message) {
    const membership = socket.membership;
    switch (message?.type) {
      case 'create': {
        if (membership || !text(message.peer, 128) || !text(message.token, 128) || !validSource(message.source))
          return write(socket, { type: 'error', code: 'invalid' });
        const { contentRevision, title, durationMs } = message.source;
        const party = { code: newCode(), source: { contentRevision, title, durationMs }, revision: 0,
          playback: null, seats: new Map(), expires: null };
        parties.set(party.code, party);
        return seat(socket, party, message.peer, message.token);
      }
      case 'join': {
        if (membership || !text(message.peer, 128) || !text(message.token, 128) || !text(message.party, 16))
          return write(socket, { type: 'error', code: 'invalid' });
        const party = parties.get(message.party);
        if (!party) return write(socket, { type: 'error', code: 'party_not_found' });
        return seat(socket, party, message.peer, message.token);
      }
      case 'playback': {
        if (!membership || typeof message.playing !== 'boolean' || !uint(message.positionMs, 86_400_000)
          || !Number.isFinite(message.playbackRate))
          return write(socket, { type: 'error', code: 'invalid' });
        const { party, peer } = membership;
        party.playback = { revision: ++party.revision, playing: message.playing, positionMs: message.positionMs,
          playbackRate: message.playbackRate, acceptedAt: now(), from: peer };
        return broadcast(party, { type: 'playback', ...shared(party.playback) });
      }
      case 'leave': {
        if (!membership) return;
        membership.party.seats.delete(membership.peer);
        socket.membership = null;
        scheduleExpiry(membership.party);
        return participants(membership.party);
      }
      default:
        return write(socket, { type: 'error', code: 'invalid' });
    }
  }

  function disconnected(socket) {
    sockets.delete(socket);
    const membership = socket.membership;
    if (!membership) return;
    const current = membership.party.seats.get(membership.peer);
    if (current?.socket === socket) current.socket = null;
    scheduleExpiry(membership.party);
    participants(membership.party);
  }

  const server = createServer(socket => {
    if (refusing) { socket.destroy(); return; }
    sockets.add(socket);
    socket.setNoDelay(true);
    let buffered = '';
    let window = { start: now(), count: 0 };
    const ping = setInterval(() => write(socket, { type: 'ping' }), PING_MS);
    socket.on('data', chunk => {
      buffered += chunk.toString('utf8');
      if (buffered.length > LINE_BYTES && !buffered.includes('\n')) { socket.destroy(); return; }
      let newline;
      while ((newline = buffered.indexOf('\n')) >= 0) {
        const line = buffered.slice(0, newline);
        buffered = buffered.slice(newline + 1);
        if (now() - window.start >= 1000) window = { start: now(), count: 0 };
        if (++window.count > MESSAGES_PER_SECOND) { write(socket, { type: 'error', code: 'rate_limited' }); continue; }
        let message;
        try { message = JSON.parse(line); } catch { write(socket, { type: 'error', code: 'invalid' }); continue; }
        handle(socket, message);
      }
    });
    socket.on('error', () => {});
    socket.on('close', () => { clearInterval(ping); disconnected(socket); });
  });
  await new Promise((resolve, reject) => { server.once('error', reject); server.listen(port, host, resolve); });
  const address = server.address();
  return {
    port: address.port,
    address: `${host}:${address.port}`,
    /** Drops every connection and refuses new ones, as an outage would. */
    interrupt() { refusing = true; for (const socket of sockets) socket.destroy(); },
    restore() { refusing = false; },
    parties: () => [...parties.values()].map(party => ({ code: party.code, participants: active(party).length,
      seats: party.seats.size, revision: party.revision })),
    async close() {
      closed = true;
      for (const party of parties.values()) clearTimeout(party.expires);
      parties.clear();
      for (const socket of sockets) socket.destroy();
      await new Promise(resolve => server.close(() => resolve()));
    },
  };
}

// Playwright loads this file through its CommonJS transform, so the script entry avoids
// import.meta and top-level await.
if (process.argv[1]?.endsWith('watch-relay.mjs')) {
  const flag = process.argv.indexOf('--port');
  startWatchRelay({ port: flag > 0 ? Number(process.argv[flag + 1]) : 7791 })
    .then(relay => console.log(`Watch Together development relay on ${relay.address}`))
    .catch(error => { console.error(error); process.exitCode = 1; });
}
