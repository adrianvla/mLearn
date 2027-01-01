/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { failureNoticeStub } from './failure-notice-stub';

// The real Plan screen with portable controls, router, runtime and the Plan's read-only panels replaced at their boundaries.
function bundlePlanScreen() {
  return build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { PlanScreen } from './apps/client/src/features/plan/PlanScreen';
      createRoot(document.getElementById('root')).render(<PlanScreen />);
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"' },
    plugins: [{
      name: 'plan-host',
      setup(builder) {
        builder.onResolve({ filter: /^react-native$|^react-native-unistyles$|^expo-router$|^@mlearn\/ui\/|RuntimeProvider$|^\.\.\/navigation$|^\.\.\/(learner|linguistic)$|^\.\/(Coverage|AssessmentResultView|OutcomeAttribution)$/ },
          args => ({ path: args.path, namespace: 'plan-host' }));
        builder.onLoad({ filter: /.*/, namespace: 'plan-host' }, args => {
          const common = `import React from 'react';`;
          let contents: string;
          switch (args.path) {
            case 'react-native':
              contents = `${common} export const View = ({ children, testID }) => <div data-testid={testID}>{children}</div>;`; break;
            case 'react-native-unistyles':
              contents = `const any = new Proxy(() => any, { get: () => any, apply: () => any });
                export const StyleSheet = { create: () => any };`; break;
            case 'expo-router':
              contents = `${common}
                const router = { push() {}, navigate() {}, setParams() {} };
                export const useRouter = () => router;
                export const useLocalSearchParams = () => ({});
                export const useFocusEffect = callback => React.useEffect(callback, [callback]);
              `; break;
            case '../../bootstrap/RuntimeProvider':
              contents = `
                import { RuntimeError } from '@mlearn/runtime-client';
                window.saves = []; window.loads = 0; window.failNextSave = false;
                const goal = { packageId: 'fixture.pkg', outcomeId: 'outcome-1', groups: ['group-1'],
                  deadline: '2027-07-04', dailyMinutes: 20, revision: 1 };
                const client = {
                  snapshot: async () => { window.loads += 1;
                    return { installedPackages: [{ id: 'fixture.pkg', displayName: 'Fixture', capabilities: ['links'] }] }; },
                  planGoals: async () => [goal],
                  describeLanguage: async () => ({ catalog: { outcomes: [{ id: 'outcome-1', label: 'Outcome', attribution: null,
                    groups: [{ id: 'group-1', label: 'Group one' }] }] } }),
                  collection: async () => ({ state: 'unavailable', failure: { kind: 'needs_setup', what: 'words' } }),
                  savePlanGoal: async value => {
                    window.saves.push(value);
                    if (window.failNextSave) { window.failNextSave = false; throw new RuntimeError('declined', 'Plan goal deadline is invalid'); }
                    return { ...value, revision: value.revision + 1 };
                  },
                };
                const host = { available: true, client };
                export const useRuntime = () => host;
              `; break;
            case '../navigation':
              contents = `${common}
                export const useActivityHeader = () => ({});
                export const ActivityCapsule = () => null;`; break;
            case '../learner':
              contents = `export const NextStep = () => null;`; break;
            case '../linguistic':
              contents = `export { languageName, languageOption } from './apps/client/src/features/linguistic/languageName';
                export { openingLanguage } from './apps/client/src/features/linguistic/openingLanguage';
                export const LanguageScope = ({ children }) => children;`; break;
            case './Coverage': case './AssessmentResultView': case './OutcomeAttribution':
              contents = `export const ${args.path.slice(2)} = () => null;`; break;
            default:
              contents = `${common}
                export const AppShell = ({ header, children }) => <main><h1>{header.title}</h1>{header.beside}{header.actions}{header.rows}{children}</main>;
                export const Panel = ({ children }) => <section>{children}</section>;
                export const Section = ({ title, children }) => <section aria-label={title}>{children}</section>;
                export const Row = ({ children }) => <div>{children}</div>;
                export const useFormFactor = () => 'desktop';
                export const divider = () => ({});
                export const Text = ({ children }) => <span>{children}</span>;
                export const Button = ({ label, accessibilityLabel, disabled, onPress }) =>
                  <button aria-label={accessibilityLabel ?? label} disabled={disabled} onClick={onPress}>{label}</button>;
                export const TextField = ({ label, value, onChangeText }) =>
                  <input aria-label={label} value={value} onChange={e => onChangeText(e.target.value)} />;
                export const SegmentedControl = () => null;
                export const Select = ({ label, options, value, onValueChange }) =>
                  <select aria-label={label} value={value} onChange={e => onValueChange(e.target.value)}>
                    {options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
                  </select>;
                ${failureNoticeStub}
              `;
          }
          return { contents, loader: 'tsx', resolveDir: resolve('.') };
        });
      },
    }],
  });
}

test('a scope deadline must be a real date, and a failed save is retried beside Save',
  { timeout: 30_000 }, async () => {
    const bundle = await bundlePlanScreen();
    assert.ok(bundle.outputFiles[0]);
    const browser = await chromium.launch({ headless: true });
    try {
      const page = await browser.newPage();
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.setContent('<div id="root"></div>');
      await page.addScriptTag({ content: bundle.outputFiles[0].text });
      const deadline = page.getByLabel('Deadline (YYYY-MM-DD)', { exact: true });
      const save = page.getByRole('button', { name: 'Save changes', exact: true });
      await expect(deadline).toHaveValue('2027-07-04');

      // Given a deadline with the right shape but no such day, the hint shows beside the field and Save stays off.
      await deadline.fill('2027-13-45');
      await expect(page.getByText('Use a date like 2027-07-04.', { exact: true })).toBeVisible();
      await expect(save).toBeDisabled();

      // When a valid change is refused once, Retry repeats the save rather than reloading the page.
      await deadline.fill('2027-07-05');
      await expect(page.getByText('Use a date like 2027-07-04.', { exact: true })).toHaveCount(0);
      await page.evaluate(() => { (window as unknown as { failNextSave: boolean }).failNextSave = true; });
      await save.click();
      await expect(page.getByRole('alert')).toHaveText('Your scope couldn’t be saved.');
      const loads = await page.evaluate('window.loads');
      await page.getByRole('button', { name: 'Retry', exact: true }).click();
      await expect(page.getByRole('alert')).toHaveCount(0);
      const saves = await page.evaluate<{ deadline: string }[]>('window.saves');
      assert.deepEqual(saves.map(value => value.deadline), ['2027-07-05', '2027-07-05']);
      assert.equal(await page.evaluate('window.loads'), loads);
      assert.deepEqual(errors, []);
    } finally {
      await browser.close();
    }
  });
