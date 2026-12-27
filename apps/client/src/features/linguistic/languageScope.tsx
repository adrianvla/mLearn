import { createContext, useContext, useEffect, useRef, useSyncExternalStore, type PropsWithChildren } from 'react';
import type { TextColoring } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Text } from '@mlearn/ui/text';
import { WritingScope, useMissingFont, useWritingTag } from '@mlearn/ui/writing';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { ScopedTextColoring, useScopedTextColoring } from './textColoringContext';

/** What a package says about how its texts look. */
interface LanguageLook { readonly coloring: TextColoring | null; readonly writing: string | null }
const unknown: LanguageLook = { coloring: null, writing: null };

// One description read per installed package, so the cache is bounded by installed
// packages. Package installs, updates and removals clear it (forgetLanguages), and what
// is on the screen reads it again. A failed read is tried again while a surface needs it, a
// few times, and once more by each surface that comes later.
const reading = new Map<string, Promise<void>>();
/** What is known now. It is replaced, never changed, because a component only sees a new value. */
interface Known { readonly looks: ReadonlyMap<string, LanguageLook>; readonly failures: ReadonlyMap<string, number> }
let known: Known = { looks: new Map(), failures: new Map() };
const retryAfterMs = [1000, 4000, 15_000];
const listeners = new Set<() => void>();
const subscribe = (changed: () => void) => { listeners.add(changed); return () => { listeners.delete(changed); }; };
function publish(next: Known) {
    known = next;
    listeners.forEach(changed => { changed(); });
}

function read(client: RuntimeClient, packageId: string) {
    if (known.looks.has(packageId) || reading.has(packageId)) return;
    const asked: Promise<void> = client.describeLanguage(packageId).then(({ textColoring, writing }) => {
        if (reading.get(packageId) !== asked) return;
        reading.delete(packageId);
        const failures = new Map(known.failures);
        failures.delete(packageId);
        publish({ failures, looks: new Map(known.looks).set(packageId, { coloring: textColoring ?? null, writing: writing ?? null }) });
    }).catch(() => {
        // The look is a presentation layer over readable text; the same
        // description read reports its failure where the learner acts on it, and
        // WritingNotice says that the letter shapes may be wrong.
        if (reading.get(packageId) !== asked) return;
        reading.delete(packageId);
        publish({ ...known, failures: new Map(known.failures).set(packageId, (known.failures.get(packageId) ?? 0) + 1) });
    });
    reading.set(packageId, asked);
}

/** How the texts of a package look. Nothing is claimed while that loads. */
export function useLanguageLook(packageId: string | null | undefined): LanguageLook {
    const host = useRuntime();
    const look = useSyncExternalStore(subscribe, () => packageId ? known.looks.get(packageId) : undefined, () => undefined);
    const failed = useSyncExternalStore(subscribe, () => packageId ? known.failures.get(packageId) ?? 0 : 0, () => 0);
    const asked = useRef<string>(undefined);
    useEffect(() => {
        if (!packageId || look || !host.available) return;
        const { client } = host;
        if (asked.current !== packageId || !failed) {
            asked.current = packageId;
            read(client, packageId);
            return;
        }
        const wait = retryAfterMs[failed - 1];
        if (wait === undefined) return;
        const retry = setTimeout(() => { read(client, packageId); }, wait);
        return () => { clearTimeout(retry); };
    }, [host, packageId, look, failed]);
    return look ?? unknown;
}

const useKnown = () => useSyncExternalStore(subscribe, () => known, () => known);

/** The writing of any package whose texts are already on the screen, for a list that mixes languages. */
export function useWritingOf(): (packageId: string) => string | null {
    const { looks } = useKnown();
    return packageId => looks.get(packageId)?.writing ?? null;
}

const isUnread = ({ looks, failures }: Known, packageId: string) => failures.has(packageId) && !looks.has(packageId);
/** The language of this part of the screen could not be read, so nobody knows its writing. */
const UnreadLanguage = createContext(false);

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
    const enclosingUnread = useContext(UnreadLanguage);
    const unread = useSyncExternalStore(subscribe, () => !!packageId && isUnread(known, packageId), () => false);
    return <ScopedTextColoring.Provider value={packageId ? coloring : enclosing}>
        <WritingScope.Provider value={packageId ? writing : enclosingWriting}>
            <UnreadLanguage.Provider value={packageId ? unread : enclosingUnread}>{children}</UnreadLanguage.Provider>
        </WritingScope.Provider>
    </ScopedTextColoring.Provider>;
}

/** Says beside the text that its letter shapes may be wrong: this device has no font for its language, or cannot tell, or
 * the language could not be read. A list that mixes languages names their packages in `of` and says it once. */
export function WritingNotice({ tone = 'content', of }: { readonly tone?: 'content' | 'media'; readonly of?: readonly string[] }) {
    const listed = useKnown();
    const scope = useWritingTag(true);
    const scopeUnread = useContext(UnreadLanguage);
    const missing = useMissingFont(of ? of.map(packageId => listed.looks.get(packageId)?.writing ?? null) : [scope]);
    return missing || (of ? of.some(packageId => isUnread(listed, packageId)) : scopeUnread) ? <Text testID="writing-notice" tone={tone} variant="caption" muted accessibilityLiveRegion="polite">
        On this device, some characters may have the shapes of another language.</Text> : null;
}

/** Installed packages changed: each description is read again. */
export function forgetLanguages() {
    reading.clear();
    publish({ looks: new Map(), failures: new Map() });
}
