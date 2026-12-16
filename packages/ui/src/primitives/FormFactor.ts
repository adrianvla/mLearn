import { useSyncExternalStore } from 'react';
import { Platform, useWindowDimensions } from 'react-native';

export type FormFactor = 'phone' | 'tablet' | 'desktop';

const coarse = Platform.OS === 'web' && typeof matchMedia === 'function' ? matchMedia('(pointer: coarse)') : null;
const subscribe = (listener: () => void) => {
  coarse?.addEventListener('change', listener);
  return () => coarse?.removeEventListener('change', listener);
};
const touch = () => Platform.OS !== 'web' || coarse?.matches === true;

/** The one owner of the touch/pointer split. A narrow desktop window stays a desktop: it has a pointer,
 * a keyboard and window chrome. Width alone separates phone from tablet, so a software keyboard that
 * shrinks the window's height never changes the arrangement while the learner types.
 */
export function useFormFactor(): FormFactor {
  const { width } = useWindowDimensions();
  return useSyncExternalStore(subscribe, touch, () => false) ? width < 700 ? 'phone' : 'tablet' : 'desktop';
}

/** Controls take the touch height on every touch device and in a narrow pointer window. */
export function useTouchLayout(): boolean {
  const { width } = useWindowDimensions();
  return useFormFactor() !== 'desktop' || width < 720;
}
