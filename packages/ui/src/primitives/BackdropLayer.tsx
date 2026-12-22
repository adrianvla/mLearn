import { Platform, View, type StyleProp, type ViewStyle } from 'react-native';

/** A non-interactive layer behind or over a surface's content (translucent material, scroll fade).
 * Only web composites backdrop blur and gradients; native surfaces draw their own fill, so nothing renders there. */
export function BackdropLayer({ style, testID }: { readonly style: StyleProp<ViewStyle>; readonly testID?: string }) {
  return Platform.OS === 'web' ? <View pointerEvents="none" style={style} testID={testID} /> : null;
}
