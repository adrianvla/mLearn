import { createContext, useContext } from 'react';
import type { TextColoring } from '@mlearn/contracts';

export const ScopedTextColoring = createContext<TextColoring | null>(null);

export function useScopedTextColoring(): TextColoring | null {
    return useContext(ScopedTextColoring);
}
