/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect, type Page } from '@playwright/test';
import { RuntimeError } from '../../packages/runtime-client/src/errors';
import { text, worded, type Said } from '../../packages/texts/src/texts';
import type { Failure } from '@mlearn/contracts';
import { failure, isFinal, keepFailuresIn } from '../../apps/client/src/features/failure/failure';
import { failureNoticeStub } from './failure-notice-stub';

test('a refused file says so plainly, and of our own mistake only its number is shown', () => {
  const of = (why: Failure) => failure(new RuntimeError(why, 'The file can\'t be opened'), text('exchange.notChecked'));
  const said = (value: Said | null) => value === null ? null : worded('en', value).text;
  const refused = of({ kind: 'refused', why: 'not_importable' });
  assert.match(said(refused.message)!, /^This file can’t be imported\./);
  assert.equal(refused.detail, null);
  // Where only the screen knows what was tried, its sentence stays and what to do follows.
  const tried = worded('en', text('exchange.notChecked')).text;
  assert.equal(said(of({ kind: 'not_ready' }).message), `${tried} mLearn is still preparing it. Try again in a moment.`);
  // Waiting does not help here, so it sends the learner to where the words are prepared.
  assert.equal(said(of({ kind: 'needs_setup', what: 'words' }).message), 'The words of this language need to be prepared first. Prepare them in Knowledge, then try again.');
  assert.equal(said(of({ kind: 'source_missing', part: 'original' }).message), `${tried} Its file is missing or was changed. Open the file again.`);
  assert.equal(said(of({ kind: 'cancelled' }).message), tried);
  assert.deepEqual([{ kind: 'other_language', language: 'English' }, { kind: 'missing', what: 'word' }, { kind: 'missing', what: 'package' }, { kind: 'busy' }]
    .map(why => isFinal(of(why as never))), [true, true, false, false]);
  // What a library says goes into the log and not onto the screen.
  const kept: string[] = [];
  keepFailuresIn(sentence => kept.push(sentence));
  assert.deepEqual([new TypeError('Failed to fetch'), 'media error 4', undefined].map(cause => failure(cause, text('exchange.notChecked')).detail), [null, null, null]);
  assert.deepEqual(kept, ['Failed to fetch', 'media error 4']);
  const bug = of({ kind: 'bug', number: 12 });
  assert.equal(said(bug.message), worded('en', text('exchange.notChecked')).text);
  assert.equal(said(bug.detail), 'Failure 12. The log has more under this number.');
});

