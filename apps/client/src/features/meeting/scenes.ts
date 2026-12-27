import type { AnalyzedToken, ConversationMessage, Cue, DocumentRecord, Candidate, Source, SourceAnchor, SourceRecord } from '@mlearn/contracts';
import { drawnWriting } from '@mlearn/ui/writing';
import type { Scene, SceneWord } from './recorder';

/** The writing a package named for its texts. */
type Writing = string | null;
const drawnIn = (writing: Writing) => { const drawn = drawnWriting(writing); return drawn ? { writing: drawn } : {}; };

/** A text has one name, whether it is in view or a word in it is looked up from somewhere else. */
const text = {
    cue: (sourceId: string, revision: string | null, index: number | null): Source =>
        ({ id: `${sourceId}/${index ?? ''}`, revision: revision ?? '' }),
    block: (sourceId: string, content: string, parser: string, resource: string, block: string): Source =>
        ({ id: `${sourceId}/${resource}/${block}`, revision: `${content}/${parser}` }),
    region: (sourceId: string, content: string, recognition: number, resource: string, region: string): Source =>
        ({ id: `${sourceId}/${resource}/${region}`, revision: `${content}/${recognition}` }),
    message: (conversation: string, message: string, revision: number): Source =>
        ({ id: `${conversation}/${message}`, revision: String(revision) }),
};

function sourceOf({ sourceId, contentRevision, locator }: SourceAnchor): Source {
    switch (locator.kind) {
        case 'video': return text.cue(sourceId, locator.subtitleRevision, locator.cueIndex);
        case 'document': return text.block(sourceId, contentRevision, locator.parserRevision, locator.resource, locator.blockId);
        case 'image': return text.region(sourceId, contentRevision, locator.ocrRevision, locator.resourceId, locator.regionId);
        case 'message': return text.message(locator.conversationId, locator.messageId, locator.messageRevision);
    }
}

const reads = (token: AnalyzedToken) => !!token.presentation?.readings.length;
const plain = (tokens: readonly AnalyzedToken[], readings: boolean): SceneWord[] =>
    tokens.map(token => ({ token, soundShown: readings && reads(token), meaningShown: false }));

/** A subtitle, with the items whose meaning is shown beside the film. */
export function cueScene(source: SourceRecord, packageId: string, writing: Writing, cue: Cue, tokens: readonly AnalyzedToken[], meanings: ReadonlySet<string>): Scene {
    const film = (ms: number) => Math.max(0, Math.round(ms - source.subtitleOffsetMs));
    return { packageId, at: 'watch', ...drawnIn(writing), source: text.cue(source.id, source.subtitleRevision, cue.index),
        played: [film(cue.startMs), film(cue.endMs)],
        words: plain(tokens, true).map(word => ({ ...word, meaningShown: word.token.candidates.some(found => meanings.has(found.item)) })) };
}

/** The words of a passage between two places. */
export function passageScene(source: DocumentRecord, packageId: string, writing: Writing, passage: { readonly resource: string; readonly blockId: string; readonly offset: number; readonly end: number },
    tokens: readonly AnalyzedToken[], authored: readonly { readonly start: number; readonly end: number }[], readings: boolean): Scene {
    const inView = tokens.filter(token => token.end > passage.offset && token.start < passage.end);
    const above = (token: AnalyzedToken) => authored.some(reading => reading.start < token.end && reading.end > token.start);
    return { packageId, at: 'reader', ...drawnIn(writing), played: null,
        source: text.block(source.id, source.contentRevision, source.parserRevision, passage.resource, passage.blockId),
        words: inView.map(token => ({ token, soundShown: readings && (reads(token) || above(token)), meaningShown: false })) };
}

/** An area of text on a page image. It is seen in its own print, so nothing is said about its letter shapes. */
export function regionScene(source: DocumentRecord, packageId: string, resourceId: string, recognition: number, regionId: string,
    tokens: readonly AnalyzedToken[], readings: boolean): Scene {
    return { packageId, at: 'reader', played: null, words: plain(tokens, readings),
        source: text.region(source.id, source.contentRevision, recognition, resourceId, regionId) };
}

export function messageScene(message: ConversationMessage, conversationId: string, packageId: string, writing: Writing, tokens: readonly AnalyzedToken[], readings: boolean): Scene {
    return { packageId, at: 'messenger', ...drawnIn(writing), played: null, source: text.message(conversationId, message.id, message.revision),
        words: plain(tokens, readings) };
}

/** The text a word was looked up in. A word from a list has none. */
export function lookUpScene(at: Scene['at'], packageId: string, writing: Writing,
    { sourceForm, words, sourceAnchor }: { readonly sourceForm: string; readonly words: readonly Candidate[]; readonly sourceAnchor: SourceAnchor | null }): Scene & { readonly start: number } {
    const locator = sourceAnchor?.locator;
    const before = locator && locator.kind !== 'video' ? locator.contextStart : 0;
    const start = locator ? before + locator.selectionStart : 0;
    const token = { start, end: locator ? before + locator.selectionEnd : 0, text: sourceForm, candidates: [...words] };
    return { packageId, at, ...(locator?.kind === 'image' ? {} : drawnIn(writing)), start, played: null, source: sourceAnchor ? sourceOf(sourceAnchor) : { id: at, revision: '' },
        words: [{ token, soundShown: false, meaningShown: false }] };
}
