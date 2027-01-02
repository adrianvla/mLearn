/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';

test('what a page says about its words holds in everything it opens over itself on a phone', { timeout: 30_000 }, async () => {
  // The phone's own portals of the library, which draw at a host beside the page. Only what draws pixels is replaced.
  const bundle = await build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React, { useRef } from 'react';
      import { createRoot } from 'react-dom/client';
      import { PortalHost } from '@rn-primitives/portal';
      import { View } from 'react-native';
      import { Dialog } from './packages/ui/src/Dialog';
      import { ContextPanel } from './packages/ui/src/ContextPanel';
      import { Menu } from './packages/ui/src/Menu';
      import { Select } from './packages/ui/src/Select';
      import { useTooltip } from './packages/ui/src/primitives/Tooltip';
      import { GroundContext } from './packages/ui/src/primitives/Ground';
      import { WritingScope } from './packages/ui/src/primitives/Writing';
      import { TextEnvironment, ViewPreferencesContext } from './apps/client/src/bootstrap/ViewPreferences';
      import { ScopedTextColoring } from './apps/client/src/features/linguistic/textColoringContext';
      import { LinguisticWord } from './apps/client/src/features/linguistic/LinguisticWord';
      const word = <LinguisticWord text="word" presentation={{ readings: [{ start: 0, end: 4, text: 'reading' }], labels: [], contours: [], levels: [] }} />;
      const bounds = { x: 0, y: 0, width: 10, height: 10 };
      const anchor = { ...bounds, measure: done => done(bounds), subscribe: () => () => {}, restoreFocus() {} };
      function Hinted() {
        const target = useRef(null);
        const { tooltip, open } = useTooltip(target, 'hint');
        return <View ref={target}><button onClick={open}>ask</button>{tooltip}</View>;
      }
      const parts = {
        dialog: <Dialog open onOpenChange={() => {}} title="Title" focusTarget={() => null}>{word}</Dialog>,
        panel: <ContextPanel title="Title" anchor={anchor} onClose={() => {}}>{word}</ContextPanel>,
        menu: <Menu label="More" actions={[{ id: 'one', label: 'action', onPress() {} }]} />,
        select: <Select label="More" value="one" options={[{ value: 'one', label: 'action' }]} onValueChange={() => {}} />,
        hint: <Hinted />,
      };
      const root = createRoot(document.getElementById('root'));
      const marks = [{ environment: 'watch', level: true, reading: true }];
      window.show = part => root.render(<ViewPreferencesContext.Provider value={{ value: { marks }, publish() {} }}>
        <div id="page"><TextEnvironment.Provider value="watch"><WritingScope.Provider value="ja"><GroundContext.Provider value="media">
          <ScopedTextColoring.Provider value="colours" key={part}>{parts[part]}</ScopedTextColoring.Provider>
        </GroundContext.Provider></WritingScope.Provider></TextEnvironment.Provider></div>
        <div id="over"><PortalHost /></div>
      </ViewPreferencesContext.Provider>);
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    loader: { '.mjs': 'jsx' }, define: { 'process.env.NODE_ENV': '"production"' },
    plugins: [{
      name: 'phone',
      setup(builder) {
        // Without this the library takes its browser variant, whose portal keeps everything.
        builder.onResolve({ filter: /^@rn-primitives\/(dialog|dropdown-menu|select)$/ }, args => {
          const name = args.path.split('/')[1]!;
          return { path: resolve(`node_modules/@rn-primitives/${name}/dist/${name}.mjs`) };
        });
        builder.onResolve({ filter: /^react-native(-unistyles|-safe-area-context)?$|^@mlearn\/ui\/inline-word$|\/(Button|Icon|Text|BackdropLayer|SheetGrabber|KeyboardAvoidingView|FormFactor|Provider)$/ },
          args => ({ path: args.path, namespace: 'drawn' }));
        builder.onLoad({ filter: /.*/, namespace: 'drawn' }, args => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: args.path === 'react-native' ? `
            import React, { useImperativeHandle, useRef } from 'react';
            export const Platform = { OS: 'android', select: options => options.android ?? options.default };
            export const View = React.forwardRef(({ children, testID, onPress }, ref) => {
              const node = useRef(null);
              useImperativeHandle(ref, () => Object.assign(node.current, { measure: done => done(0, 0, 10, 10, 0, 0),
                measureInWindow: done => done(0, 0, 10, 10), scrollTo() {} }));
              return <div ref={node} data-testid={testID} onClick={onPress}>{children}</div>;
            });
            export const Pressable = View, ScrollView = View, Text = View;
            const listen = () => ({ remove() {} });
            export const BackHandler = { addEventListener: listen }, Keyboard = { addListener: listen };
            export const AccessibilityInfo = { sendAccessibilityEvent() {}, setAccessibilityFocus() {} };
            export const findNodeHandle = () => null;
            export const useWindowDimensions = () => ({ width: 390, height: 844 });
            export const Dimensions = { get: useWindowDimensions, addEventListener: listen };
          ` : args.path === 'react-native-unistyles' ? `
            import { initialTheme, resolveTheme } from './packages/theme/src/theme';
            const theme = resolveTheme(initialTheme);
            export const StyleSheet = { create: made => typeof made === 'function' ? made(theme) : made, hairlineWidth: 1 };
            export const useUnistyles = () => ({ theme });
          ` : args.path === 'react-native-safe-area-context' ? `
            export const useSafeAreaInsets = () => ({ top: 0, right: 0, bottom: 0, left: 0 });
          ` : args.path === '@mlearn/ui/inline-word' ? `
            export const InlineWordContent = ({ segments, coloring }) => <span data-testid="word" title={coloring}>
              {segments.map(segment => segment.reading?.text ?? segment.text).join('')}</span>;
            export const InlineWordControl = ({ children }) => children;
            export const levelFor = () => undefined;
          ` : `
            import React from 'react';
            import { useTexts } from '@mlearn/texts/react';
            import { View } from 'react-native';
            import { useGround } from './packages/ui/src/primitives/Ground';
            import { useWritingTag } from './packages/ui/src/primitives/Writing';
            export const Button = React.forwardRef(({ label, onPress }, ref) => <View ref={ref} onPress={onPress}>
              <span data-ground={useGround()} lang={useWritingTag(true)}>{useTexts()(label)}</span></View>);
            export const Text = React.forwardRef(({ children, quotes }, ref) => <span ref={ref} data-ground={useGround()}
              lang={useWritingTag(quotes ?? true)}>{typeof children === 'object' && children?.key ? useTexts()(children) : children}</span>);
            export const Icon = () => null, BackdropLayer = Icon, SheetGrabber = Icon;
            export const KeyboardAvoidingView = ({ children }) => <>{children}</>;
            export const useFormFactor = () => 'phone';
            export const useSourceLift = () => ({ lift: 0, setLift() {} });
          `,
        }));
      },
    }],
  });
  assert.ok(bundle.outputFiles[0]);
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage();
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setContent('<div id="root"></div>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    const over = page.locator('#over');
    const show = (part: string) => page.evaluate(`show(${JSON.stringify(part)})`);
    for (const part of ['dialog', 'panel']) {
      await show(part);
      const word = over.getByTestId('word');
      await expect(word, `${part}: ${errors.join()}`).toContainText('reading');
      await expect(word).toHaveAttribute('title', 'colours');
      await expect(over.getByText('Title')).toHaveAttribute('lang', 'ja');
    }
    for (const part of ['menu', 'select']) {
      await show(part);
      await page.locator('#page').getByText(part === 'menu' ? 'More' : 'action').click();
      const action = over.getByText('action');
      await expect(action, `${part}: ${errors.join()}`).toHaveAttribute('lang', 'ja');
      await expect(action).toHaveAttribute('data-ground', 'media');
    }
    await show('hint');
    await page.getByRole('button', { name: 'ask' }).click();
    await expect(over.getByText('hint')).toHaveAttribute('lang', 'ja');
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
});