/** Real Settings feature components over a fake runtime client, with presentation-only stand-ins for @mlearn/ui. */
async function mount(contents: string) {
  const bundle = await build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      ${contents}
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_PUBLIC_MLEARN_METRICS': '"0"' },
    plugins: [{
      name: 'presentation-stand-ins',
      setup(builder) {
        builder.onResolve({ filter: /^\.\.\/linguistic$/ }, () => ({ path: 'linguistic', namespace: 'linguistic' }));
        builder.onLoad({ filter: /.*/, namespace: 'linguistic' }, () => ({ loader: 'tsx', resolveDir: resolve('.'), contents: `
          export { languageName, languageOption } from './apps/client/src/features/linguistic/languageName';
          export const LanguageScope = ({ children }) => children;
          export const WritingNotice = () => null;
          export const useWritingOf = () => () => null;
          export const forgetLanguages = () => {};` }));
        builder.onResolve({ filter: /^@mlearn\/ui\/writing$/ }, () => ({ path: resolve('packages/ui/src/primitives/Writing.tsx') }));
        builder.onResolve({ filter: /^(react-native(-unistyles)?|@mlearn\/ui\/.*)$/ }, args => ({ path: args.path, namespace: 'presentation' }));
        builder.onLoad({ filter: /.*/, namespace: 'presentation' }, () => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: `
            import React from 'react';
            export const View = ({ children }) => <div>{children}</div>;
            export const Panel = View;
            export const Platform = { OS: 'web' };
            export const StyleSheet = { create: () => ({}) };
            ${failureNoticeStub}
            export const Text = ({ children, accessibilityRole, testID }) => <span role={accessibilityRole} data-testid={testID}>{children}</span>;
            export const Button = ({ label, accessibilityLabel, accessibilityHint, disabled, variant, onPress }) =>
              <button aria-label={accessibilityLabel ?? label} title={accessibilityHint} data-variant={variant ?? 'primary'} disabled={disabled} onClick={onPress}>{label}</button>;
            export const TextField = ({ label, value, onChangeText, editable }) =>
              <input aria-label={label} value={value} disabled={editable === false} onChange={event => onChangeText(event.target.value)} />;
            export const SettingField = TextField;
            export const Switch = ({ label, value, disabled, onValueChange }) =>
              <input type="checkbox" role="switch" aria-label={label} checked={value} disabled={disabled} onChange={() => onValueChange(!value)} />;
            export const Select = ({ label, value, options, disabled, onValueChange }) => <select aria-label={label}
              value={value} disabled={disabled} onChange={event => onValueChange(event.target.value)}>
              <option value="" />{options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
            </select>;
            export const Dialog = ({ open, onOpenChange, title, description, trigger, children }) => <>
              {trigger ? React.cloneElement(trigger, { onPress: () => { trigger.props.onPress?.(); onOpenChange(true); } }) : null}
              {open ? <div role="dialog" aria-label={title}><p>{description}</p>{children}</div> : null}
            </>;
            export const Progress = () => null;
            export const Section = ({ title, children }) => <section aria-label={title}><h2>{title}</h2>{children}</section>;
            export const SettingRow = ({ label, description, notice, children }) => <div data-row={label}><span>{label}</span>{description}{children}{notice}</div>;
            export const Badge = ({ label }) => <span>{label}</span>;
            export const Row = ({ children }) => <div>{children}</div>;
            export const SettingActions = Row;
            export const Stack = ({ children }) => <div>{children}</div>;
            export const Facts = ({ facts }) => <dl>{facts.map(fact => <dd key={fact.label}>{fact.value}</dd>)}</dl>;
          `,
        }));
      },
    }],
  });
  const script = bundle.outputFiles[0];
  assert.ok(script);
  const browser = await chromium.launch({ headless: true });
  const page = await browser.newPage();
  page.setDefaultTimeout(5000);
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setContent('<div id="root"></div>');
  await page.addScriptTag({ content: script.text });
  return { page, errors, close: () => browser.close() };
}

const calls = (page: Page): Promise<unknown[]> => page.evaluate(() => Reflect.get(window, 'calls'));

test('managed accounts: a malformed address is answered beside Connect and Disconnect needs confirmation', { timeout: 30000 }, async () => {
  const { page, errors, close } = await mount(`
    import { ManagedAccounts } from './apps/client/src/features/settings/ManagedAccounts';
    const calls = []; window.calls = calls;
    let accounts = [{ id: 'north', institution: 'North College', issuer: 'https://north.example/', assignments: [],
      completion: true, performance: false, detail: false, required: [], pending: 0 }];
    const client = { managed: async action => {
      if (action) calls.push(action.kind);
      if (action?.kind === 'disconnect') accounts = [];
      return accounts;
    } };
    createRoot(document.getElementById('root')).render(<ManagedAccounts client={client} />);
  `);
  try {
    const connect = page.getByRole('region', { name: 'Connect an institution' });
    await connect.getByLabel('Institution address').fill('not an address');
    await connect.getByLabel('Access token').fill('token');
    await connect.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(connect.getByRole('alert')).toHaveText('Enter the institution’s address, like https://school.example.');
    assert.deepEqual(await calls(page), []);

    const account = page.getByRole('region', { name: 'North College' });
    await account.getByRole('button', { name: 'Disconnect', exact: true }).click();
    const confirm = page.getByRole('dialog', { name: 'Disconnect North College?' });
    await expect(confirm).toBeVisible();
    assert.deepEqual(await calls(page), []);
    await confirm.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await expect(account).toHaveCount(0);
    assert.deepEqual(await calls(page), ['disconnect']);
    assert.deepEqual(errors, []);
  } finally { await close(); }
});

