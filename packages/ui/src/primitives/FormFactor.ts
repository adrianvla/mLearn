import { useSyncExternalStore } from 'react';
import { Keyboard, Platform, useWindowDimensions } from 'react-native';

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

// Native reports the software keyboard directly. On a touch web device, focusing an editable
// element is what raises it; focus settles after focusout, so the snapshot is read a task later.
let nativeKeyboard = false;
const editing = () => {
  const element = typeof document === 'undefined' ? null : document.activeElement;
  return element instanceof HTMLElement && (element.isContentEditable || element.tagName === 'TEXTAREA'
    || element.tagName === 'INPUT' && !['button', 'checkbox', 'radio', 'range', 'submit', 'reset', 'file', 'color'].includes((element as HTMLInputElement).type));
};
const subscribeKeyboard = (listener: () => void) => {
  if (Platform.OS === 'web') {
    const changed = () => queueMicrotask(listener);
    document.addEventListener('focusin', changed);
    document.addEventListener('focusout', changed);
    return () => { document.removeEventListener('focusin', changed); document.removeEventListener('focusout', changed); };
  }
  const show = Keyboard.addListener(Platform.OS === 'ios' ? 'keyboardWillShow' : 'keyboardDidShow', () => { nativeKeyboard = true; listener(); });
  const hide = Keyboard.addListener(Platform.OS === 'ios' ? 'keyboardWillHide' : 'keyboardDidHide', () => { nativeKeyboard = false; listener(); });
  return () => { show.remove(); hide.remove(); };
};

/** Whether the software keyboard covers the bottom of a touch screen. Meaningless with a pointer. */
export function useSoftKeyboard(): boolean {
  return useSyncExternalStore(subscribeKeyboard, () => Platform.OS === 'web' ? touch() && editing() : nativeKeyboard, () => false);
}
