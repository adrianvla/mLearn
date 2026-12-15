import { useSyncExternalStore } from 'react';
import { Platform, useWindowDimensions } from 'react-native';

export type FormFactor = 'phone' | 'tablet' | 'desktop';

const coarse = Platform.OS === 'web' && typeof matchMedia === 'function' ? matchMedia('(pointer: coarse)') : null;
const subscribe = (listener: () => void) => {
  coarse?.addEventListener('change', listener);
  return () => coarse?.removeEventListener('change', listener);
};
const touch = () => Platform.OS !== 'web' || coarse?.matches === true;

/** The one owner of the touch/pointer split. A narrow desktop window stays a desktop: it has a
 * pointer, a keyboard and window chrome; only a touch device gets the phone or tablet arrangement.
 */
export function useFormFactor(): FormFactor {
  const { width } = useWindowDimensions();
  return useSyncExternalStore(subscribe, touch, () => false) ? width < 700 ? 'phone' : 'tablet' : 'desktop';
}