test('devices: an invitation the other device closed without pairing tells the host why', { timeout: 30000 }, async () => {
  const { page, errors, close } = await mount(`${goesOn}
    import { Devices } from './apps/client/src/features/settings/Devices';
    const base = { port: null, address: null, pin: null, failed: false, nearby: [], peers: [], relay: null, conflicts: [], warnLimit: false };
    let state = base;
    const client = { nextChange, devices: async command => {
      if (window.now === 'closed') state = { ...base, failed: true };
      if (command.kind === 'receive') state = { ...base, port: 4100, address: '192.168.1.2:4100', pin: '12345678' };
      return state;
    } };
    createRoot(document.getElementById('root')).render(<Devices client={client} />);
  `);
  try {
    await page.getByRole('button', { name: 'Show pairing PIN', exact: true }).click();
    await expect(page.getByTestId('device-pin')).toHaveText('12345678');
    // The phone used the PIN wrongly: the runtime closes the one-use invitation.
    await change(page, 'closed');
    await expect(page.getByRole('alert')).toHaveText('That PIN was used or has expired. Show a new PIN to try again.');
    await expect(page.getByRole('button', { name: 'Show pairing PIN', exact: true })).toBeVisible();
    assert.deepEqual(errors, []);
  } finally { await close(); }
});

test('backup: nothing is replaced before a confirmation, a refusal says why, and the last restore can be undone', { timeout: 30000 }, async () => {
  const { page, errors, close } = await mount(`
    import { Backup } from './apps/client/src/features/settings/Backup';
    import { RuntimeError } from './packages/runtime-client/src/errors';
    const calls = []; window.calls = calls;
    const counts = { items: 2, answers: 1, links: 0, documents: 0, media: 3 };
    let refusal = { kind: 'refused', why: 'damaged' };
    window.accept = () => { refusal = null; };
    const client = {
      backupStatus: async () => 1766486400000,
      createBackup: async path => { calls.push('create ' + path.replace(/[0-9-]{10}/, 'DATE')); return { counts, missing: 1 }; },
      checkBackup: async path => {
        calls.push('check ' + path);
        if (refusal) throw new RuntimeError(refusal, 'raw reason');
        return { counts, createdAtMs: 1766486400000 };
      },
      restoreBackup: async path => { calls.push('restore ' + path); return counts; },
    };
    const host = {
      pickDestination: async name => '/' + name,
      pickSource: async () => ({ path: '/mine.zip', release: async () => { calls.push('release'); } }),
    };
    createRoot(document.getElementById('root')).render(<Backup client={client} host={host} reload={async () => { calls.push('reload'); }} />);
  `);
  try {
    await page.getByRole('button', { name: 'Save backup', exact: true }).click();
    await expect(page.getByText('Backup saved: 2 items, 1 answer, 3 media files. 1 media file was already missing on this device.')).toBeVisible();

    const choose = page.getByRole('button', { name: 'Choose file', exact: true });
    const confirm = page.getByRole('dialog', { name: 'Restore this backup?' });
    await choose.click();
    await expect(page.getByRole('alert')).toHaveText('This backup is incomplete or damaged. Your profile wasn’t changed.');
    await expect(page.getByRole('dialog')).toHaveCount(0);
    assert.deepEqual((await calls(page)).slice(1), ['check /mine.zip', 'release']);

    await page.evaluate(() => Reflect.get(window, 'accept')());
    await choose.click();
    await expect(confirm).toContainText(/This backup is from .*2025.*: 2 items, 1 answer, 3 media files\./);
    assert.deepEqual((await calls(page)).slice(3), ['check /mine.zip']);
    await confirm.getByRole('button', { name: 'Restore backup', exact: true }).click();
    await expect(page.getByRole('dialog', { name: 'Profile restored' })).toBeVisible();
    assert.deepEqual((await calls(page)).slice(4), ['restore /mine.zip', 'release']);
    await page.getByRole('button', { name: 'Continue', exact: true }).click();
    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    await page.getByRole('dialog', { name: 'Undo the last restore?' }).getByRole('button', { name: 'Undo restore', exact: true }).click();
    await expect(page.getByRole('dialog', { name: 'Restore undone' })).toBeVisible();
    assert.deepEqual((await calls(page)).slice(6), ['reload', 'restore null']);
    assert.deepEqual(errors, []);
  } finally { await close(); }
});

