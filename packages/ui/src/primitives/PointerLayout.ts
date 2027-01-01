import { Platform, useWindowDimensions } from 'react-native';
import { useFormFactor } from './FormFactor';

/** Pointer layouts (web at desktop width) use the dense control heights; touch layouts keep 44 pt targets. */
export function pointerLayout(touchLayout: boolean) {
  return Platform.OS === 'web' && !touchLayout;
}

/** A touch device keeps the 44 px target at any width; only a pointer window gets the denser controls. */
export function useTouchLayout() {
  const narrow = useWindowDimensions().width < 720;
  return useFormFactor() !== 'desktop' || narrow;
}

/** A pointer control painted shorter than the touch target extends its hit box on the one styled element:
 * `pad` of transparent border above and below the painted padding box, pulled back by a negative margin so
 * the flow footprint and the paint stay those of the surface. The visible outline is drawn inside the
 * padding box, and the vertical corner radius grows by `pad` so the painted box keeps `radius`. */
export function extendedHit(pad: number, radius: number, outline: string | undefined) {
  return {
    borderTopWidth: pad, borderBottomWidth: pad, borderLeftWidth: 0, borderRightWidth: 0, borderColor: 'transparent',
    marginVertical: -pad, backgroundClip: 'padding-box', outlineOffset: -pad,
    borderRadius: `${radius}px / ${radius + pad}px`,
    boxShadow: outline === undefined ? undefined : `inset 0 0 0 1px ${outline}`,
  } as const;
}
