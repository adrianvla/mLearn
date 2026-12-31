import { useEffect, useRef, useState } from 'react';
import type { ImageReaderSettings } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';

/** What the page layout controls need, whether the pages are pictures or text. */
export type PageLayout = {
    readonly settings: ImageReaderSettings | null;
    readonly saving: boolean;
    readonly changeSettings: (change: Partial<ImageReaderSettings>) => Promise<unknown>;
};

/** Whether this text book scrolls or has pages, and how they are laid out. Rust keeps it for each book. */
export function usePageLayout(client: RuntimeClient, sourceId: string | null) {
    const [read, setRead] = useState<{ readonly id: string; readonly settings: ImageReaderSettings | null } | null>(null);
    const [saving, setSaving] = useState(false);
    const [failed, setFailed] = useState<{ readonly retry: () => void } | null>(null);
    const [reload, setReload] = useState(0);
    const open = useRef(sourceId); open.current = sourceId;
    useEffect(() => {
        if (sourceId === null) return;
        let live = true;
        setFailed(null);
        client.imageReaderSettings(sourceId).then(settings => { if (live) setRead({ id: sourceId, settings }); }, () => {
            if (!live) return;
            // The text can be read without them.
            setRead({ id: sourceId, settings: null });
            setFailed({ retry: () => setReload(value => value + 1) });
        });
        return () => { live = false; };
    }, [client, sourceId, reload]);
    const settings = read?.id === sourceId ? read.settings : null;
    async function changeSettings(change: Partial<ImageReaderSettings>) {
        if (sourceId === null || !settings || saving) return false;
        setSaving(true); setFailed(null);
        try {
            const accepted = await client.saveImageReaderSettings(sourceId, { ...settings, ...change });
            if (open.current !== sourceId) return false;
            setRead({ id: sourceId, settings: accepted });
            return true;
        } catch {
            if (open.current === sourceId) setFailed({ retry: () => { void changeSettings(change); } });
            return false;
        } finally { setSaving(false); }
    }
    return { settings, saving, changeSettings, failed, known: read !== null && read.id === sourceId, paged: settings?.paged ?? false };
}