test('anki: why the connection failed and what stays usable is visible without hover, with one recovery', { timeout: 30000 }, async () => {
  const { page, errors, close } = await mount(`
    import { AnkiConnection } from './apps/client/src/features/exchange/AnkiConnection';
    const settings = { revision: 1, endpoint: 'http://127.0.0.1:9', deck: 'Vocabulary', noteType: 'Basic', phraseField: 'Front', soundField: '', meaningField: 'Back' };
    const client = {
      ankiSettings: async () => settings,
      importedSets: async () => ({ source: null, question: null, questions: 0, sets: [], read: 0, total: 0, left: 0 }), availablePackages: async () => [],
      checkAnki: async () => ({ peer: { state: 'unavailable', why: 'silent' }, linked: 3 }),
    };
    createRoot(document.getElementById('root')).render(<AnkiConnection client={client} packages={[{ value: 'en', label: 'English' }]} />);
  `);
  try {
    await expect(page.getByRole('alert')).toHaveText('Anki isn’t reachable. Open Anki with AnkiConnect, then check again. 3 items stay available here while Anki is closed.');
    await expect(page.getByRole('button', { name: 'Check again', exact: true })).toBeEnabled();
    await expect(page.getByRole('button', { name: 'Check connection', exact: true })).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Not connected' })).toHaveCount(0);
    await expect(page.locator('[data-row="Get notes from Anki"]')).toContainText('Connect to Anki first.');
    assert.deepEqual(errors, []);
  } finally { await close(); }
});

test('cards that could not be read offer Retry only where it can help', { timeout: 30000 }, async () => {
  for (const [why, message, retries] of [
    [{ kind: 'bug', number: 7 }, 'The cards couldn’t be read.', 1],
    [{ kind: 'changed', what: 'file' }, 'The file changed since it was checked. Choose it again.', 0],
  ] as const) {
    const { page, errors, close } = await mount(`
      import { RuntimeError } from '@mlearn/runtime-client';
      import { StagedCards } from './apps/client/src/features/exchange/StagedCards';
      const client = { importedSets: async () => { throw new RuntimeError(${JSON.stringify(why)}, 'refused'); }, availablePackages: async () => [] };
      createRoot(document.getElementById('root')).render(<StagedCards client={client} source="file" packages={[]} />);
    `);
    try {
      await expect(page.getByRole('alert')).toContainText(message);
      await expect(page.getByRole('button', { name: 'Retry reading the cards', exact: true })).toHaveCount(retries);
      assert.deepEqual(errors, []);
    } finally { await close(); }
  }
});

