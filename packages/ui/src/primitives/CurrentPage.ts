import { Platform } from 'react-native';

/** A destination is the current page, not a pressed toggle: web says so with aria-current, native with selected. */
export function currentPage(selected: boolean) {
  return Platform.OS === 'web' ? { 'aria-current': selected ? 'page' as const : undefined }
    : { accessibilityState: { selected } };
}
