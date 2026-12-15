import { createContext, useCallback, useContext, type Dispatch, type SetStateAction } from 'react';
import { useFocusEffect } from 'expo-router';

export const SourceScreenContext = createContext<Dispatch<SetStateAction<number>> | null>(null);

/** Retained screens release the tab area on blur, not just on unmount. */
export function useSourceScreen(open: boolean) {
  const register = useContext(SourceScreenContext);
  useFocusEffect(useCallback(() => {
    if (!open || !register) return;
    register(count => count + 1);
    return () => register(count => count - 1);
  }, [open, register]));
}