test('a failed package install is reported once, in its package row, with one Retry and no second Install', { timeout: 30000 }, async () => {
  const { page, errors, close } = await mount(`
    import { LanguagePackageInstall } from './apps/client/src/features/settings/LanguagePackageInstall';
    const english = { id: 'english', version: '0.1.13', displayName: 'English', capabilities: ['read'] };
    const command = { commandId: 'c1', packageId: 'english' };
    const failure = { message: 'This language package wasn’t installed.', detail: 'signature mismatch' };
    const install = {
      command, status: { command, phase: 'failed', failure: { kind: 'bug', number: 12 }, downloadedBytes: 0, totalBytes: null },
      submitting: false, cancelRequested: null, installError: failure, readError: null, cancelError: null, refreshError: null,
      canStart: true, canReplay: false, start: () => {}, replay: () => {}, cancel: async () => {}, retryRead: () => {}, retryRefresh: () => {},
    };
    const snapshot = { protocolVersion: 1, revision: 1, theme: {}, codePolicy: 'desktop-downloaded', catalogConfigured: true,
      installedPackages: [] };
    const client = { availablePackages: async () => [english] };
    createRoot(document.getElementById('root')).render(
      <LanguagePackageInstall client={client} snapshot={snapshot} install={install} onRemoved={async () => {}} />);
  `);
  try {
    await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
    await expect(page.getByRole('alert')).toHaveCount(1);
    await expect(page.getByRole('alert')).toHaveText('This language package wasn’t installed.');
    await expect(page.getByRole('button', { name: /^Retry/ })).toHaveCount(1);
    const row = page.locator('[data-row="English"]');
    await expect(row).toHaveCount(1);
    await expect(row.getByRole('alert')).toHaveText('This language package wasn’t installed.');
    await expect(row.getByRole('button', { name: 'Retry installation', exact: true })).toBeEnabled();
    await expect(page.getByRole('button', { name: 'Install English', exact: true })).toHaveCount(0);
    assert.deepEqual(errors, []);
  } finally { await close(); }
});

test('Devices says which version problem stopped a sync and how far a clock is off, never an identifier', { timeout: 30000 }, async () => {
  const { page, errors, close } = await mount(`
    import { Devices } from './apps/client/src/features/settings/Devices';
    const id = 'ab12cd34'.repeat(8);
    const status = { name: 'MacBook Air', peers: [{ id, name: null, lastSync: null, clockAhead: null }], conflicts: [], nearby: [],
      port: null, address: null, relay: null, pin: null, failed: false, otherVersion: false, warnLimit: false };
    const told = { ...status, peers: [{ id, name: 'iPhone', lastSync: '2026-12-24 15:51:16', clockAhead: -135 }] };
    const client = { devices: async command => command.kind === 'connect' ? { ...status, failed: true, otherVersion: true }
      : command.kind === 'discover' ? told : status };
    createRoot(document.getElementById('root')).render(<Devices client={client} />);
  `);
  try {
    await expect(page.getByText('Paired device', { exact: true })).toBeVisible();
    await page.getByLabel('Address and port').fill('127.0.0.1:5000');
    await page.getByRole('textbox', { name: 'Pairing PIN' }).fill('12345678');
    await page.getByRole('button', { name: 'Pair and sync', exact: true }).click();
    await expect(page.getByRole('alert')).toHaveText('The other device has a different version of mLearn. Update both, then try again.');
    await page.getByRole('button', { name: 'Find nearby', exact: true }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByText('iPhone', { exact: true })).toBeVisible();
    await expect(page.getByText('Its clock is 2 h 15 min behind', { exact: true })).toBeVisible();
    await expect(page.getByText(/ab12cd34|UTC/)).toHaveCount(0);
    assert.deepEqual(errors, []);
  } finally { await close(); }
});

/** What goes on by itself: the page sets `window.now` and says with `window.change()` that something changed. */
const goesOn = `
  let count = 0;
  const waiting = new Set();
  window.change = now => { window.now = now; count++; for (const answer of waiting) answer(count); waiting.clear(); };
  const nextChange = (topic, after) => after !== count ? Promise.resolve(count) : new Promise(resolve => waiting.add(resolve));
`;
const change = (page: Page, now: string) => page.evaluate(now => Reflect.get(window, 'change')(now), now);

