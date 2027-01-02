import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRuntimeClient, RuntimeError } from '../src/client.ts';

test('native failure never becomes a success-shaped UI value', async () => {
  const client = createRuntimeClient({ commandId: () => 'test', execute: async () => JSON.stringify({ type: 'error', failure: { kind: 'changed', what: 'saved' } }) });
  await assert.rejects(client.snapshot(), (error: unknown) => error instanceof RuntimeError && error.failure?.kind === 'changed');
  const unknown = createRuntimeClient({ commandId: () => 'test', execute: async () => JSON.stringify({ type: 'error', failure: { kind: 'new' } }) });
  await assert.rejects(unknown.snapshot(), { failure: { kind: 'bug', number: null } });
});
test('protocol mismatch is explicit', async () => {
  const client = createRuntimeClient({ commandId: () => 'test', execute: async () => JSON.stringify({ type: 'snapshot', snapshot: { protocolVersion: 99 } }) });
  await assert.rejects(client.snapshot(), /Unsupported native protocol/);
});

test('only an answer that carries audio may be longer than the others', async () => {
  const long = 'A'.repeat(600_000);
  const client = createRuntimeClient({ commandId: () => 'test', execute: async raw => JSON.stringify({ type: 'speech',
    result: JSON.parse(raw).command.action === 'synthesize'
      ? { kind: 'audio', audio: long, mime: 'audio/wav', model: 'speaks', voice: 'river', rest: '' }
      : { kind: 'transcript', text: long, model: 'listens' } }) });
  assert.equal((await client.synthesize('Hello')).audio.length, long.length);
  await assert.rejects(client.transcribe('AAAA', 'audio/webm'), /exceeds the message limit/);
});

test('cosmetic scale retry retains identity and issues no learning command', async () => {
  const sent: unknown[] = [];
  const client = createRuntimeClient({
    commandId: () => 'cosmetic-once',
    execute: async raw => {
      sent.push(JSON.parse(raw));
      if (sent.length === 1) throw new Error('receipt lost');
      return JSON.stringify({ type: 'saved', revision: 1 });
    },
  });
  const command = client.prepareInlineLevelScale('org.example:course', 0);
  await assert.rejects(client.saveInlineLevelScale(command), /receipt lost/);
  assert.equal(await client.saveInlineLevelScale(command), 1);
  assert.deepEqual(sent, [command, command]);
  assert.equal(command.type, 'save_inline_level_scale');
});

test('collapse policy uses its own replayable cosmetic command', async () => {
  const sent: unknown[] = [];
  const client = createRuntimeClient({
    commandId: () => 'collapse-once',
    execute: async raw => {
      sent.push(JSON.parse(raw));
      if (sent.length === 1) throw new Error('collapse receipt lost');
      return JSON.stringify({ type: 'saved', revision: 4 });
    },
  });
  const command = client.prepareStarCollapse('always', 3);
  await assert.rejects(client.saveStarCollapse(command), /collapse receipt lost/);
  assert.equal(await client.saveStarCollapse(command), 4);
  assert.deepEqual(sent, [command, command]);
  assert.equal(command.type, 'save_star_collapse');
});

test('malformed cosmetic preference and wrong commit revision are rejected', async () => {
  const client = createRuntimeClient({
    commandId: () => 'cosmetic',
    execute: async raw => JSON.parse(raw).type === 'snapshot'
      ? JSON.stringify({ type: 'snapshot', snapshot: { protocolVersion: 1, viewPreferences: { revision: 0, inlineLevelScale: 3 } } })
      : JSON.stringify({ type: 'saved', revision: 99 }),
  });
  await assert.rejects(client.snapshot(), /Malformed native view preferences/);
  await assert.rejects(client.saveInlineLevelScale(client.prepareInlineLevelScale(null, 0)), /commit receipt/);
});

test('install controls bypass a pending transfer and retain command identity', {timeout:5000}, async () => {
  // Given a transfer held at the native transport boundary.
  let release:()=>void=()=>{};
  let entered:()=>void=()=>{};
  const gate=new Promise<void>(resolve=>{release=resolve;});
  const started=new Promise<void>(resolve=>{entered=resolve;});
  const requests:string[]=[];
  let installs=0;
  let sourceCancels=0;
  const command={packageId:'example.hello',commandId:'install-once'};
  const status={command,phase:'downloading',downloadedBytes:20,totalBytes:100,failure:null};
  const client=createRuntimeClient({
    commandId:()=>command.commandId,
    cancelSourceOpen:async()=>{sourceCancels++;},
    execute:async raw=>{
      requests.push(raw);
      const request:unknown=JSON.parse(raw);
      assert.ok(request&&typeof request==='object'&&'type'in request);
      if(request.type==='install_package'){
        entered();await gate;
        if(installs++===0)throw new Error('installation receipt lost');
        return JSON.stringify({type:'installed',package:{id:'example.hello',version:'1',capabilities:['hello']}});
      }
      return JSON.stringify({type:'package_install_status',status});
    },
  });
  // When status/cancel are requested while the install receipt is still pending.
  const prepared=client.prepareInstall('example.hello');
  const pending=client.installPackage(prepared);
  const lostReceipt=assert.rejects(pending,/installation receipt lost/);
  await started;
  try{
    assert.deepEqual(await client.currentPackageInstall(),status);
    assert.deepEqual(await client.packageInstallStatus(prepared.commandId),status);
    assert.deepEqual(await client.cancelPackageInstall(prepared.commandId),status);
    assert.equal(sourceCancels,0);
    await client.cancelSourceOpen();
  }finally{release();}
  // Then neither control queues behind the transfer, and a replay is identical.
  await lostReceipt;
  assert.equal((await client.installPackage(prepared)).version,'1');
  const submissions=requests.filter(raw=>JSON.parse(raw).type==='install_package');
  assert.equal(submissions[0],submissions[1]);
  assert.equal(sourceCancels,1);
});

test('the size of a package is the core\'s to judge, up to what its number can hold', async () => {
  const command={packageId:'p',commandId:'expected'};
  const told=(totalBytes:number)=>createRuntimeClient({commandId:()=>'unused',
    execute:async()=>JSON.stringify({type:'package_install_status',status:{command,phase:'downloading',downloadedBytes:20,totalBytes,failure:null}})});
  for(const total of [290_973_484,2**32-1])
    assert.equal((await told(total).packageInstallStatus('expected'))?.totalBytes,total);
  await assert.rejects(told(2**32).packageInstallStatus('expected'),{failure:{kind:'bug',number:null}});
});

test('package status rejects unbounded bytes and mismatched identities', async () => {
  const command={packageId:'p',commandId:'expected'};
  for(const status of [
    {command,phase:'downloading',downloadedBytes:101,totalBytes:100,failure:null},
    {command,phase:'succeeded',downloadedBytes:20,totalBytes:100,failure:null},
    {command:{...command,commandId:'other'},phase:'downloading',downloadedBytes:20,totalBytes:100,failure:null},
  ]){
    const client=createRuntimeClient({commandId:()=> 'unused',execute:async()=>JSON.stringify({type:'package_install_status',status})});
    await assert.rejects(client.packageInstallStatus('expected'),{ failure: { kind: 'bug', number: null } });
  }
});
