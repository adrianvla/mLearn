// Local-only UserInfo and management peer. No accounts, DNS, or public service.
import { createServer } from 'node:http';
import { randomUUID } from 'node:crypto';

export async function startInstitution() {
  const token = randomUUID();
  const evidence = new Map();
  let offline = false;
  let issuer;
  const policy = {
    role: 'learner', institution: 'North College', provider: 'local',
    required: ['org.mlearn.english'], completion: true, performance: true,
    assignments: [{
      id: 'animals', title: 'Animal vocabulary', phrase: 'cat', meaning: 'A small domestic cat',
      key: { packageId: 'org.mlearn.english', targetId: 'wn30:n:02121620:cat', capability: 'org.mlearn.english:meaning' },
    }],
  };
  const server = createServer(async (req, res) => {
    const reply = (status, value) => {
      res.writeHead(status, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify(value));
    };
    if (offline) return reply(503, null);
    if (req.headers.authorization !== `Bearer ${token}`) return reply(403, null);
    if (req.method === 'GET' && req.url === '/userinfo')
      return reply(200, { iss: issuer, sub: 'learner-1', role: 'learner' });
    if (req.method === 'GET' && req.url === '/management/policy') return reply(200, policy);
    if (req.method !== 'POST' || req.url !== '/management/evidence') return reply(403, null);
    try {
      let body = '';
      req.setEncoding('utf8');
      for await (const chunk of req) {
        body += chunk;
        if (body.length > 512 * 1024) return reply(413, null);
      }
      const events = JSON.parse(body);
      if (!Array.isArray(events) || events.length > 64 || events.some(event =>
        event.assignment !== 'animals' || !/^[a-f0-9]{64}$/.test(event.commandId))) return reply(400, null);
      for (const event of events) if (!evidence.has(event.commandId)) evidence.set(event.commandId, event);
      return reply(200, events.map(event => event.commandId));
    } catch {
      return reply(400, null);
    }
  });
  await new Promise((resolve, reject) => server.once('error', reject).listen(0, '127.0.0.1', resolve));
  issuer = `http://127.0.0.1:${server.address().port}`;
  return {
    issuer, token, evidence, setOffline(value) { offline = value; },
    close: () => new Promise(resolve => server.close(resolve)),
  };
}