test('what goes on by itself is followed past a read that failed, and nobody has to press Retry', { timeout: 60000 }, async () => {
  const pages = [
    { name: 'Devices', going: '12345678', failed: 'Connection failed. Check both devices and try again.', done: 'iPhone', source: `
      import { Devices } from './apps/client/src/features/settings/Devices';
      const closed = { name: 'Desk', port: null, address: null, pin: null, failed: false, otherVersion: false, nearby: [], peers: [], relay: null, conflicts: [], warnLimit: false };
      const now = {
        going: () => ({ ...closed, port: 5000, address: '192.168.1.2:5000', pin: '12345678' }),
        failed: () => { throw new Error('lost'); },
        done: () => ({ ...closed, peers: [{ id: 'ab12cd34'.repeat(8), name: 'iPhone', lastSync: '2026-12-24 15:51:16', clockAhead: null, unconfirmed: false }] }),
      };
      const client = { nextChange, devices: async () => now[window.now]() };
      createRoot(document.getElementById('root')).render(<Devices client={client} />);` },
    { name: 'Anki', going: 'Updating 2 notes…', failed: 'The cards couldn’t be read.', done: 'Updating 1 note…', source: `
      import { ImportedSetups } from './apps/client/src/features/exchange/ImportedSetups';
      const kind = { from: 'anki', kind: '1', name: 'Basic', groups: [{ id: '1', name: 'Words' }], columnNames: ['Front'], rows: 2, findings: [],
        setup: { leftOut: true, language: null, columns: {} }, state: 'left_out', importable: false, examples: [] };
      const left = left => ({ source: null, question: null, questions: 0, sets: [kind], read: 2, total: 2, left });
      const now = { going: () => left(2), failed: () => { throw new Error('lost'); }, done: () => left(1) };
      const client = { nextChange, availablePackages: async () => [], importedSets: async () => now[window.now]() };
      createRoot(document.getElementById('root')).render(<ImportedSetups client={client} packages={[]} />);` },
  ];
  for (const { name, going, failed, done, source } of pages) {
    const { page, errors, close } = await mount(`window.now = 'going';${goesOn}${source}`);
    try {
      await expect(page.getByText(going, { exact: true }), name).toBeVisible();
      await change(page, 'failed');
      await expect(page.getByRole('alert'), name).toContainText(failed);
      await change(page, 'done');
      await expect(page.getByText(done, { exact: true }), name).toBeVisible();
      await expect(page.getByRole('alert'), name).toHaveCount(0);
      assert.deepEqual(errors, []);
    } finally { await close(); }
  }
});

test('a Settings page that could not be read says so with Retry, and Retry reads it', { timeout: 60000 }, async () => {
  const pages = [
    { name: 'Devices', message: 'Devices couldn’t be loaded.', retry: 'Retry loading devices', loaded: 'Show pairing PIN', source: `
      import { Devices } from './apps/client/src/features/settings/Devices';
      const status = { name: 'Desk', port: null, address: null, pin: null, failed: false, otherVersion: false, nearby: [], peers: [], relay: null, conflicts: [], warnLimit: false };
      const client = { devices: async () => { if (window.broken) throw new Error('status'); return status; } };
      createRoot(document.getElementById('root')).render(<Devices client={client} />);` },
    { name: 'Institutions', message: 'Accounts couldn’t be loaded.', retry: 'Retry loading accounts', loaded: 'Connect', source: `
      import { ManagedAccounts } from './apps/client/src/features/settings/ManagedAccounts';
      const client = { managed: async () => { if (window.broken) throw new Error('list'); return []; } };
      createRoot(document.getElementById('root')).render(<ManagedAccounts client={client} />);` },
    { name: 'Anki', message: 'Anki settings couldn’t be loaded.', retry: 'Retry loading Anki settings', loaded: 'Check again', source: `
      import { AnkiConnection } from './apps/client/src/features/exchange/AnkiConnection';
      const settings = { revision: 1, endpoint: 'http://127.0.0.1:9', deck: 'Vocabulary', noteType: 'Basic', phraseField: 'Front', soundField: '', meaningField: 'Back' };
      const client = {
        ankiSettings: async () => { if (window.broken) throw new Error('settings'); return settings; },
        importedSets: async () => ({ source: null, question: null, questions: 0, sets: [], read: 0, total: 0, left: 0 }), availablePackages: async () => [],
      checkAnki: async () => ({ peer: { state: 'unavailable', why: 'silent' }, linked: 0 }),
      };
      createRoot(document.getElementById('root')).render(<AnkiConnection client={client} packages={[{ value: 'en', label: 'English' }]} />);` },
  ];
  for (const { name, message, retry, loaded, source } of pages) {
    const { page, errors, close } = await mount(`window.broken = true;${source}`);
    try {
      await expect(page.getByRole('alert'), name).toHaveText(message);
      const again = page.getByRole('button', { name: retry, exact: true });
      await expect(again, name).toBeEnabled();
      await page.evaluate(() => Reflect.set(window, 'broken', false));
      await again.click();
      await expect(page.getByRole('button', { name: loaded, exact: true }), name).toBeVisible();
      await expect(page.getByText(message, { exact: true }), name).toHaveCount(0);
      assert.deepEqual(errors, [], name);
    } finally { await close(); }
  }
});

