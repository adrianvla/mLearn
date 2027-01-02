import { createContext, useContext, useEffect, useId, useMemo, useRef, useState, useSyncExternalStore, type Dispatch, type PropsWithChildren, type SetStateAction } from 'react';
import type { TextColoring } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import { createPageContext } from '@mlearn/ui/page-context';
import { Text } from '@mlearn/ui/text';
import { WritingScope, hasQuotedLetters, useMissingFont, useWritingTag } from '@mlearn/ui/writing';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { ScopedTextColoring, useScopedTextColoring } from './textColoringContext';

/** What a package says about how its texts look. */
interface LanguageLook { readonly coloring: TextColoring | null; readonly writing: string | null; readonly language: string | null }
const unknown: LanguageLook = { coloring: null, writing: null, language: null };

// One description read per installed package, so the cache is bounded by installed
// packages. Package installs, updates and removals clear it (forgetLanguages), and what
// is on the screen reads it again. A failed read is tried again while a surface needs it, a
// few times, and once more by each surface that comes later. A package that is not installed
// is not described at all; a later surface looks again whether it is there.
const reading = new Map<string, Promise<void>>();
let lookingForInstalled: Promise<ReadonlySet<string>> | undefined;
/** What is known now. It is replaced, never changed, because a component only sees a new value. */
interface Known {
    readonly looks: ReadonlyMap<string, LanguageLook>;
    readonly failures: ReadonlyMap<string, number>;
    readonly absent: ReadonlySet<string>;
    /** Counts the changes of the installed packages. */
    readonly packages: number;
}
let known: Known = { looks: new Map(), failures: new Map(), absent: new Set(), packages: 0 };
const retryAfterMs = [1000, 4000, 15_000];
const listeners = new Set<() => void>();
const subscribe = (changed: () => void) => { listeners.add(changed); return () => { listeners.delete(changed); }; };
function publish(next: Known) {
    known = next;
    listeners.forEach(changed => { changed(); });
}

/** The installed packages. What is asked for at the same time shares one answer. */
function installedPackages(client: RuntimeClient) {
    if (lookingForInstalled) return lookingForInstalled;
    const looking: Promise<ReadonlySet<string>> = client.snapshot().then(({ installedPackages }) => new Set(installedPackages.map(({ id }) => id)))
        .finally(() => { if (lookingForInstalled === looking) lookingForInstalled = undefined; });
    lookingForInstalled = looking;
    return looking;
}

function read(client: RuntimeClient, packageId: string) {
    if (known.looks.has(packageId) || reading.has(packageId)) return;
    const asked: Promise<void> = installedPackages(client).then(async installed => {
        const description = installed.has(packageId) ? await client.describeLanguage(packageId) : null;
        if (reading.get(packageId) !== asked) return;
        reading.delete(packageId);
        const failures = new Map(known.failures), absent = new Set(known.absent), looks = new Map(known.looks);
        failures.delete(packageId);
        if (description) {
            absent.delete(packageId);
            looks.set(packageId, { coloring: description.textColoring ?? null, writing: description.writing ?? null, language: description.language });
        } else absent.add(packageId);
        publish({ ...known, failures, absent, looks });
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
    const packages = useSyncExternalStore(subscribe, () => known.packages, () => 0);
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
        // A change of packages also drops an answer that is still on its way, and then nothing else here changes.
    }, [host, packageId, look, failed, packages]);
    return look ?? unknown;
}

const useKnown = () => useSyncExternalStore(subscribe, () => known, () => known);

/** The writing of any package whose texts are already on the screen, for a list that mixes languages. */
export function useWritingOf(): (packageId: string) => string | null {
    const { looks } = useKnown();
    return packageId => looks.get(packageId)?.writing ?? null;
}

const isUnknown = ({ looks, failures, absent }: Known, packageId: string) =>
    failures.has(packageId) && !looks.has(packageId) || absent.has(packageId);
/** The language of this part of the screen could not be read or is not installed, so nobody knows its writing. */
const UnreadLanguage = createPageContext(false);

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
    const unread = useSyncExternalStore(subscribe, () => !!packageId && isUnknown(known, packageId), () => false);
    return <ScopedTextColoring.Provider value={packageId ? coloring : enclosing}>
        <WritingScope.Provider value={packageId ? writing : enclosingWriting}>
            <UnreadLanguage.Provider value={packageId ? unread : enclosingUnread}>{children}</UnreadLanguage.Provider>
        </WritingScope.Provider>
    </ScopedTextColoring.Provider>;
}

/** A text of a list that mixes languages, with the package it belongs to. `null`: nobody said which language it is in. */
export interface ListedText { readonly packageId: string | null; readonly text: string }

/** The notices that have something to say, in the order they came. */
const NoticeTurns = createContext<{ readonly first: string | undefined; readonly change: Dispatch<SetStateAction<readonly string[]>> } | null>(null);
/** Several notices inside it say it once: the first that has something to say. */
export function OneWritingNotice({ children }: PropsWithChildren) {
    const [waiting, change] = useState<readonly string[]>([]);
    const turns = useMemo(() => ({ first: waiting[0], change }), [waiting]);
    return <NoticeTurns.Provider value={turns}>{children}</NoticeTurns.Provider>;
}
function useNoticeTurn(needed: boolean): boolean {
    const id = useId();
    const turns = useContext(NoticeTurns);
    const change = turns?.change;
    useEffect(() => {
        if (!needed || !change) return;
        change(all => [...all, id]);
        return () => { change(all => all.filter(other => other !== id)); };
    }, [needed, change, id]);
    return needed && (!turns || turns.first === id);
}

/** Says beside the text that its letter shapes may be wrong: this device has no font for its language, or cannot tell, or
 * the language could not be read or is not installed. A list that mixes languages names its texts in `of` and says it once;
 * there only a text with letters that can be wrong counts, whatever is not known about its language. */
export function WritingNotice({ variant = 'caption', of }: { readonly variant?: 'caption' | 'detail'; readonly of?: readonly ListedText[] }) {
    const listed = useKnown();
    const scope = useWritingTag(true);
    const scopeUnread = useContext(UnreadLanguage);
    const packages = of?.filter(({ text }) => hasQuotedLetters(text)).map(({ packageId }) => packageId);
    const missing = useMissingFont(packages ? packages.map(id => id === null ? null : listed.looks.get(id)?.writing ?? null) : [scope]);
    const isTurn = useNoticeTurn(missing || (packages ? packages.some(id => id === null || isUnknown(listed, id)) : scopeUnread));
    return isTurn ? <Text testID="writing-notice" variant={variant} muted accessibilityLiveRegion="polite">
        {text('language.shapesMayDiffer')}</Text> : null;
}

/** Installed packages changed: each description is read again. */
export function forgetLanguages() {
    reading.clear();
    lookingForInstalled = undefined;
    publish({ looks: new Map(), failures: new Map(), absent: new Set(), packages: known.packages + 1 });
}
