import { useEffect, useState, type PropsWithChildren } from 'react';
import type { TextColoring } from '@mlearn/contracts';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { ScopedTextColoring, useScopedTextColoring } from './textColoringContext';

// One description read per installed package, so the cache is bounded by installed
// packages. Package installs, updates and removals clear it (forgetTextColoring);
// a failed read is evicted and retried by the next surface.
const descriptions = new Map<string, Promise<TextColoring | null>>();

/** The active package's declared word coloring, or null while it loads or when it declares none. */
export function useTextColoring(packageId: string | null | undefined): TextColoring | null {
    const host = useRuntime();
    const [coloring, setColoring] = useState<TextColoring | null>(null);
    useEffect(() => {
        setColoring(null);
        if (!packageId || !host.available) return;
        let active = true;
        const key = packageId;
        let pending = descriptions.get(key);
        if (!pending) {
            pending = host.client.describeLanguage(packageId).then(description => description.textColoring ?? null);
            descriptions.set(key, pending);
        }
        pending.then(value => { if (active) setColoring(value); }, () => {
            // Coloring is a presentation layer over readable neutral text; the same
            // description read reports its failure where the learner acts on it.
            descriptions.delete(key);
        });
        return () => { active = false; };
    }, [host, packageId]);
    return coloring;
}

/** Scopes one source's package coloring to every annotated word rendered inside it. */
export function TextColoringScope({ packageId, children }: PropsWithChildren<{
    readonly packageId: string | null | undefined;
}>) {
    const coloring = useTextColoring(packageId);
    // Without a package of its own, a scope keeps the enclosing surface's coloring. It is always the same element: a
    // source learns its package after it opens, and another element there would rebuild the whole screen inside.
    const enclosing = useScopedTextColoring();
    return <ScopedTextColoring.Provider value={packageId ? coloring : enclosing}>{children}</ScopedTextColoring.Provider>;
}

/** Installed packages changed: the next surface reads each description again. */
export function forgetTextColoring() {
    descriptions.clear();
}
