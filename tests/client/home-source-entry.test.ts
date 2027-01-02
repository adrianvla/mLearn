/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { failureNoticeStub } from './failure-notice-stub';

// The real Home screen with portable controls, router, runtime and source import
// replaced at their boundaries. `window.installed` decides whether a language exists.
function bundleHomeScreen() {
  return build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { HomeScreen } from './apps/client/src/features/home/HomeScreen';
      import { ViewPreferencesContext } from './apps/client/src/bootstrap/ViewPreferences';
      function App() {
        const [value, publish] = React.useState(null);
        return <ViewPreferencesContext.Provider value={{ value, publish }}><HomeScreen /></ViewPreferencesContext.Provider>;
      }
      createRoot(document.getElementById('root')).render(<App />);
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"' },
    plugins: [{
      name: 'home-host',
      setup(builder) {
        builder.onResolve({ filter: /^@mlearn\/ui\/page-context$/ }, () => ({ path: resolve('packages/ui/src/primitives/pageContext.ts') }));
        builder.onResolve({ filter: /^react-native$|^react-native-unistyles$|^expo-router$|^@mlearn\/ui\/|RuntimeProvider$|bootstrap\/tabBar$|^\.\.\/(source-entry|messenger|failure|learner|linguistic)$/ },
          args => ({ path: args.path, namespace: 'home-host' }));
        builder.onLoad({ filter: /.*/, namespace: 'home-host' }, args => {
          const common = `import React from 'react';`;
          let contents: string;
          switch (args.path) {
            case 'react-native':
              contents = `${common}
                export const useWindowDimensions = () => ({ width: 1280, height: 900 });
                export const View = ({ children }) => <div>{children}</div>;
                export const Image = ({ accessibilityLabel }) => <img alt={accessibilityLabel} />;
              `; break;
            case 'react-native-unistyles':
              contents = `const any = new Proxy(() => any, { get: () => any, apply: () => any });
                export const StyleSheet = { create: () => any };`; break;
            case 'expo-router':
              contents = `${common}
                window.navigations = [];
                const router = { push: to => window.navigations.push(to), navigate: to => window.navigations.push(to) };
                export const useRouter = () => router;
                export const useFocusEffect = callback => React.useEffect(callback, [callback]);
              `; break;
            case '../../bootstrap/RuntimeProvider':
              contents = `
                const english = { id: 'fixture.pkg', displayName: 'Fixture', capabilities: ['read'] };
                const client = {
                  snapshot: async () => ({ installedPackages: window.installed ? [english] : [], packageIssues: [] }),
                  recentSources: async () => [], recentDocuments: async () => [],
                  latestConversation: async () => null,
                };
                const host = { available: true, client };
                export const useRuntime = () => host;
              `; break;
            case '../../bootstrap/tabBar':
              contents = `export const nativeTabBar = false;`; break;
            case '../source-entry':
              contents = `export { documentTitle } from './apps/client/src/features/source-entry/documentTitle';
                
                window.picks = [];
                export function useSourceImport(packageId) {
                  return { busy: false, opening: null, error: null, cancel() {},
                    openDocument: async () => { window.picks.push(['document', packageId]); },
                    openVideo: async () => { window.picks.push(['video', packageId]); } };
                }
              `; break;
            case '../messenger':
              contents = `export const conversationPreviewText = () => '';`; break;
            case '../linguistic':
              contents = `export { languageName, languageOption } from './apps/client/src/features/linguistic/languageName';
                export const LanguageScope = ({ children }) => children; export const WritingNotice = () => null;`; break;
            case '../learner':
              contents = `export const NextStep = () => null;`; break;
            case '../failure':
              contents = `export const failure = (_, message) => ({ message, detail: null });`; break;
            case '@mlearn/ui/brand':
              contents = `export const logoSource = { uri: 'fixture-logo' };`; break;
            default:
              contents = `${common}
                export const AppShell = ({ header, children }) => <main><h1>{header.title}</h1>{header.beside}{header.actions}{header.rows}{children}</main>;
                export const useFormFactor = () => 'desktop';
                export const ControlCapsule = ({ children }) => <div>{children}</div>;
                export const CapsuleDivider = () => null;
                export const Row = ({ children }) => <div>{children}</div>;
                export const Text = ({ children }) => <span>{children}</span>;
                export const Button = ({ label, accessibilityLabel, testID, disabled, onPress }) =>
                  <button aria-label={accessibilityLabel ?? label} data-testid={testID} disabled={disabled} onClick={onPress}>{label}</button>;
                export const ActivityTile = ({ title, children, disabled, onPress }) =>
                  <section aria-label={title}><button aria-label={['Open ', title, ' activity']} disabled={disabled} onClick={onPress}>{title}</button>{children}</section>;
                export const SourceRow = ({ title }) => <div>{title}</div>;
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

test('Home source actions open the picker in one press and say in place why they need a language',
  { timeout: 30_000 }, async () => {
    const bundle = await bundleHomeScreen();
    assert.ok(bundle.outputFiles[0]);
    const browser = await chromium.launch({ headless: true });
    try {
      for (const installed of [false, true]) {
        const page = await browser.newPage();
        const errors: string[] = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.setContent('<div id="root"></div>');
        await page.evaluate(value => { (window as unknown as { installed: boolean }).installed = value; }, installed);
        await page.addScriptTag({ content: bundle.outputFiles[0].text });
        const read = page.getByTestId('home-open-read');
        const watch = page.getByTestId('home-open-watch');
        await expect(page.getByRole('button', { name: 'Get language packages', exact: true })).toBeVisible();
        if (!installed) {
          // Given no language: the unavailable activities say why, beside their actions.
          await expect(read).toBeDisabled();
          await expect(watch).toBeDisabled();
          await expect(page.getByText('Needs a language package.', { exact: true })).toHaveCount(3);
        } else {
          // When a language exists, one press opens each picker for it; Home does not navigate first.
          await expect(read).toBeEnabled();
          await expect(page.getByText('Needs a language package.', { exact: true })).toHaveCount(0);
          await read.click();
          await watch.click();
          assert.deepEqual(await page.evaluate('window.picks'), [['document', 'fixture.pkg'], ['video', 'fixture.pkg']]);
          assert.deepEqual(await page.evaluate('window.navigations'), []);
        }
        assert.deepEqual(errors, []);
        await page.close();
      }
    } finally {
      await browser.close();
    }
  });
