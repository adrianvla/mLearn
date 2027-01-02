import { useContext } from 'react';
import { createPageContext } from '@mlearn/ui/page-context';
import type { TextColoring } from '@mlearn/contracts';

export const ScopedTextColoring = createPageContext<TextColoring | null>(null);

export function useScopedTextColoring(): TextColoring | null {
    return useContext(ScopedTextColoring);
}
