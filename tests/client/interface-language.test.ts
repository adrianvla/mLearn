/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import ts from 'typescript';
import { chromium, expect } from '@playwright/test';

/** The real components on react-native-web, with a Russian catalogue that has the texts of this test. */
const russian = { 'failure.details': { text: 'Подробности', en: 'Details' }, 'dialog.close': { text: 'Закрыть', en: 'Close' }, 'source.page': { text: 'Страница {page:numeral}', en: 'Page {page:numeral}' },
  'reading.hide': { text: 'Скрыть чтение: {reading:quote}', en: 'Hide reading annotation: {reading:quote}' } };
const bundle = () => build({
  stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
    import React from 'react';
    import { createRoot } from 'react-dom/client';
    import { flushSync } from 'react-dom';
    import { quote, text } from '@mlearn/texts';
    import { TextsProvider } from '@mlearn/texts/react';
    import { Button } from './packages/ui/src/Button';
    import { FailureNotice } from './packages/ui/src/FailureNotice';
    import { Text } from './packages/ui/src/primitives/Text';
    import { TextField } from './packages/ui/src/TextField';
    import { WritingScope } from './packages/ui/src/primitives/Writing';
    import { initialTheme, resolveTheme } from './packages/theme/src/theme';
    window.__theme = resolveTheme(initialTheme);
    const root = createRoot(document.getElementById('root'));
    window.show = language => flushSync(() => root.render(<TextsProvider value={language}><WritingScope.Provider value="ja">
      <div data-testid="page"><Text>{text('source.page', { page: 1234 })}</Text></div>
      <div data-testid="missing"><Text>{text('action.search')}</Text></div>
      <div data-testid="label"><Text>{text('dialog.close')}</Text></div>
      <div data-testid="unmoved"><Text>Закрыть</Text></div>
      <div data-testid="quotation"><Text>{text('reading.hide', { reading: quote('はし', 'ja') })}</Text></div>
      <Button label={text('dialog.close')} icon="close" iconOnly onPress={() => {}} />
      <TextField label="Search" placeholder={text('dialog.close')} value="" />
      <FailureNotice message={text('source.page', { page: 7 })} detail="raw words" />
    </WritingScope.Provider></TextsProvider>));` },
  bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', alias: { 'react-native': 'react-native-web' },
  resolveExtensions: ['.web.tsx', '.web.ts', '.tsx', '.ts', '.web.js', '.js', '.mjs', '.json'], loader: { '.js': 'jsx', '.mjs': 'jsx' },
  define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_OS': '"web"', __DEV__: 'false', global: 'window' },
  plugins: [{ name: 'host', setup(builder) {
    builder.onLoad({ filter: /catalogue\/ru\.json$/ }, () => ({ loader: 'json', contents: JSON.stringify(russian) }));
    builder.onResolve({ filter: /^react-native-(unistyles|svg)$/ }, args => ({ path: args.path, namespace: 'host' }));
    builder.onLoad({ filter: /.*/, namespace: 'host' }, args => ({ loader: 'tsx', resolveDir: resolve('.'), contents: args.path === 'react-native-svg'
      ? 'export default () => null; export const Path = () => null;'
      : `const flat = value => { if (!value || typeof value !== 'object') return value; const { _web, ...rest } = value; return { ...rest, ..._web }; };
        export const StyleSheet = { create: make => new Proxy({}, { get: (_, key) => { const value = (typeof make === 'function' ? make(window.__theme) : make)[key];
          return typeof value === 'function' ? (...args) => flat(value(...args)) : flat(value); } }) };
        export const useUnistyles = () => ({ theme: window.__theme });` }));
  } }],
});

test('another language redraws texts, labels and an open failure in place, and its own letters are no quotation', async () => {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    await page.setContent('<div id="root"></div>');
    await page.addScriptTag({ content: (await bundle()).outputFiles[0]!.text });
    const show = (language: string) => page.evaluate(next => Reflect.get(window, 'show')(next), language);
    await show('en');
    await expect(page.getByTestId('page')).toHaveText('Page 1234');
    // One piece of text, so that its letters stand as in a text without a value.
    assert.equal(await page.getByTestId('page').evaluate(node => { const walk = document.createTreeWalker(node, NodeFilter.SHOW_TEXT); let pieces = 0; while (walk.nextNode()) pieces += 1; return pieces; }), 1);
    await expect(page.getByRole('alert')).toHaveText('Page 7');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page.locator('body [lang="en"]')).toHaveCount(0);
    await page.getByRole('button', { name: 'Details', exact: true }).click();
    await expect(page.getByText('raw words')).toBeVisible();

    await show('ru');
    await expect(page.getByTestId('page')).toHaveText('Страница 1234');
    // The page is Russian for a screen reader too, and a text without a translation says that it is English.
    await expect(page.locator('html')).toHaveAttribute('lang', 'ru');
    await expect(page.locator('body [lang="en"]')).toHaveText(['Search']);
    await expect(page.getByRole('button', { name: 'Закрыть', exact: true })).toBeVisible();
    await expect(page.getByPlaceholder('Закрыть')).toBeVisible();
    await expect(page.getByRole('alert')).toHaveText('Страница 7');
    // The failure is still open: nothing was loaded again.
    await expect(page.getByRole('button', { name: 'Подробности', exact: true })).toHaveAttribute('aria-expanded', 'true');
    await expect(page.getByText('raw words')).toBeVisible();
    // Only what the text itself names as Japanese is Japanese. A text without a key is still judged by its letters.
    await expect(page.getByTestId('label').locator('[lang]')).toHaveCount(0);
    await expect(page.getByTestId('quotation').locator('[lang="ja"]')).toHaveText('はし');
    await expect(page.getByTestId('unmoved').locator('[lang="ja"]')).toHaveText('Закрыть');

    await show('xx-long');
    await expect(page.getByTestId('label')).toHaveText('⟦Ćlöšé~~⟧');
    assert.equal(await page.getByRole('button', { name: '⟦Ćlöšé~~⟧', exact: true }).count(), 1);
  } finally { await browser.close(); }
});

/** What the compiler says about a text of a feature. */
const complaints = (lines: readonly string[]) => {
  const { options } = ts.getParsedCommandLineOfConfigFile(resolve('apps/client/tsconfig.json'), { noEmit: true }, { ...ts.sys, onUnRecoverableConfigFileDiagnostic: () => {} })!;
  const file = resolve('apps/client/src/written.tsx');
  const host = ts.createCompilerHost(options);
  const { getSourceFile, fileExists } = host;
  host.fileExists = name => name === file || fileExists(name);
  host.getSourceFile = (name, target) => name === file ? ts.createSourceFile(name, `import { text } from '@mlearn/texts';
    import { Text } from '@mlearn/ui/text';
    ${lines.map((line, index) => `export const a${index} = ${line};`).join('\n    ')}`, target, true) : getSourceFile(name, target);
  const program = ts.createProgram([file], options, host);
  const source = program.getSourceFile(file);
  const wrong = program.getSemanticDiagnostics(source).map(found => source!.getLineAndCharacterOfPosition(found.start!).line - 2);
  return [...new Set(wrong)];
};

test('an element beside a phrase does not compile, because it would not be drawn, and values beside one do', () => {
  assert.deepEqual(complaints(["<Text>{text('dialog.close')}</Text>", "<Text>{text('dialog.close')} {3}{null}</Text>", '<Text>Close <Text>now</Text></Text>',
    "<Text>{text('dialog.close')}<Text>now</Text></Text>", "<Text>{text('dialog.close')} {[<Text key=\"a\">now</Text>]}</Text>"]), [3, 4]);
});
