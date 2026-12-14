// Development and test relay for Watch Together: JSON lines over TCP. It is not a
// product server: no accounts, no persistence, no TLS. It orders playback changes per
// room and forwards only playback state and the room's source identity, never media.
//   node tools/watch-relay.mjs [--port 7791]
// then start the app with MLEARN_WATCH_TOGETHER_RELAY=127.0.0.1:7791.
import { createServer } from 'node:net';
import { randomInt } from 'node:crypto';

const LINE_BYTES = 8192;
const MESSAGES_PER_SECOND = 30;
const PEERS_PER_ROOM = 8;
const EMPTY_ROOM_MS = 60_000;
const PING_MS = 5_000;
const CODE_ALPHABET = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';

const text = (value, max) => typeof value === 'string' && value.length > 0 && value.length <= max;
const uint = (value, max = 0xffffffff) => Number.isInteger(value) && value >= 0 && value <= max;
const validSource = source => source && typeof source === 'object'
  && text(source.contentRevision, 128) && /^[0-9a-f]+$/.test(source.contentRevision)
  && text(source.title, 256) && uint(source.durationMs);

export async function startWatchRelay({ port = 0, host = '127.0.0.1' } = {}) {
  /** @type {Map<string, {code: string, source: object, revision: number, playback: object | null, seats: Map<string, {token: string, socket: import('node:net').Socket | null}>, expires: NodeJS.Timeout | null}>} */
  const rooms = new Map();
  const sockets = new Set();
  let refusing = false;
  let closed = false;

  const now = () => performance.now();
  const write = (socket, message) => { if (socket && !socket.destroyed) socket.write(`${JSON.stringify(message)}\n`); };
  const active = room => [...room.seats.values()].filter(seat => seat.socket);
  const broadcast = (room, message) => { for (const seat of active(room)) write(seat.socket, message); };
  const shared = playback => playback && { ...playback, acceptedAt: undefined, ageMs: Math.round(now() - playback.acceptedAt) };
  const participants = room => broadcast(room, { type: 'participants', count: active(room).length });
  const scheduleExpiry = room => {
    clearTimeout(room.expires);
    room.expires = closed || active(room).length ? null : setTimeout(() => rooms.delete(room.code), EMPTY_ROOM_MS);
  };
  const newCode = () => {
    for (;;) {
      const code = Array.from({ length: 6 }, () => CODE_ALPHABET[randomInt(CODE_ALPHABET.length)]).join('');
      if (!rooms.has(code)) return code;
    }
  };

  function seat(socket, room, peer, token) {
    const existing = room.seats.get(peer);
    if (existing && existing.token !== token) return write(socket, { type: 'error', code: 'invalid' });
    if (!existing && room.seats.size >= PEERS_PER_ROOM) return write(socket, { type: 'error', code: 'room_full' });
    if (existing?.socket && existing.socket !== socket) existing.socket.destroy();
    room.seats.set(peer, { token, socket });
    socket.membership = { room, peer };
    scheduleExpiry(room);
    write(socket, { type: 'joined', room: room.code, source: room.source,
      participants: active(room).length, playback: shared(room.playback) });
    participants(room);
  }

  function handle(socket, message) {
    const membership = socket.membership;
    switch (message?.type) {
      case 'create': {
        if (membership || !text(message.peer, 128) || !text(message.token, 128) || !validSource(message.source))
          return write(socket, { type: 'error', code: 'invalid' });
        const { contentRevision, title, durationMs } = message.source;
        const room = { code: newCode(), source: { contentRevision, title, durationMs }, revision: 0,
          playback: null, seats: new Map(), expires: null };
        rooms.set(room.code, room);
        return seat(socket, room, message.peer, message.token);
      }
      case 'join': {
        if (membership || !text(message.peer, 128) || !text(message.token, 128) || !text(message.room, 16))
          return write(socket, { type: 'error', code: 'invalid' });
        const room = rooms.get(message.room);
        if (!room) return write(socket, { type: 'error', code: 'room_not_found' });
        return seat(socket, room, message.peer, message.token);
      }
      case 'playback': {
        if (!membership || typeof message.playing !== 'boolean' || !uint(message.positionMs, 86_400_000)
          || typeof message.playbackRate !== 'number' || !(message.playbackRate >= 0.25 && message.playbackRate <= 4))
          return write(socket, { type: 'error', code: 'invalid' });
        const { room, peer } = membership;
        room.playback = { revision: ++room.revision, playing: message.playing, positionMs: message.positionMs,
          playbackRate: message.playbackRate, acceptedAt: now(), from: peer };
        return broadcast(room, { type: 'playback', ...shared(room.playback) });
      }
      case 'leave': {
        if (!membership) return;
        membership.room.seats.delete(membership.peer);
        socket.membership = null;
        scheduleExpiry(membership.room);
        return participants(membership.room);
      }
      default:
        return write(socket, { type: 'error', code: 'invalid' });
    }
  }

  function disconnected(socket) {
    sockets.delete(socket);
    const membership = socket.membership;
    if (!membership) return;
    const current = membership.room.seats.get(membership.peer);
    if (current?.socket === socket) current.socket = null;
    scheduleExpiry(membership.room);
    participants(membership.room);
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
    rooms: () => [...rooms.values()].map(room => ({ code: room.code, participants: active(room).length,
      seats: room.seats.size, revision: room.revision })),
    async close() {
      closed = true;
      for (const room of rooms.values()) clearTimeout(room.expires);
      rooms.clear();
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
