import { useEffect, useSyncExternalStore, type PropsWithChildren } from 'react';
import type { TextColoring } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Text } from '@mlearn/ui/text';
import { WritingScope, useWritingFont, useWritingTag } from '@mlearn/ui/writing';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { ScopedTextColoring, useScopedTextColoring } from './textColoringContext';

/** What a package says about how its texts look. */
interface LanguageLook { readonly coloring: TextColoring | null; readonly writing: string | null }
const unknown: LanguageLook = { coloring: null, writing: null };

// One description read per installed package, so the cache is bounded by installed
// packages. Package installs, updates and removals clear it (forgetLanguages), and what
// is on the screen reads it again; a failed read is retried by the next surface.
const reading = new Map<string, Promise<void>>();
const looks = new Map<string, LanguageLook>();
let version = 0;
const listeners = new Set<() => void>();
const subscribe = (changed: () => void) => { listeners.add(changed); return () => { listeners.delete(changed); }; };
function publish() {
    version += 1;
    listeners.forEach(changed => { changed(); });
}

function read(client: RuntimeClient, packageId: string) {
    if (looks.has(packageId) || reading.has(packageId)) return;
    const asked: Promise<void> = client.describeLanguage(packageId).then(({ textColoring, writing }) => {
        if (reading.get(packageId) !== asked) return;
        reading.delete(packageId);
        looks.set(packageId, { coloring: textColoring ?? null, writing: writing ?? null });
        publish();
    }).catch(() => {
        // The look is a presentation layer over readable text; the same
        // description read reports its failure where the learner acts on it.
        if (reading.get(packageId) === asked) reading.delete(packageId);
    });
    reading.set(packageId, asked);
}

/** How the texts of a package look. Nothing is claimed while that loads. */
export function useLanguageLook(packageId: string | null | undefined): LanguageLook {
    const host = useRuntime();
    const look = useSyncExternalStore(subscribe, () => packageId ? looks.get(packageId) : undefined, () => undefined);
    useEffect(() => {
        if (packageId && !look && host.available) read(host.client, packageId);
    }, [host, packageId, look]);
    return look ?? unknown;
}

/** The writing of any package whose texts are already on the screen, for a list that mixes languages. */
export function useWritingOf(): (packageId: string) => string | null {
    useSyncExternalStore(subscribe, () => version, () => version);
    return packageId => looks.get(packageId)?.writing ?? null;
}

/** Says which package a part of the screen is about: its colours for annotated words, and its letter shapes for every
 * text that is in its language or quotes it. */
export function LanguageScope({ packageId, children }: PropsWithChildren<{
    readonly packageId: string | null | undefined;
}>) {
    const { coloring, writing } = useLanguageLook(packageId);
    // Without a package of its own, a scope keeps the enclosing surface's language. It is always the same element: a
    // source learns its package after it opens, and another element there would rebuild the whole screen inside.
    const enclosing = useScopedTextColoring();
    const enclosingWriting = useWritingTag(true);
    return <ScopedTextColoring.Provider value={packageId ? coloring : enclosing}>
        <WritingScope.Provider value={packageId ? writing : enclosingWriting}>{children}</WritingScope.Provider>
    </ScopedTextColoring.Provider>;
}

/** Says beside the text that its letter shapes may be wrong: this device has no font for its language, or cannot tell. */
export function WritingNotice({ tone = 'content' }: { readonly tone?: 'content' | 'media' }) {
    const { state } = useWritingFont(useWritingTag(true));
    return state === 'missing' ? <Text testID="writing-notice" tone={tone} variant="caption" muted accessibilityLiveRegion="polite">
        On this device, some characters may have the shapes of another language.</Text> : null;
}

/** Installed packages changed: each description is read again. */
export function forgetLanguages() {
    reading.clear();
    looks.clear();
    publish();
}