test('devices: with an address and a PIN entered, pairing with them is the one primary action', { timeout: 30000 }, async () => {
  const { page, errors, close } = await mount(`
    import { Devices } from './apps/client/src/features/settings/Devices';
    const status = { name: 'Desk', port: null, address: null, pin: null, failed: false, otherVersion: false, nearby: [], peers: [], relay: null, conflicts: [], warnLimit: false };
    createRoot(document.getElementById('root')).render(<Devices client={{ devices: async () => status }} />);
  `);
  try {
    const show = page.getByRole('button', { name: 'Show pairing PIN', exact: true });
    await expect(show).toHaveAttribute('data-variant', 'primary');
    await page.getByRole('textbox', { name: 'Address and port', exact: true }).fill('192.168.1.2:4100');
    await page.getByRole('textbox', { name: 'Pairing PIN', exact: true }).fill('12345678');
    await expect(page.getByRole('button', { name: 'Pair and sync', exact: true })).toHaveAttribute('data-variant', 'primary');
    await expect(show).toHaveAttribute('data-variant', 'secondary');
    assert.deepEqual(errors, []);
  } finally { await close(); }
});

test('an import can start with languages that arrive after the file was read', async () => {
  const { page, close } = await mount(`
    import { ExchangeImport } from './apps/client/src/features/exchange/ExchangeImport';
    const tally = { created: 1, reused: 0, updated: 0, reviews: 0, issues: [] };
    const client = {
      inspectExchange: async () => ({ source: 'one', format: 'mlearn_archive', title: 'Words', media: 0, reviews: 0, issues: [],
        groups: [{ packageId: 'org.example.tide', items: 1, imported: 0 }] }),
      importExchange: async (source, packageId) => { window.imported = packageId; return { processed: 1, total: 1, next: null, source: null, tally }; },
      releaseExchange: async () => {},
    };
    const host = { pickSource: async () => ({ path: '/words.zip', release: async () => {} }) };
    function App() {
      const [packages, setPackages] = React.useState(null);
      window.arrive = found => setPackages(found);
      return <ExchangeImport client={client} host={host} packages={packages} />;
    }
    createRoot(document.getElementById('root')).render(<App />);
  `);
  try {
    await page.getByRole('button', { name: 'Choose file to import' }).click();
    const start = page.getByRole('button', { name: /^Import (Items|A language|Tide)/ });
    await expect(start).toBeDisabled();
    const missing = page.getByText('Install this language in Settings › Languages to import these items.');
    await expect(page.getByText('Loading languages…')).toBeVisible();
    await expect(missing).toHaveCount(0);
    const arrive = (found: { value: string; label: string }[]) =>
      page.evaluate(found => (window as unknown as { arrive: (found: unknown) => void }).arrive(found), found);
    await arrive([]);
    await expect(missing).toBeVisible();
    await arrive([{ value: 'org.example.tide', label: 'Tide' }]);
    await expect(start).toBeEnabled({ timeout: 2_000 });
    await start.click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { imported?: string }).imported)).toBe('org.example.tide');
  } finally { await close(); }
});
