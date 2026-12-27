import { useState, type ReactNode } from 'react';
import { Text as NativeText, View } from 'react-native';
import { useLocalSearchParams } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { useUnistyles } from 'react-native-unistyles';
import { Text } from '@mlearn/ui/text';
import { useDocumentWriting, useWritingFont } from '@mlearn/ui/writing';
import ShapesDocument from './ShapesDocument';
import shapes from './shapes.json';

// Only in builds of the picture test (place.mjs). The app's own components draw the first two frames; the others hold
// the same characters in fonts named outright. compare.mjs knows the frames by their colours.
const cell = 22;
const letters = [...shapes.characters];
const Frame = ({ color, ground = '#ffffff', rows }: { readonly color: string; readonly ground?: string; readonly rows: readonly ((letter: string) => ReactNode)[] }) =>
  <View style={{ borderWidth: 3, borderColor: color, backgroundColor: ground }}>
    {rows.map((draw, row) => <View key={row} style={{ flexDirection: 'row' }}>
      {letters.map(letter => <View key={letter} style={{ width: cell, height: cell, overflow: 'hidden', alignItems: 'center', justifyContent: 'center' }}>
        {draw(letter)}</View>)}
    </View>)}
  </View>;
const inFont = (fontFamily: string, fontWeight: '400' | '500' | '600' = '400', fontSize = 16) => (letter: string) =>
  <NativeText style={{ fontFamily, fontWeight, fontSize, color: '#111111' }}>{letter}</NativeText>;

export default function ShapesPage() {
  const params = useLocalSearchParams<{ fonts?: string; check?: string }>();
  const insets = useSafeAreaInsets();
  const [drawn, setDrawn] = useState(false);
  const { theme } = useUnistyles();
  const [ja, hans, hant, ko] = shapes.tags;
  const family = theme.typography.body._web.fontFamily;
  const writings = [useDocumentWriting(ja, family), useDocumentWriting(hans, family), useDocumentWriting(hant, family), useDocumentWriting(ko, family)];
  const fonts = [useWritingFont(ja), useWritingFont(hans), useWritingFont(hant), useWritingFont(ko)];
  const known = params.fonts && params.fonts in shapes.fonts ? shapes.fonts[params.fonts as keyof typeof shapes.fonts] : null;
  const families = known ? [...known.plain, ...known.serif].map(([, name]) => name) : [];
  if (fonts.some(font => font.state === 'pending')) return null;
  return <View style={{ flex: 1, paddingTop: insets.top, flexDirection: 'row', flexWrap: 'wrap', alignContent: 'flex-start', alignItems: 'flex-start', gap: 6, backgroundColor: '#ffffff' }}>
    {/* The app's text has the colour of its theme, light or dark, so it stands on the ground of that theme. */}
    <Frame color="#ff00ff" ground={theme.surfaceRoles.page.background} rows={(['body', 'groupTitle'] as const).flatMap(variant => shapes.tags.map(tag =>
      (letter: string) => <Text variant={variant} writing={tag}>{letter}</Text>))} />
    <View style={{ width: cell * letters.length + 6, height: cell * shapes.tags.length * 3 + 6 }}>
      <ShapesDocument letters={letters} cell={cell} writings={writings} onDrawn={async () => { setDrawn(true); }}
        dom={{ scrollEnabled: false, style: { width: cell * letters.length + 6, height: cell * shapes.tags.length * 3 + 6 } }} />
    </View>
    {known ? <Frame color="#0000ff" rows={families.map(name => inFont(name))} /> : null}
    {known ? <Frame color="#ff8800" rows={known.plain.map(([, name]) => inFont(name, '600'))} /> : null}
    {known && params.check ? <Frame color="#00ccff" rows={families.map(name => inFont(name, '500', 18))} /> : null}
    {drawn ? <NativeText testID="letter-shapes-ready" style={{ fontSize: 8 }}>
      {shapes.tags.map((tag, at) => `${tag} ${fonts[at].state}`).join(', ')}</NativeText> : null}
  </View>;
}
