import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { DocumentPosition, DocumentRecord, DocumentSearchCursor, DocumentSearchHit,
    DocumentSearchPage, DocumentSearchScope } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { text as say, type Phrase } from '@mlearn/texts';

export function ReaderSearch({ client, source, scope, position, disabled, onLocate, onReturn, onOpen }: {
    readonly client: RuntimeClient;
    readonly source: DocumentRecord;
    readonly scope: DocumentSearchScope;
    readonly position: DocumentPosition | null;
    readonly disabled: boolean;
    readonly onLocate: (hit: DocumentSearchHit) => Promise<boolean>;
    readonly onReturn: (position: DocumentPosition) => Promise<boolean>;
    readonly onOpen: () => void;
}) {
    const [open, setOpen] = useState(false);
    const [text, setText] = useState('');
    const [page, setPage] = useState<DocumentSearchPage | null>(null);
    const [origin, setOrigin] = useState<DocumentPosition | null>(null);
    const [pending, setPending] = useState(false);
    const [navigating, setNavigating] = useState(false);
    const [error, setError] = useState<Phrase | null>(null);
    const [status, setStatus] = useState<Phrase | null>(null);
    const operation = useRef<AbortController | null>(null);
    const live = useRef(true);
    const retry = useRef<{ text: string; after: DocumentSearchCursor | null } | null>(null);
    useEffect(() => {
        live.current = true;
        return () => { live.current = false; operation.current?.abort(); operation.current = null; };
    }, []);

    function stop() {
        operation.current?.abort();
        operation.current = null; setPending(false); setStatus(say('search.stopped'));
    }
    async function search(query: string, after: DocumentSearchCursor | null = null) {
        if (operation.current || disabled) return;
        if (!query.length || new TextEncoder().encode(query).length > 1024) {
            setError(query.length ? say('search.tooLong') : say('search.needsText')); return;
        }
        const owner = new AbortController(); operation.current = owner;
        setPending(true); setError(null); setStatus(null);
        if (!after) setPage(null);
        let cursor = after;
        try {
            // Read bounded native quanta until a result page or end. Stop/close
            // cancels the current quantum and prevents the next read.
            do {
                retry.current = { text: query, after: cursor };
                const result = await client.searchDocument({ sourceId: source.id, contentRevision: source.contentRevision,
                    parserRevision: source.parserRevision, scope, text: query, after: cursor }, owner.signal);
                if (!live.current || operation.current !== owner) return;
                setPage(result); cursor = result.next;
                if (result.hits.length || !cursor) break;
            } while (operation.current === owner);
            retry.current = null;
        } catch {
            if (live.current && operation.current === owner) setError(say('search.failed'));
        } finally {
            if (live.current && operation.current === owner) {
                operation.current = null; setPending(false);
            }
        }
    }
    async function locate(hit?: DocumentSearchHit) {
        if (operation.current || disabled) return;
        const owner = new AbortController(); operation.current = owner;
        const previous = position;
        setPending(true); setNavigating(true); setError(null); setStatus(null);
        try {
            const accepted = hit ? await onLocate(hit) : origin ? await onReturn(origin) : false;
            if (!live.current || operation.current !== owner) return;
            if (!accepted) { setError(say('search.notReached')); return; }
            if (hit) setOrigin(value => value ?? previous);
            else setOrigin(null);
            setOpen(false);
        } catch {
            if (live.current && operation.current === owner) setError(say('search.notReached'));
        } finally {
            if (live.current && operation.current === owner) {
                operation.current = null; setPending(false); setNavigating(false);
            }
        }
    }
    return <Dialog title={say('search.source')} description={scope === 'text'
        ? say('search.caseSensitive')
        : say('search.recognizedOnly')}
        open={open} onOpenChange={value => {
            setOpen(value);
            if (value) onOpen();
            else if (operation.current && !navigating) stop();
        }} trigger={<Button label={say('search.source')} icon="search" iconOnly
            variant="quiet" size="compact" disabled={disabled} />}>
        <View style={styles.stack}>
            <TextField label={say('search.thisSource')} value={text} maxLength={1024} editable={!pending}
                onChangeText={value => { setText(value); setError(null); }}
                onSubmitEditing={() => void search(text)} returnKeyType="search" />
            <Row>
                <Button label={say('action.search')} disabled={pending || disabled || !text.length} onPress={() => void search(text)} />
                {pending && !navigating ? <Button label={say('search.stop')} variant="secondary" onPress={stop} /> : null}
                {origin ? <Button label={say('search.return')} variant="secondary" disabled={pending || disabled}
                    onPress={() => void locate()} /> : null}
            </Row>
            {pending ? <Text accessibilityLiveRegion="polite">{navigating ? say('state.opening') : say('search.searching')}</Text> : null}
            {status ? <Text accessibilityLiveRegion="polite">{status}</Text> : null}
            {error ? <Text accessibilityRole="alert">{error}</Text> : null}
            {error && retry.current ? <Button label={say('search.retry')} disabled={pending || disabled}
                onPress={() => { const held = retry.current; if (held) void search(held.text, held.after); }} /> : null}
            {page ? <>
                {pending && !navigating ? <Text variant="caption" muted>{say(scope === 'text' ? 'search.blocksScanned' : 'search.pagesScanned', { done: page.scanned, count: page.total })}</Text>
                    : page.hits.length ? <Text variant="caption" muted>{say('search.matches', { count: page.hits.length })}</Text> : null}
                {page.unavailable ? <Text variant="caption" muted>{say(scope === 'text' ? 'search.blocksWithoutText' : 'search.pagesWithoutText',
                    { count: page.unavailable })}</Text> : null}
                {!pending && !page.hits.length && !page.next ? <Text>{say(scope === 'text' ? 'search.noMatchInText' : 'search.noMatchInRecognition')}</Text> : null}
                {page.hits.map((hit, index) => <Button key={JSON.stringify([hit.position, index])}
                    label={hit.anchor.text} detail={hit.anchor.locator.kind === 'image'
                        ? say('source.page', { page: (hit.anchor.locator.pageIndex ?? 0) + 1 })
                        : undefined}
                    variant="secondary" disabled={pending || disabled} onPress={() => void locate(hit)} />)}
                {page.next ? <Button label={say('search.more')} variant="secondary" disabled={pending || disabled}
                    onPress={() => { if (page.next) void search(page.text, page.next); }} /> : null}
            </> : null}
        </View>
    </Dialog>;
}

const styles = StyleSheet.create(theme => ({
    stack: { gap: theme.spacing.compact, minWidth: 0 },
}));
