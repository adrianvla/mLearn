import { useEffect, useRef } from 'react';
import { ScrollView, View } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { SourcePreview, type SourceThumbnail } from '@mlearn/ui/source-preview';
import { divider, surface } from '@mlearn/ui/surface';

export type RailEntry = {
    readonly key: string;
    readonly text: string;
    readonly thumbnail?: SourceThumbnail;
    readonly page: number | null;
    readonly ordinal?: number;
    /** Part of what is open beside the rail. */
    readonly open: boolean;
    readonly recognized?: boolean;
    readonly onPress: () => void;
};

/** The pages of the source, or its passages. A turn elsewhere brings the first open one into view. */
export function PageRail({ entries, disabled, docked, clearance }: {
    readonly entries: readonly RailEntry[];
    readonly disabled: boolean;
    /** Beside the source; otherwise the rail lies over it. */
    readonly docked: boolean;
    /** Room a floating control needs below the last entry. */
    readonly clearance: number;
}) {
    const { theme } = useUnistyles();
    const list = useRef<ScrollView>(null);
    const view = useRef({ top: 0, height: 0 });
    const heights = useRef(new Map<string, number>());
    const followed = useRef(false);
    const first = entries.find(entry => entry.open)?.key;
    // Entries come and go above the open one, which tells no entry that it moved. Their heights say where it is.
    function follow() {
        const own = first === undefined ? undefined : heights.current.get(first);
        if (followed.current || own === undefined || !view.current.height) return;
        let place = theme.spacing.small;
        for (const { key } of entries) {
            if (key === first) break;
            const height = heights.current.get(key);
            if (height === undefined) return;
            place += height + theme.spacing.small;
        }
        followed.current = true;
        const { top, height } = view.current;
        if (place < top || place + own > top + height)
            list.current?.scrollTo({ y: Math.max(0, place - theme.spacing.small), animated: false });
    }
    useEffect(() => {
        const listed = new Set(entries.map(entry => entry.key));
        for (const key of heights.current.keys()) if (!listed.has(key)) heights.current.delete(key);
        followed.current = false;
        follow();
    }, [first, entries[0]?.key]);
    return <ScrollView ref={list} style={[styles.rail, !docked && styles.over]} testID="reader-page-rail" scrollEventThrottle={50}
        contentContainerStyle={[styles.content, clearance > 0 && { paddingBottom: clearance }]}
        onLayout={event => { view.current.height = event.nativeEvent.layout.height; follow(); }}
        onScroll={event => { view.current.top = event.nativeEvent.contentOffset.y; }}>
        {entries.map(entry => <View key={entry.key} onLayout={event => {
            heights.current.set(entry.key, event.nativeEvent.layout.height);
            follow();
        }}>
            <SourcePreview text={entry.text} thumbnail={entry.thumbnail} page={entry.page} ordinal={entry.ordinal}
                selected={entry.open} marked={entry.recognized} disabled={disabled} onPress={entry.onPress} />
        </View>)}
    </ScrollView>;
}

const styles = StyleSheet.create(theme => ({
    rail: { width: 160, flexGrow: 0, flexShrink: 0, ...divider(theme, 'right') },
    content: { padding: theme.spacing.small, gap: theme.spacing.small },
    over: { position: 'absolute', top: 0, left: 0, bottom: 0, zIndex: 1, ...surface(theme, 'bar', { edges: ['right'] }) },
}));
